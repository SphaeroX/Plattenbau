//! Hybrid ISO-9660/Joliet + UDF 2.50 writer for Blu-ray trees (Task_52).
//!
//! The image carries an ISO-9660 volume with a Joliet supplementary volume
//! (for tools without UDF support) next to a UDF 2.50 volume with 2048-byte
//! blocks: anchor at block 256 (plus trailing anchors), main and reserve
//! volume descriptor sequences (PVD, IUVD, PD, LVD, USD, terminator), a
//! logical volume integrity sequence, and a single physical partition with
//! the File Set Descriptor at its start. File Entries use `short_ad` extents
//! of at most 2^30-1 bytes (split by [`extent_chunks`]).

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, Metadata};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use thiserror::Error;

use crate::process::CancelToken;

const BLOCK: usize = 2048;
const BLOCK_U64: u64 = BLOCK as u64;

const VDS_START: u32 = 23;
const VDS_BLOCKS: u32 = 6;
const RESERVE_VDS_START: u32 = VDS_START + VDS_BLOCKS;
const LVID_START: u32 = RESERVE_VDS_START + VDS_BLOCKS;
const LVID_BLOCKS: u32 = 2;
const ANCHOR_BLOCK: u32 = 256;
const TRAILER_BLOCKS: u32 = 257;

const FE_HEADER: usize = 216;
const MAX_EXTENT: u64 = (1u64 << 30) - 1;
const MAX_EXTENT_BLOCKS: u64 = MAX_EXTENT / BLOCK_U64;
const MAX_CHUNK: u64 = MAX_EXTENT_BLOCKS * BLOCK_U64;
const MAX_ADS: usize = (BLOCK - FE_HEADER) / 8;
const PROGRESS_STEP: u64 = 64 * 1024 * 1024;
const FIXED_TIMESTAMP: [u8; 12] = [
    0x00, 0x10, // type 1 (local time), timezone 0
    0xE4, 0x07, // 2020
    1, 1, 0, 0, 0, 0, 0, 0,
];
const UDF_REVISION: u16 = 0x0250;
const ISO_DATE: [u8; 7] = [120, 1, 1, 0, 0, 0, 0];

#[derive(Debug, Error)]
pub enum IsoError {
    #[error("Keine Blu-ray-Struktur (BDMV) im Quellordner")]
    NotBluray,
    #[error("Quellordner nicht lesbar: {0}")]
    Source(String),
    #[error("Ziel nicht schreibbar: {0}")]
    TargetNotWritable(String),
    #[error("Abgebrochen")]
    Cancelled,
    #[error("Abbild zu groß: {0}")]
    TooLarge(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoSummary {
    pub bytes: u64,
    pub files: u64,
}

/// Split a file into `short_ad` extents: block-aligned pieces of at most
/// 2^30-1 bytes, with the last piece holding the remainder.
pub fn extent_chunks(total_len: u64) -> Vec<u32> {
    let mut out = Vec::new();
    let mut remaining = total_len;
    while remaining > 0 {
        let chunk = remaining.min(MAX_CHUNK);
        out.push(chunk as u32);
        remaining -= chunk;
    }
    out
}

fn put16(b: &mut [u8], off: usize, v: u16) {
    b[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn put32(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn put64(b: &mut [u8], off: usize, v: u64) {
    b[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

fn put16be(b: &mut [u8], off: usize, v: u16) {
    b[off..off + 2].copy_from_slice(&v.to_be_bytes());
}

fn put32be(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_be_bytes());
}

fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Fill the descriptor tag at the start of `block`; `desc_len` is the
/// descriptor length in bytes (16..=block.len()).
fn finish_tag(block: &mut [u8], id: u16, loc: u32, desc_len: usize) {
    let desc_len = desc_len.min(block.len()).max(16);
    put16(block, 0, id);
    put16(block, 2, 3);
    block[5] = 0;
    put16(block, 6, 0);
    put32(block, 12, loc);
    put16(block, 10, (desc_len - 16) as u16);
    let crc = crc16(&block[16..desc_len]);
    put16(block, 8, crc);
    let mut sum: u8 = 0;
    for i in (0..4).chain(5..16) {
        sum = sum.wrapping_add(block[i]);
    }
    block[4] = sum;
}

fn put_long_ad(b: &mut [u8], off: usize, len: u32, lbn: u32, part: u16) {
    put32(b, off, len);
    put32(b, off + 4, lbn);
    put16(b, off + 8, part);
}

fn put_dstring(field: &mut [u8], text: &[u8]) {
    field.fill(0);
    let max = field.len().saturating_sub(2);
    let n = text.len().min(max);
    field[0] = 8;
    field[1..1 + n].copy_from_slice(&text[..n]);
    field[field.len() - 1] = (1 + n) as u8;
}

fn put_charspec(b: &mut [u8], off: usize) {
    b[off] = 0;
    let ident = b"OSTA Compressed Unicode";
    b[off + 1..off + 1 + ident.len()].copy_from_slice(ident);
}

fn put_regid(b: &mut [u8], off: usize, ident: &[u8], suffix: [u8; 8]) {
    b[off] = 0;
    let n = ident.len().min(23);
    b[off + 1..off + 1 + n].copy_from_slice(&ident[..n]);
    b[off + 24..off + 32].copy_from_slice(&suffix);
}

fn domain_suffix() -> [u8; 8] {
    let mut suffix = [0u8; 8];
    suffix[0..2].copy_from_slice(&UDF_REVISION.to_le_bytes());
    suffix[2] = 0x03;
    suffix
}

fn udf_ident_suffix() -> [u8; 8] {
    let mut suffix = [0u8; 8];
    suffix[0..2].copy_from_slice(&UDF_REVISION.to_le_bytes());
    suffix
}

fn impl_suffix() -> [u8; 8] {
    [0u8; 8]
}

struct DirNode {
    name: String,
    parent: Option<usize>,
    children_dirs: Vec<usize>,
    children_files: Vec<usize>,
    mtime: [u8; 12],
    fe_lbn: u32,
    data_lbn: u32,
    data_blocks: u32,
    info_len: u32,
}

struct FileNode {
    name: String,
    parent: usize,
    path: PathBuf,
    size: u64,
    mtime: [u8; 12],
    fe_lbn: u32,
    extents: Vec<(u32, u32)>,
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (y + i64::from(m <= 2), m, d)
}

fn timestamp_bytes(year: u16, month: u8, day: u8, secs_of_day: u32) -> [u8; 12] {
    let mut b = [0u8; 12];
    put16(&mut b, 0, 1 << 12);
    put16(&mut b, 2, year);
    b[4] = month;
    b[5] = day;
    b[6] = (secs_of_day / 3600) as u8;
    b[7] = ((secs_of_day / 60) % 60) as u8;
    b[8] = (secs_of_day % 60) as u8;
    b
}

fn timestamp_from_time(time: SystemTime) -> Option<[u8; 12]> {
    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    let secs = duration.as_secs();
    let days = (secs / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    if !(1970..=9999).contains(&year) {
        return None;
    }
    Some(timestamp_bytes(
        year as u16,
        month as u8,
        day as u8,
        (secs % 86_400) as u32,
    ))
}

fn timestamp_from_meta(meta: &Metadata) -> [u8; 12] {
    meta.modified()
        .ok()
        .and_then(timestamp_from_time)
        .unwrap_or(FIXED_TIMESTAMP)
}

fn scan_dir(
    abs: &Path,
    name: &str,
    parent: Option<usize>,
    dirs: &mut Vec<DirNode>,
    files: &mut Vec<FileNode>,
) -> Result<usize, IsoError> {
    let meta =
        fs::metadata(abs).map_err(|e| IsoError::Source(format!("{}: {e}", abs.display())))?;
    let idx = dirs.len();
    dirs.push(DirNode {
        name: name.to_string(),
        parent,
        children_dirs: Vec::new(),
        children_files: Vec::new(),
        mtime: timestamp_from_meta(&meta),
        fe_lbn: 0,
        data_lbn: 0,
        data_blocks: 0,
        info_len: 0,
    });
    let read =
        fs::read_dir(abs).map_err(|e| IsoError::Source(format!("{}: {e}", abs.display())))?;
    let mut entries = Vec::new();
    for entry in read {
        entries.push(entry.map_err(|e| IsoError::Source(format!("{}: {e}", abs.display())))?);
    }
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let child_name = entry.file_name().to_string_lossy().into_owned();
        let child_path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| IsoError::Source(format!("{}: {e}", child_path.display())))?;
        if kind.is_dir() {
            let child = scan_dir(&child_path, &child_name, Some(idx), dirs, files)?;
            dirs[idx].children_dirs.push(child);
        } else if kind.is_file() {
            let fmeta = entry
                .metadata()
                .map_err(|e| IsoError::Source(format!("{}: {e}", child_path.display())))?;
            let fi = files.len();
            files.push(FileNode {
                name: child_name,
                parent: idx,
                path: child_path,
                size: fmeta.len(),
                mtime: timestamp_from_meta(&fmeta),
                fe_lbn: 0,
                extents: Vec::new(),
            });
            dirs[idx].children_files.push(fi);
        }
    }
    Ok(idx)
}

fn encode_fid_name(name: &str) -> Result<Vec<u8>, IsoError> {
    if name.is_empty() {
        return Ok(Vec::new());
    }
    if name.chars().all(|c| (c as u32) <= 0xFF) {
        let chars: Vec<u8> = name.chars().map(|c| c as u8).collect();
        if chars.len() > 254 {
            return Err(IsoError::TooLarge(format!("Dateiname zu lang: {name}")));
        }
        let mut raw = Vec::with_capacity(1 + chars.len());
        raw.push(8);
        raw.extend_from_slice(&chars);
        Ok(raw)
    } else {
        let units: Vec<u16> = name.encode_utf16().collect();
        let len = 1 + units.len() * 2;
        if len > 255 {
            return Err(IsoError::TooLarge(format!("Dateiname zu lang: {name}")));
        }
        let mut raw = Vec::with_capacity(len);
        raw.push(16);
        for unit in units {
            raw.extend_from_slice(&unit.to_be_bytes());
        }
        Ok(raw)
    }
}

fn fid_total_len(raw_len: usize) -> usize {
    (38 + raw_len + 3) & !3
}

fn build_fid(raw: &[u8], file_char: u8, target_lbn: u32, loc: u32) -> Vec<u8> {
    let total = fid_total_len(raw.len());
    let mut v = vec![0u8; total];
    put16(&mut v, 16, 1);
    v[18] = file_char;
    v[19] = raw.len() as u8;
    put_long_ad(&mut v, 20, BLOCK as u32, target_lbn, 0);
    put16(&mut v, 36, 0);
    v[38..38 + raw.len()].copy_from_slice(raw);
    finish_tag(&mut v, 257, loc, total);
    v
}

struct FidSpec<'a> {
    name: &'a str,
    file_char: u8,
    target_lbn: u32,
}

fn dir_specs<'a>(dirs: &'a [DirNode], files: &'a [FileNode], di: usize) -> Vec<FidSpec<'a>> {
    let parent_lbn = match dirs[di].parent {
        Some(parent) => dirs[parent].fe_lbn,
        None => dirs[di].fe_lbn,
    };
    let mut children = Vec::new();
    for &ci in &dirs[di].children_dirs {
        children.push(FidSpec {
            name: &dirs[ci].name,
            file_char: 0x02,
            target_lbn: dirs[ci].fe_lbn,
        });
    }
    for &fi in &dirs[di].children_files {
        children.push(FidSpec {
            name: &files[fi].name,
            file_char: 0x00,
            target_lbn: files[fi].fe_lbn,
        });
    }
    children.sort_by(|a, b| a.name.cmp(b.name));
    let mut specs = Vec::with_capacity(children.len() + 1);
    specs.push(FidSpec {
        name: "",
        file_char: 0x08,
        target_lbn: parent_lbn,
    });
    specs.extend(children);
    specs
}

fn dir_info_len(dirs: &[DirNode], files: &[FileNode], di: usize) -> Result<u32, IsoError> {
    let mut len = 0usize;
    for spec in dir_specs(dirs, files, di) {
        let raw = encode_fid_name(spec.name)?;
        len = len
            .checked_add(fid_total_len(raw.len()))
            .ok_or_else(|| IsoError::TooLarge("Verzeichnis zu groß".into()))?;
    }
    u32::try_from(len).map_err(|_| IsoError::TooLarge("Verzeichnis zu groß".into()))
}

fn build_dir_data(dirs: &[DirNode], files: &[FileNode], di: usize) -> Result<Vec<u8>, IsoError> {
    let data_lbn = dirs[di].data_lbn;
    let mut out = Vec::new();
    for spec in dir_specs(dirs, files, di) {
        let raw = encode_fid_name(spec.name)?;
        let offset = out.len();
        let loc = data_lbn + (offset / BLOCK) as u32;
        let fid = build_fid(&raw, spec.file_char, spec.target_lbn, loc);
        out.extend_from_slice(&fid);
    }
    Ok(out)
}

fn extents_for_len(first_lbn: u32, len: u64) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut lbn = first_lbn as u64;
    for chunk in extent_chunks(len) {
        out.push((lbn as u32, chunk));
        lbn += u64::from(chunk).div_ceil(BLOCK_U64);
    }
    out
}

fn fe_block(
    lbn: u32,
    file_type: u8,
    info_len: u64,
    extents: &[(u32, u32)],
    mtime: &[u8; 12],
    parent_lbn: u32,
) -> Result<Vec<u8>, IsoError> {
    if extents.len() > MAX_ADS {
        return Err(IsoError::TooLarge(format!(
            "Datei benötigt {} Extents (maximal {MAX_ADS})",
            extents.len()
        )));
    }
    let ad_len = extents.len() * 8;
    let desc_len = FE_HEADER + ad_len;
    let mut b = vec![0u8; BLOCK];
    put32(&mut b, 16, extents.len() as u32);
    put16(&mut b, 20, 4);
    b[27] = file_type;
    put32(&mut b, 28, parent_lbn);
    put16(&mut b, 32, 0);
    put16(&mut b, 34, 0);
    put32(&mut b, 44, 0x7CA5);
    put16(&mut b, 48, 1);
    put64(&mut b, 56, info_len);
    put64(&mut b, 64, info_len);
    put64(&mut b, 72, info_len.div_ceil(BLOCK_U64));
    b[80..92].copy_from_slice(mtime);
    b[92..104].copy_from_slice(mtime);
    b[104..116].copy_from_slice(mtime);
    b[116..128].copy_from_slice(mtime);
    put32(&mut b, 208, 0);
    put32(&mut b, 212, ad_len as u32);
    for (i, (lbn_ad, len)) in extents.iter().enumerate() {
        let off = FE_HEADER + i * 8;
        put32(&mut b, off, *len & 0x3FFF_FFFF);
        put32(&mut b, off + 4, *lbn_ad);
    }
    finish_tag(&mut b, 266, lbn, desc_len);
    Ok(b)
}

fn clean_parent_lbn(dirs: &[DirNode], di: usize) -> u32 {
    match dirs[di].parent {
        Some(parent) => dirs[parent].fe_lbn,
        None => dirs[di].fe_lbn,
    }
}

fn fsd_block(root_fe_lbn: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[16..28].copy_from_slice(&FIXED_TIMESTAMP);
    put16(&mut b, 28, 3);
    put16(&mut b, 30, 3);
    put32(&mut b, 32, 1);
    put32(&mut b, 36, 1);
    put_charspec(&mut b, 48);
    put_dstring(&mut b[112..240], b"BDROM");
    put_charspec(&mut b, 240);
    put_dstring(&mut b[304..336], b"BDROM");
    put_long_ad(&mut b, 400, BLOCK as u32, root_fe_lbn, 0);
    put_regid(&mut b, 416, b"*OSTA UDF Compliant", domain_suffix());
    finish_tag(&mut b, 256, 0, 512);
    b
}

fn pvd_block(loc: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    put32(&mut b, 16, 0);
    put32(&mut b, 20, 0);
    put_dstring(&mut b[24..56], b"BDROM");
    put16(&mut b, 56, 1);
    put16(&mut b, 58, 1);
    put16(&mut b, 60, 2);
    put16(&mut b, 62, 3);
    put32(&mut b, 64, 1);
    put32(&mut b, 68, 1);
    put_dstring(&mut b[72..200], b"PLATTENBAU");
    put_charspec(&mut b, 200);
    put_charspec(&mut b, 264);
    put_regid(&mut b, 344, b"*Plattenbau", impl_suffix());
    b[376..388].copy_from_slice(&FIXED_TIMESTAMP);
    put_regid(&mut b, 388, b"*Plattenbau", impl_suffix());
    put32(&mut b, 484, 0);
    put16(&mut b, 488, 0);
    finish_tag(&mut b, 1, loc, 512);
    b
}

fn iuvd_block(loc: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    put32(&mut b, 16, 1);
    put_regid(&mut b, 20, b"*UDF LV Info", udf_ident_suffix());
    put_charspec(&mut b, 52);
    put_dstring(&mut b[116..244], b"BDROM");
    put_dstring(&mut b[244..280], b"Plattenbau");
    put_dstring(&mut b[280..316], b"Blu-ray");
    put_dstring(&mut b[316..352], b"");
    put_regid(&mut b, 352, b"*Plattenbau", impl_suffix());
    finish_tag(&mut b, 4, loc, 512);
    b
}

fn pd_block(loc: u32, start_block: u32, num_blocks: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    put32(&mut b, 16, 2);
    put16(&mut b, 20, 1);
    put16(&mut b, 22, 0);
    put_regid(&mut b, 24, b"+NSR03", [0u8; 8]);
    put32(&mut b, 184, 1);
    put32(&mut b, 188, start_block);
    put32(&mut b, 192, num_blocks);
    put_regid(&mut b, 196, b"*Plattenbau", impl_suffix());
    finish_tag(&mut b, 5, loc, 512);
    b
}

fn lvd_block(loc: u32, integrity_block: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    put32(&mut b, 16, 3);
    put_charspec(&mut b, 20);
    put_dstring(&mut b[84..212], b"BDROM");
    put32(&mut b, 212, BLOCK as u32);
    put_regid(&mut b, 216, b"*OSTA UDF Compliant", domain_suffix());
    put_long_ad(&mut b, 248, BLOCK as u32, 0, 0);
    put32(&mut b, 264, 6);
    put32(&mut b, 268, 1);
    put_regid(&mut b, 272, b"*Plattenbau", impl_suffix());
    put32(&mut b, 432, LVID_BLOCKS * BLOCK as u32);
    put32(&mut b, 436, integrity_block);
    let m = 440;
    b[m] = 1;
    b[m + 1] = 6;
    put16(&mut b, m + 2, 1);
    put16(&mut b, m + 4, 0);
    finish_tag(&mut b, 6, loc, 446);
    b
}

fn usd_block(loc: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    put32(&mut b, 16, 4);
    put32(&mut b, 20, 0);
    finish_tag(&mut b, 7, loc, 24);
    b
}

fn terminator_block(loc: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    finish_tag(&mut b, 8, loc, 512);
    b
}

fn lvid_block(loc: u32, part_blocks: u32, files: u64, dirs: u64) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[16..28].copy_from_slice(&FIXED_TIMESTAMP);
    put32(&mut b, 28, 1);
    put32(&mut b, 72, 1);
    put32(&mut b, 76, 46);
    put32(&mut b, 80, 0);
    put32(&mut b, 84, part_blocks);
    put_regid(&mut b, 88, b"*Plattenbau", impl_suffix());
    put32(&mut b, 120, files as u32);
    put32(&mut b, 124, dirs as u32);
    put16(&mut b, 128, UDF_REVISION);
    put16(&mut b, 130, UDF_REVISION);
    put16(&mut b, 132, UDF_REVISION);
    finish_tag(&mut b, 9, loc, 134);
    b
}

fn avdp_block(loc: u32) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    let len = VDS_BLOCKS * BLOCK as u32;
    put32(&mut b, 16, len);
    put32(&mut b, 20, VDS_START);
    put32(&mut b, 24, len);
    put32(&mut b, 28, RESERVE_VDS_START);
    finish_tag(&mut b, 2, loc, 512);
    b
}

fn vrs_block(identifier: &[u8; 5]) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[0] = 0;
    b[1..6].copy_from_slice(identifier);
    b[6] = 1;
    b
}

fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn sanitize_iso(s: &str, max: usize) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        out.push('_');
    }
    out.truncate(max);
    out
}

fn encode_joliet(name: &str, is_file: bool) -> Vec<u8> {
    let max_body: usize = if is_file { 98 } else { 100 };
    let mut units: Vec<u16> = name.encode_utf16().take(max_body).collect();
    if units.is_empty() {
        units.push(b'_' as u16);
    }
    if is_file {
        units.push(b';' as u16);
        units.push(b'1' as u16);
    }
    let mut out = Vec::with_capacity(units.len() * 2);
    for u in units {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

fn unique_joliet(name: &str, is_file: bool, used: &mut HashSet<Vec<u8>>) -> Vec<u8> {
    let max_body: usize = if is_file { 98 } else { 100 };
    for n in 0..10_000usize {
        let candidate = if n == 0 {
            name.to_string()
        } else {
            let suffix = format!("~{n}");
            let keep = max_body.saturating_sub(suffix.len());
            format!("{}{}", truncate_chars(name, keep), suffix)
        };
        let bytes = encode_joliet(&candidate, is_file);
        if used.insert(bytes.clone()) {
            return bytes;
        }
    }
    let bytes = encode_joliet(name, is_file);
    used.insert(bytes.clone());
    bytes
}

fn unique_primary_dir(name: &str, used: &mut HashSet<Vec<u8>>) -> Vec<u8> {
    let base = sanitize_iso(name, 8);
    for n in 0..10_000usize {
        let candidate = if n == 0 {
            base.clone()
        } else {
            let suffix = format!("_{n}");
            let keep = 8usize.saturating_sub(suffix.len());
            format!("{}{}", truncate_chars(&base, keep), suffix)
        };
        let bytes = candidate.into_bytes();
        if used.insert(bytes.clone()) {
            return bytes;
        }
    }
    let bytes = base.into_bytes();
    used.insert(bytes.clone());
    bytes
}

fn unique_primary_file(name: &str, used: &mut HashSet<Vec<u8>>) -> Vec<u8> {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() && !b.is_empty() => (a, b),
        _ => (name, ""),
    };
    let base_stem = sanitize_iso(stem, 8);
    let base_ext = if ext.is_empty() {
        String::new()
    } else {
        sanitize_iso(ext, 3)
    };
    for n in 0..10_000usize {
        let stem_part = if n == 0 {
            base_stem.clone()
        } else {
            let suffix = format!("_{n}");
            let keep = 8usize.saturating_sub(suffix.len());
            format!("{}{}", truncate_chars(&base_stem, keep), suffix)
        };
        let mut candidate = stem_part;
        if !base_ext.is_empty() {
            candidate.push('.');
            candidate.push_str(&base_ext);
        }
        candidate.push_str(";1");
        let bytes = candidate.into_bytes();
        if used.insert(bytes.clone()) {
            return bytes;
        }
    }
    let mut bytes = base_stem.into_bytes();
    bytes.extend_from_slice(b";1");
    used.insert(bytes.clone());
    bytes
}

struct IsoNames {
    primary_dirs: Vec<Vec<u8>>,
    primary_files: Vec<Vec<u8>>,
    joliet_dirs: Vec<Vec<u8>>,
    joliet_files: Vec<Vec<u8>>,
}

fn build_iso_names(dirs: &[DirNode], files: &[FileNode]) -> IsoNames {
    let mut names = IsoNames {
        primary_dirs: vec![Vec::new(); dirs.len()],
        primary_files: vec![Vec::new(); files.len()],
        joliet_dirs: vec![Vec::new(); dirs.len()],
        joliet_files: vec![Vec::new(); files.len()],
    };
    for di in 0..dirs.len() {
        let mut p_used: HashSet<Vec<u8>> = HashSet::new();
        let mut j_used: HashSet<Vec<u8>> = HashSet::new();
        for &ci in &dirs[di].children_dirs {
            names.primary_dirs[ci] = unique_primary_dir(&dirs[ci].name, &mut p_used);
            names.joliet_dirs[ci] = unique_joliet(&dirs[ci].name, false, &mut j_used);
        }
        for &fi in &dirs[di].children_files {
            names.primary_files[fi] = unique_primary_file(&files[fi].name, &mut p_used);
            names.joliet_files[fi] = unique_joliet(&files[fi].name, true, &mut j_used);
        }
    }
    names
}

fn iso_record_len(name_len: usize, su_len: usize) -> usize {
    let mut len = 33 + name_len;
    if len % 2 == 1 {
        len += 1;
    }
    len += su_len;
    if len % 2 == 1 {
        len += 1;
    }
    len
}

/// Longest Rock-Ridge name that keeps a directory record within 255 bytes:
/// 33 fixed + up to 14 bytes ISO name + padding leave ~206 bytes for the
/// System Use area, minus the 5-byte NM header. UDF and Joliet keep the
/// full name; only the Rock-Ridge view is shortened.
const RR_NAME_MAX: usize = 200;

fn rock_ridge_nm(name: &str) -> Vec<u8> {
    let mut end = name.len().min(RR_NAME_MAX);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &name.as_bytes()[..end];
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(5 + bytes.len());
    out.push(b'N');
    out.push(b'M');
    out.push((5 + bytes.len()) as u8);
    out.push(1);
    out.push(0);
    out.extend_from_slice(bytes);
    out
}

fn rock_ridge_px(mode: u32, nlinks: u32, uid: u32, gid: u32, ino: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(44);
    out.extend_from_slice(b"PX");
    out.push(44);
    out.push(1);
    for value in [mode, nlinks, uid, gid, ino] {
        out.extend_from_slice(&value.to_le_bytes());
        out.extend_from_slice(&value.to_be_bytes());
    }
    out
}

fn rock_ridge_root_dot() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"SP\x07\x01\xbe\xef\x00");
    out.extend_from_slice(&rock_ridge_px(0o040755, 2, 0, 0, 0));
    out
}

fn iso_dir_blocks(
    dirs: &[DirNode],
    files: &[FileNode],
    di: usize,
    dir_names: &[Vec<u8>],
    file_names: &[Vec<u8>],
    rock_ridge: bool,
) -> u32 {
    let dot_su = if rock_ridge {
        rock_ridge_root_dot().len()
    } else {
        0
    };
    let mut lengths = vec![iso_record_len(1, dot_su), iso_record_len(1, 0)];
    for &ci in &dirs[di].children_dirs {
        let su = if rock_ridge {
            rock_ridge_nm(&dirs[ci].name).len()
        } else {
            0
        };
        lengths.push(iso_record_len(dir_names[ci].len(), su));
    }
    for &fi in &dirs[di].children_files {
        let su = if rock_ridge {
            rock_ridge_nm(&files[fi].name).len()
        } else {
            0
        };
        let rec = iso_record_len(file_names[fi].len(), su);
        let count = files[fi].extents.len().max(1);
        for _ in 0..count {
            lengths.push(rec);
        }
    }
    let mut blocks = 1u32;
    let mut offset = 0usize;
    for len in lengths {
        if offset + len > BLOCK {
            blocks += 1;
            offset = 0;
        }
        offset += len;
    }
    blocks
}

fn path_table_order(dirs: &[DirNode]) -> Vec<usize> {
    let mut order = Vec::with_capacity(dirs.len());
    let mut queue = VecDeque::new();
    queue.push_back(0usize);
    while let Some(di) = queue.pop_front() {
        order.push(di);
        for &ci in &dirs[di].children_dirs {
            queue.push_back(ci);
        }
    }
    order
}

fn path_table_size(dirs: &[DirNode], dir_names: &[Vec<u8>], order: &[usize]) -> u32 {
    let mut total = 0usize;
    for &di in order {
        let name_len = if dirs[di].parent.is_none() {
            1
        } else {
            dir_names[di].len()
        };
        total += 8 + name_len + (name_len % 2);
    }
    total as u32
}

fn build_path_table(
    dirs: &[DirNode],
    dir_names: &[Vec<u8>],
    order: &[usize],
    pt_index: &[usize],
    dir_locations: &[u32],
    big_endian: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    for &di in order {
        let root = dirs[di].parent.is_none();
        let name: &[u8] = if root { &[0u8] } else { &dir_names[di] };
        let parent_num = match dirs[di].parent {
            Some(parent) => pt_index[parent] as u16,
            None => 1,
        };
        out.push(name.len() as u8);
        out.push(0);
        if big_endian {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&dir_locations[di].to_be_bytes());
            out.extend_from_slice(&buf);
            let mut pbuf = [0u8; 2];
            pbuf.copy_from_slice(&parent_num.to_be_bytes());
            out.extend_from_slice(&pbuf);
        } else {
            out.extend_from_slice(&dir_locations[di].to_le_bytes());
            out.extend_from_slice(&parent_num.to_le_bytes());
        }
        out.extend_from_slice(name);
        if name.len() % 2 == 1 {
            out.push(0);
        }
    }
    out
}

fn iso_dir_record(name: &[u8], extent: u32, size: u32, flags: u8, su: &[u8]) -> Vec<u8> {
    let len = iso_record_len(name.len(), su.len());
    let mut r = vec![0u8; len];
    r[0] = len as u8;
    r[1] = 0;
    put32(&mut r, 2, extent);
    put32be(&mut r, 6, extent);
    put32(&mut r, 10, size);
    put32be(&mut r, 14, size);
    r[18..25].copy_from_slice(&ISO_DATE);
    r[25] = flags;
    r[26] = 0;
    r[27] = 0;
    put16(&mut r, 28, 1);
    put16be(&mut r, 30, 1);
    r[32] = name.len() as u8;
    r[33..33 + name.len()].copy_from_slice(name);
    let mut su_start = 33 + name.len();
    if su_start % 2 == 1 {
        su_start += 1;
    }
    r[su_start..su_start + su.len()].copy_from_slice(su);
    r
}

#[allow(clippy::too_many_arguments)]
fn build_iso_dir_data(
    dirs: &[DirNode],
    files: &[FileNode],
    dir_names: &[Vec<u8>],
    file_names: &[Vec<u8>],
    dir_blocks: &[u32],
    dir_locations: &[u32],
    rock_ridge: bool,
    partition_start: u32,
) -> Vec<u8> {
    let mut out = Vec::new();
    for di in 0..dirs.len() {
        let mut blocks: Vec<Vec<u8>> = vec![vec![0u8; BLOCK]];
        let mut offset = 0usize;
        let mut push = |rec: Vec<u8>| {
            if offset + rec.len() > BLOCK {
                blocks.push(vec![0u8; BLOCK]);
                offset = 0;
            }
            let end = offset + rec.len();
            blocks.last_mut().unwrap()[offset..end].copy_from_slice(&rec);
            offset = end;
        };
        let self_extent = dir_locations[di];
        let self_size = dir_blocks[di] * BLOCK as u32;
        let dot_su = if rock_ridge {
            rock_ridge_root_dot()
        } else {
            Vec::new()
        };
        push(iso_dir_record(&[0], self_extent, self_size, 0x02, &dot_su));
        let (parent_extent, parent_size) = match dirs[di].parent {
            Some(parent) => (dir_locations[parent], dir_blocks[parent] * BLOCK as u32),
            None => (self_extent, self_size),
        };
        push(iso_dir_record(&[1], parent_extent, parent_size, 0x02, &[]));
        for &ci in &dirs[di].children_dirs {
            let su = if rock_ridge {
                rock_ridge_nm(&dirs[ci].name)
            } else {
                Vec::new()
            };
            push(iso_dir_record(
                &dir_names[ci],
                dir_locations[ci],
                dir_blocks[ci] * BLOCK as u32,
                0x02,
                &su,
            ));
        }
        for &fi in &dirs[di].children_files {
            let name = &file_names[fi];
            let su = if rock_ridge {
                rock_ridge_nm(&files[fi].name)
            } else {
                Vec::new()
            };
            if files[fi].extents.is_empty() {
                push(iso_dir_record(name, 0, 0, 0, &su));
            } else {
                let n = files[fi].extents.len();
                for (i, (lbn, len)) in files[fi].extents.iter().enumerate() {
                    let flags = if i + 1 < n { 0x80 } else { 0 };
                    push(iso_dir_record(
                        name,
                        partition_start + *lbn,
                        *len,
                        flags,
                        &su,
                    ));
                }
            }
        }
        for block in blocks {
            out.extend_from_slice(&block);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn iso_volume_descriptor(
    kind: u8,
    joliet: bool,
    total_blocks: u32,
    path_table_size: u32,
    path_l_block: u32,
    path_m_block: u32,
    root_extent: u32,
    root_size: u32,
) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[0] = kind;
    b[1..6].copy_from_slice(b"CD001");
    b[6] = 1;
    b[8..40].fill(b' ');
    if joliet {
        let mut units: Vec<u16> = "BDROM".encode_utf16().collect();
        units.resize(16, 0x20);
        for (i, u) in units.iter().enumerate() {
            b[40 + i * 2..42 + i * 2].copy_from_slice(&u.to_be_bytes());
        }
        b[88] = b'%';
        b[89] = b'/';
        b[90] = b'E';
    } else {
        b[40..45].copy_from_slice(b"BDROM");
        b[45..72].fill(b' ');
    }
    put32(&mut b, 80, total_blocks);
    put32be(&mut b, 84, total_blocks);
    put16(&mut b, 120, 1);
    put16be(&mut b, 122, 1);
    put16(&mut b, 124, 1);
    put16be(&mut b, 126, 1);
    put16(&mut b, 128, BLOCK as u16);
    put16be(&mut b, 130, BLOCK as u16);
    put32(&mut b, 132, path_table_size);
    put32be(&mut b, 136, path_table_size);
    put32(&mut b, 140, path_l_block);
    put32(&mut b, 144, 0);
    put32be(&mut b, 148, path_m_block);
    put32be(&mut b, 152, 0);
    let root = iso_dir_record(&[0], root_extent, root_size, 0x02, &[]);
    b[156..190].copy_from_slice(&root);
    b[190..318].fill(b' ');
    b[318..446].fill(b' ');
    b[446..574].fill(b' ');
    b[574..702].fill(b' ');
    b[813..830].copy_from_slice(b"2020010100000000\x00");
    b[830..847].copy_from_slice(b"2020010100000000\x00");
    b[847..864].copy_from_slice(b"0000000000000000\x00");
    b[864..881].copy_from_slice(b"0000000000000000\x00");
    b[881] = 1;
    b
}

fn iso_terminator_block() -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[0] = 255;
    b[1..6].copy_from_slice(b"CD001");
    b[6] = 1;
    b
}

struct IsoPlan {
    total_blocks: u32,
    primary_dir_blocks: Vec<u32>,
    joliet_dir_blocks: Vec<u32>,
    primary_dir_locations: Vec<u32>,
    joliet_dir_locations: Vec<u32>,
    primary_path_l_block: u32,
    primary_path_m_block: u32,
    primary_path_blocks: u32,
    primary_path_size: u32,
    primary_path_l: Vec<u8>,
    primary_path_m: Vec<u8>,
    joliet_path_l_block: u32,
    joliet_path_m_block: u32,
    joliet_path_blocks: u32,
    joliet_path_size: u32,
    joliet_path_l: Vec<u8>,
    joliet_path_m: Vec<u8>,
    primary_dir_data: Vec<u8>,
    joliet_dir_data: Vec<u8>,
}

struct Plan {
    fsd_lbn: u32,
    partition_start: u32,
    part_blocks: u32,
    total_blocks: u32,
    iso: IsoPlan,
}

fn plan_layout(dirs: &mut [DirNode], files: &mut [FileNode]) -> Result<Plan, IsoError> {
    let mut next: u64 = 0;
    let fsd_lbn = next;
    next += 1;
    dirs[0].fe_lbn =
        u32::try_from(next).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
    next += 1;
    for dir in dirs.iter_mut().skip(1) {
        dir.fe_lbn =
            u32::try_from(next).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
        next += 1;
    }
    for file in files.iter_mut() {
        file.fe_lbn =
            u32::try_from(next).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
        next += 1;
    }
    for di in 0..dirs.len() {
        let info_len = dir_info_len(dirs, files, di)?;
        if info_len == 0 {
            return Err(IsoError::TooLarge("leere Verzeichnisdaten".into()));
        }
        let blocks = info_len.div_ceil(BLOCK as u32);
        dirs[di].info_len = info_len;
        dirs[di].data_blocks = blocks;
        dirs[di].data_lbn =
            u32::try_from(next).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
        next = next
            .checked_add(u64::from(blocks))
            .ok_or_else(|| IsoError::TooLarge("zu viele Blöcke".into()))?;
    }
    for file in files.iter_mut() {
        let chunks = extent_chunks(file.size);
        if chunks.len() > MAX_ADS {
            return Err(IsoError::TooLarge(format!(
                "Datei „{}“ benötigt {} Extents (maximal {MAX_ADS})",
                file.path.display(),
                chunks.len()
            )));
        }
        file.extents.clear();
        for chunk in chunks {
            let lba =
                u32::try_from(next).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
            file.extents.push((lba, chunk));
            next = next
                .checked_add(u64::from(chunk).div_ceil(BLOCK_U64))
                .ok_or_else(|| IsoError::TooLarge("zu viele Blöcke".into()))?;
        }
    }
    let part_blocks =
        u32::try_from(next).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;

    let names = build_iso_names(dirs, files);
    let primary_dir_blocks: Vec<u32> = (0..dirs.len())
        .map(|di| {
            iso_dir_blocks(
                dirs,
                files,
                di,
                &names.primary_dirs,
                &names.primary_files,
                true,
            )
        })
        .collect();
    let joliet_dir_blocks: Vec<u32> = (0..dirs.len())
        .map(|di| {
            iso_dir_blocks(
                dirs,
                files,
                di,
                &names.joliet_dirs,
                &names.joliet_files,
                false,
            )
        })
        .collect();
    let order = path_table_order(dirs);
    let mut pt_index = vec![0usize; dirs.len()];
    for (i, &di) in order.iter().enumerate() {
        pt_index[di] = i + 1;
    }
    let primary_path_size = path_table_size(dirs, &names.primary_dirs, &order);
    let joliet_path_size = path_table_size(dirs, &names.joliet_dirs, &order);
    let primary_path_blocks = primary_path_size.div_ceil(BLOCK as u32);
    let joliet_path_blocks = joliet_path_size.div_ceil(BLOCK as u32);

    let meta_blocks = 2u64 * u64::from(primary_path_blocks)
        + 2u64 * u64::from(joliet_path_blocks)
        + primary_dir_blocks
            .iter()
            .map(|b| u64::from(*b))
            .sum::<u64>()
        + joliet_dir_blocks.iter().map(|b| u64::from(*b)).sum::<u64>();
    let iso_meta_start = u64::from(ANCHOR_BLOCK) + 1;
    let partition_start_u64 = iso_meta_start
        .checked_add(meta_blocks)
        .ok_or_else(|| IsoError::TooLarge("zu viele Blöcke".into()))?;
    let partition_start = u32::try_from(partition_start_u64)
        .map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
    let mut next_abs = iso_meta_start;
    let mut alloc = |blocks: u64| -> Result<u32, IsoError> {
        let loc =
            u32::try_from(next_abs).map_err(|_| IsoError::TooLarge("zu viele Blöcke".into()))?;
        next_abs = next_abs
            .checked_add(blocks)
            .ok_or_else(|| IsoError::TooLarge("zu viele Blöcke".into()))?;
        Ok(loc)
    };
    let primary_path_l_block = alloc(u64::from(primary_path_blocks))?;
    let primary_path_m_block = alloc(u64::from(primary_path_blocks))?;
    let joliet_path_l_block = alloc(u64::from(joliet_path_blocks))?;
    let joliet_path_m_block = alloc(u64::from(joliet_path_blocks))?;
    let mut primary_dir_locations = Vec::with_capacity(dirs.len());
    for &blocks in &primary_dir_blocks {
        primary_dir_locations.push(alloc(u64::from(blocks))?);
    }
    let mut joliet_dir_locations = Vec::with_capacity(dirs.len());
    for &blocks in &joliet_dir_blocks {
        joliet_dir_locations.push(alloc(u64::from(blocks))?);
    }
    let total = partition_start_u64
        .checked_add(u64::from(part_blocks))
        .and_then(|v| v.checked_add(u64::from(TRAILER_BLOCKS)))
        .ok_or_else(|| IsoError::TooLarge("zu viele Blöcke".into()))?;
    let total_blocks = u32::try_from(total).map_err(|_| {
        IsoError::TooLarge(format!(
            "Abbild benötigt {total} Blöcke, maximal {}",
            u32::MAX
        ))
    })?;

    let primary_path_l = build_path_table(
        dirs,
        &names.primary_dirs,
        &order,
        &pt_index,
        &primary_dir_locations,
        false,
    );
    let primary_path_m = build_path_table(
        dirs,
        &names.primary_dirs,
        &order,
        &pt_index,
        &primary_dir_locations,
        true,
    );
    let joliet_path_l = build_path_table(
        dirs,
        &names.joliet_dirs,
        &order,
        &pt_index,
        &joliet_dir_locations,
        false,
    );
    let joliet_path_m = build_path_table(
        dirs,
        &names.joliet_dirs,
        &order,
        &pt_index,
        &joliet_dir_locations,
        true,
    );
    let primary_dir_data = build_iso_dir_data(
        dirs,
        files,
        &names.primary_dirs,
        &names.primary_files,
        &primary_dir_blocks,
        &primary_dir_locations,
        true,
        partition_start,
    );
    let joliet_dir_data = build_iso_dir_data(
        dirs,
        files,
        &names.joliet_dirs,
        &names.joliet_files,
        &joliet_dir_blocks,
        &joliet_dir_locations,
        false,
        partition_start,
    );
    debug_assert_eq!(next_abs, partition_start_u64);

    Ok(Plan {
        fsd_lbn: fsd_lbn as u32,
        partition_start,
        part_blocks,
        total_blocks,
        iso: IsoPlan {
            total_blocks,
            primary_dir_blocks,
            joliet_dir_blocks,
            primary_dir_locations,
            joliet_dir_locations,
            primary_path_l_block,
            primary_path_m_block,
            primary_path_blocks,
            primary_path_size,
            primary_path_l,
            primary_path_m,
            joliet_path_l_block,
            joliet_path_m_block,
            joliet_path_blocks,
            joliet_path_size,
            joliet_path_l,
            joliet_path_m,
            primary_dir_data,
            joliet_dir_data,
        },
    })
}

struct Progress<'a> {
    written: u64,
    total: u64,
    last_reported: u64,
    on_progress: &'a mut dyn FnMut(u64, u64),
    cancel: &'a CancelToken,
}

fn write_failed(e: std::io::Error) -> IsoError {
    IsoError::TargetNotWritable(e.to_string())
}

impl Progress<'_> {
    fn check_cancel(&self) -> Result<(), IsoError> {
        if self.cancel.is_cancelled() {
            Err(IsoError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn write<W: Write>(&mut self, out: &mut W, bytes: &[u8]) -> Result<(), IsoError> {
        self.check_cancel()?;
        out.write_all(bytes).map_err(write_failed)?;
        self.written += bytes.len() as u64;
        if self.written - self.last_reported >= PROGRESS_STEP {
            self.last_reported = self.written;
            (self.on_progress)(self.written, self.total);
        }
        self.check_cancel()?;
        Ok(())
    }

    fn write_zeros<W: Write>(
        &mut self,
        out: &mut W,
        zero: &[u8],
        blocks: u32,
    ) -> Result<(), IsoError> {
        for _ in 0..blocks {
            self.write(out, zero)?;
        }
        Ok(())
    }

    fn write_padded<W: Write>(
        &mut self,
        out: &mut W,
        zero: &[u8],
        data: &[u8],
        blocks: u32,
    ) -> Result<(), IsoError> {
        let target = blocks as usize * BLOCK;
        if data.len() > target {
            return Err(IsoError::TooLarge("Deskriptordaten zu groß".into()));
        }
        let mut written = 0usize;
        while written < data.len() {
            let end = (written + BLOCK).min(data.len());
            self.write(out, &data[written..end])?;
            written = end;
        }
        let mut pad = target - data.len();
        while pad > 0 {
            let n = pad.min(zero.len());
            self.write(out, &zero[..n])?;
            pad -= n;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), IsoError> {
        self.check_cancel()?;
        self.last_reported = self.written;
        (self.on_progress)(self.written, self.total);
        self.check_cancel()?;
        Ok(())
    }
}

fn write_vds<W: Write>(
    out: &mut W,
    progress: &mut Progress<'_>,
    base: u32,
    plan: &Plan,
) -> Result<(), IsoError> {
    progress.write(out, &pvd_block(base))?;
    progress.write(out, &iuvd_block(base + 1))?;
    progress.write(
        out,
        &pd_block(base + 2, plan.partition_start, plan.part_blocks),
    )?;
    progress.write(out, &lvd_block(base + 3, LVID_START))?;
    progress.write(out, &usd_block(base + 4))?;
    progress.write(out, &terminator_block(base + 5))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_image<W: Write>(
    out: &mut W,
    dirs: &[DirNode],
    files: &[FileNode],
    plan: &Plan,
    progress: &mut Progress<'_>,
) -> Result<(), IsoError> {
    let zero = vec![0u8; BLOCK];
    let iso = &plan.iso;
    progress.write_zeros(out, &zero, 16)?;
    progress.write(
        out,
        &iso_volume_descriptor(
            1,
            false,
            iso.total_blocks,
            iso.primary_path_size,
            iso.primary_path_l_block,
            iso.primary_path_m_block,
            iso.primary_dir_locations[0],
            iso.primary_dir_blocks[0] * BLOCK as u32,
        ),
    )?;
    progress.write(
        out,
        &iso_volume_descriptor(
            2,
            true,
            iso.total_blocks,
            iso.joliet_path_size,
            iso.joliet_path_l_block,
            iso.joliet_path_m_block,
            iso.joliet_dir_locations[0],
            iso.joliet_dir_blocks[0] * BLOCK as u32,
        ),
    )?;
    progress.write(out, &iso_terminator_block())?;
    progress.write(out, &vrs_block(b"BEA01"))?;
    progress.write(out, &vrs_block(b"NSR03"))?;
    progress.write(out, &vrs_block(b"TEA01"))?;
    progress.write(out, &zero)?;

    write_vds(out, progress, VDS_START, plan)?;
    write_vds(out, progress, RESERVE_VDS_START, plan)?;
    progress.write(
        out,
        &lvid_block(
            LVID_START,
            plan.part_blocks,
            files.len() as u64,
            dirs.len() as u64,
        ),
    )?;
    progress.write(out, &terminator_block(LVID_START + 1))?;
    progress.write_zeros(out, &zero, ANCHOR_BLOCK - (LVID_START + LVID_BLOCKS))?;
    progress.write(out, &avdp_block(ANCHOR_BLOCK))?;
    progress.write_padded(out, &zero, &iso.primary_path_l, iso.primary_path_blocks)?;
    progress.write_padded(out, &zero, &iso.primary_path_m, iso.primary_path_blocks)?;
    progress.write_padded(out, &zero, &iso.joliet_path_l, iso.joliet_path_blocks)?;
    progress.write_padded(out, &zero, &iso.joliet_path_m, iso.joliet_path_blocks)?;
    progress.write(out, &iso.primary_dir_data)?;
    progress.write(out, &iso.joliet_dir_data)?;

    let mut lbn = 0u32;
    debug_assert_eq!(lbn, plan.fsd_lbn);
    progress.write(out, &fsd_block(dirs[0].fe_lbn))?;
    lbn += 1;

    for di in 0..dirs.len() {
        debug_assert_eq!(dirs[di].fe_lbn, lbn);
        let len = u64::from(dirs[di].info_len);
        let extents = extents_for_len(dirs[di].data_lbn, len);
        let fe = fe_block(
            dirs[di].fe_lbn,
            4,
            len,
            &extents,
            &dirs[di].mtime,
            clean_parent_lbn(dirs, di),
        )?;
        progress.write(out, &fe)?;
        lbn += 1;
    }
    for file in files {
        debug_assert_eq!(file.fe_lbn, lbn);
        let fe = fe_block(
            file.fe_lbn,
            5,
            file.size,
            &file.extents,
            &file.mtime,
            dirs[file.parent].fe_lbn,
        )?;
        progress.write(out, &fe)?;
        lbn += 1;
    }
    for di in 0..dirs.len() {
        let dir = &dirs[di];
        debug_assert_eq!(dir.data_lbn, lbn);
        let data = build_dir_data(dirs, files, di)?;
        debug_assert_eq!(data.len(), dir.info_len as usize);
        progress.write_padded(out, &zero, &data, dir.data_blocks)?;
        lbn += dir.data_blocks;
    }
    let mut buffer = vec![0u8; 1024 * 1024];
    for file in files {
        let mut source = File::open(&file.path)
            .map_err(|e| IsoError::Source(format!("{}: {e}", file.path.display())))?;
        for (lba, chunk_len) in &file.extents {
            debug_assert_eq!(*lba, lbn);
            let mut remaining = u64::from(*chunk_len);
            while remaining > 0 {
                let want = remaining.min(buffer.len() as u64) as usize;
                let n = source
                    .read(&mut buffer[..want])
                    .map_err(|e| IsoError::Source(format!("{}: {e}", file.path.display())))?;
                if n == 0 {
                    return Err(IsoError::Source(format!(
                        "Datei „{}“ ist kürzer als erwartet",
                        file.path.display()
                    )));
                }
                progress.write(out, &buffer[..n])?;
                remaining -= n as u64;
            }
            let blocks = u64::from(*chunk_len).div_ceil(BLOCK_U64);
            let padding = (blocks * BLOCK_U64 - u64::from(*chunk_len)) as usize;
            if padding > 0 {
                progress.write(out, &zero[..padding])?;
            }
            lbn += blocks as u32;
        }
    }
    debug_assert_eq!(lbn, plan.part_blocks);

    let trailer_start = plan.total_blocks - TRAILER_BLOCKS;
    for i in 0..TRAILER_BLOCKS {
        let block = trailer_start + i;
        if i == 0 || block == plan.total_blocks - 1 {
            progress.write(out, &avdp_block(block))?;
        } else {
            progress.write(out, &zero)?;
        }
    }
    progress.finish()?;
    Ok(())
}

/// Write the tree below `source` (which must contain `BDMV/`) as a hybrid
/// ISO-9660/Joliet + UDF 2.50 image to `out_path`, atomically via
/// `<out_path>.part`.
pub fn write_iso(
    source: &Path,
    out_path: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
    cancel: &CancelToken,
) -> Result<IsoSummary, IsoError> {
    if !source.join("BDMV").is_dir() {
        return Err(IsoError::NotBluray);
    }
    // Archivdateien nie überschreiben.
    if out_path.exists() {
        return Err(target_exists(out_path));
    }
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    scan_dir(source, "", None, &mut dirs, &mut files)?;
    let plan = plan_layout(&mut dirs, &mut files)?;
    if cancel.is_cancelled() {
        return Err(IsoError::Cancelled);
    }
    let total_bytes = u64::from(plan.total_blocks) * BLOCK_U64;
    let part_path = part_path(out_path);

    let result = (|| -> Result<(), IsoError> {
        let mut file = File::create(&part_path)
            .map_err(|e| IsoError::TargetNotWritable(format!("{}: {e}", part_path.display())))?;
        let mut progress = Progress {
            written: 0,
            total: total_bytes,
            last_reported: 0,
            on_progress,
            cancel,
        };
        write_image(&mut file, &dirs, &files, &plan, &mut progress)?;
        file.flush().map_err(write_failed)?;
        // Daten auf dem (USB-)Datenträger, bevor der Name erscheint.
        file.sync_all().map_err(write_failed)?;
        Ok(())
    })();

    if let Err(err) = result {
        let _ = fs::remove_file(&part_path);
        return Err(err);
    }
    // `fs::rename` ersetzt unter Windows ein vorhandenes Ziel stillschweigend;
    // das Ziel kann während des stundenlangen Schreibens entstanden sein.
    if out_path.exists() {
        let _ = fs::remove_file(&part_path);
        return Err(target_exists(out_path));
    }
    if let Err(e) = fs::rename(&part_path, out_path) {
        let _ = fs::remove_file(&part_path);
        return Err(IsoError::TargetNotWritable(format!(
            "{}: {e}",
            out_path.display()
        )));
    }
    Ok(IsoSummary {
        bytes: total_bytes,
        files: files.len() as u64,
    })
}

fn target_exists(out_path: &Path) -> IsoError {
    IsoError::TargetNotWritable(format!("{}: existiert bereits", out_path.display()))
}

fn part_path(out_path: &Path) -> PathBuf {
    let mut os = out_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}
