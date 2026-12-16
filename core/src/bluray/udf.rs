//! Minimal read-only UDF 2.50 reader for Blu-ray images (Task_42).
//!
//! Blu-ray-ROM uses 2048-byte blocks and — for BDMV as required by UDF 2.50 —
//! a metadata partition: the file set descriptor, file entries and directory
//! data live in the virtual metadata partition (mapped through the metadata
//! file), file data in a physical partition. Every other descriptor is
//! skipped; nothing is written and every length from the image is bounded.
//!
//! Layout notes (ECMA-167, UDF 2.50, libudfread):
//! - descriptors are little-endian, AACS/BDMV payloads are big-endian;
//! - `partition_ref` is the index of the partition map, not the partition
//!   number of the partition descriptor;
//! - file entries (tag 261) keep `l_ea`/`l_ad` at 168/172, extended file
//!   entries (tag 266) at 208/212; `flags & 7` selects the AD type
//!   (0 short_ad, 1 long_ad, 2 extended_ad, 3 embedded);
//! - an extent length is 30 bits; extent type 3 links to an allocation
//!   extent descriptor (tag 258) with more ADs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use thiserror::Error;

/// Logical block size of a Blu-ray image.
pub const BLOCK: usize = 2048;
/// Default cap for one file read.
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
const MAX_EXTENTS: usize = 4096;
const MAX_AED_CHAIN: usize = 32;
const MAX_MAPS: usize = 32;

#[derive(Debug, Error)]
pub enum UdfError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("kein UDF-Abbild")]
    NotUdf,
    #[error("beschädigtes UDF-Abbild: {0}")]
    Malformed(String),
    #[error("Datei zu groß für die Anfrage")]
    TooLarge,
}

#[derive(Debug, Clone, Copy)]
struct Partition {
    start_block: u64,
    num_blocks: u64,
}

#[derive(Debug, Clone, Copy)]
enum MapKind {
    Physical { pd: u16 },
    Metadata { pd: u16 },
}

#[derive(Debug, Clone)]
struct MetadataFile {
    /// `(lba relative to the physical partition, length in bytes)`.
    extents: Vec<(u64, u64)>,
}

pub struct UdfImage {
    file: RefCell<File>,
    size: u64,
    /// Physical partitions by partition number.
    phys: HashMap<u16, Partition>,
    /// Partition maps in LVD order; the index is the partition reference.
    maps: Vec<Option<MapKind>>,
    /// Resolution tables for metadata maps, keyed by partition reference.
    meta: HashMap<u16, MetadataFile>,
    root: (u16, u64),
}

fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn le64(b: &[u8], o: usize) -> u64 {
    let mut v = [0u8; 8];
    v.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(v)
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

/// Checksum and (when present) CRC of a descriptor tag.
fn tag_ok(block: &[u8]) -> bool {
    if block.len() < 16 {
        return false;
    }
    let mut sum: u8 = 0;
    for i in (0..4).chain(5..16) {
        sum = sum.wrapping_add(block[i]);
    }
    if sum != block[4] {
        return false;
    }
    let crc = le16(block, 8);
    let crc_len = le16(block, 10) as usize;
    if crc_len == 0 {
        return true;
    }
    if 16 + crc_len > block.len() {
        return false;
    }
    crc16(&block[16..16 + crc_len]) == crc
}

fn tag_id(block: &[u8]) -> u16 {
    le16(block, 0)
}

impl UdfImage {
    pub fn open(path: &Path) -> Result<Self, UdfError> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size < 257 * BLOCK as u64 {
            return Err(UdfError::NotUdf);
        }
        let avdp = read_block(&mut file, size, 256)?;
        if !tag_ok(&avdp) || tag_id(&avdp) != 2 {
            return Err(UdfError::NotUdf);
        }
        let vds_len = le32(&avdp, 16) as u64;
        let vds_loc = le32(&avdp, 20) as u64;
        let vds_blocks = (vds_len / BLOCK as u64).min(64);
        if vds_blocks == 0 {
            return Err(UdfError::NotUdf);
        }

        // Pass 1: collect partition descriptors and the best LVD (highest seq).
        struct Lvd {
            seq: u32,
            block_size: u32,
            fsd_part: u16,
            fsd_lbn: u64,
            num_maps: u32,
            bytes: Vec<u8>,
        }
        let mut pds: Vec<(u32, u16, Partition)> = Vec::new();
        let mut best: Option<Lvd> = None;
        for i in 0..vds_blocks {
            let block = match read_block(&mut file, size, vds_loc + i) {
                Ok(b) => b,
                Err(_) => continue,
            };
            if !tag_ok(&block) {
                continue;
            }
            match tag_id(&block) {
                5 => {
                    let pd = Partition {
                        start_block: le32(&block, 188) as u64,
                        num_blocks: le32(&block, 192) as u64,
                    };
                    pds.push((le32(&block, 16), le16(&block, 22), pd));
                }
                6 => {
                    let seq = le32(&block, 16);
                    let fsd_part = le16(&block, 248 + 8);
                    let fsd_lbn = le32(&block, 248 + 4) as u64;
                    let candidate = Lvd {
                        seq,
                        block_size: le32(&block, 212),
                        fsd_part,
                        fsd_lbn,
                        num_maps: le32(&block, 268),
                        bytes: block,
                    };
                    if best.as_ref().is_none_or(|b| candidate.seq >= b.seq) {
                        best = Some(candidate);
                    }
                }
                8 => break,
                _ => {}
            }
        }
        let lvd = best.ok_or(UdfError::NotUdf)?;
        if lvd.block_size as usize != BLOCK {
            return Err(UdfError::Malformed(format!(
                "Blockgröße {} statt {BLOCK}",
                lvd.block_size
            )));
        }

        // Pass 2: partition maps.
        let mut maps: Vec<Option<MapKind>> = Vec::new();
        let mut meta_locs: Vec<(u16, u16, u64)> = Vec::new(); // (map index, pd, loc)
        let mut off = 440usize;
        for _ in 0..lvd.num_maps.min(MAX_MAPS as u32) {
            if off + 2 > lvd.bytes.len() {
                break;
            }
            let kind = lvd.bytes[off];
            let len = lvd.bytes[off + 1] as usize;
            if len < 2 || off + len > lvd.bytes.len() {
                break;
            }
            let entry = &lvd.bytes[off..off + len];
            let index = maps.len() as u16;
            match kind {
                1 if len >= 6 => {
                    let pd = le16(entry, 4);
                    maps.push(Some(MapKind::Physical { pd }));
                }
                2 if len >= 64 => {
                    let ident = &entry[5..28];
                    if ident.starts_with(b"*UDF Metadata Partition") {
                        let pd = le16(entry, 38);
                        let loc = le32(entry, 40) as u64;
                        meta_locs.push((index, pd, loc));
                        maps.push(Some(MapKind::Metadata { pd }));
                    } else {
                        maps.push(None);
                    }
                }
                _ => maps.push(None),
            }
            off += len;
        }
        if maps.is_empty() {
            return Err(UdfError::Malformed("keine Partition Maps".into()));
        }

        // Physical partitions: prefer the descriptor with the LVD sequence
        // number, else the highest sequence number for the requested number.
        let phys_for = |pd: u16| -> Option<Partition> {
            pds.iter()
                .filter(|(_, n, _)| *n == pd)
                .max_by_key(|(seq, _, _)| (*seq == lvd.seq, *seq))
                .map(|(_, _, p)| *p)
        };
        let mut phys = HashMap::new();
        for map in maps.iter().flatten() {
            let pd = match map {
                MapKind::Physical { pd } | MapKind::Metadata { pd } => *pd,
            };
            if let Some(p) = phys_for(pd) {
                phys.insert(pd, p);
            }
        }

        let mut img = UdfImage {
            file: RefCell::new(file),
            size,
            phys,
            maps,
            meta: HashMap::new(),
            root: (lvd.fsd_part, lvd.fsd_lbn),
        };

        // Metadata files: an EFE/FE with short ADs inside the physical partition.
        for (index, pd, loc) in meta_locs {
            let Some(part) = img.phys.get(&pd).copied() else {
                return Err(UdfError::Malformed("Metadaten-Partition fehlt".into()));
            };
            let lba = part.start_block + loc;
            let block = img.raw_block(lba)?;
            let fe = parse_fe(&block)
                .ok_or_else(|| UdfError::Malformed("Metadaten-Datei nicht lesbar".into()))?;
            if !matches!(fe.data, FeData::Ads { ad_type: 0, .. }) {
                return Err(UdfError::Malformed(
                    "Metadaten-Datei nutzt keine Short_ADs".into(),
                ));
            }
            let ad_bytes = match &fe.data {
                FeData::Ads { bytes, .. } => bytes.clone(),
                FeData::Inline(_) => Vec::new(),
            };
            let mut extents = Vec::new();
            let mut p = 0usize;
            while p + 8 <= ad_bytes.len() && extents.len() < MAX_EXTENTS {
                let len = (le32(&ad_bytes, p) & 0x3FFF_FFFF) as u64;
                let lba_rel = le32(&ad_bytes, p + 4) as u64;
                let etype = le32(&ad_bytes, p) >> 30;
                p += 8;
                if etype == 3 || len == 0 {
                    continue;
                }
                extents.push((lba_rel, len));
            }
            if extents.is_empty() {
                return Err(UdfError::Malformed("Metadaten-Datei ist leer".into()));
            }
            img.meta.insert(index, MetadataFile { extents });
        }

        // File set descriptor → root directory ICB.
        let fsd = img.block(lvd.fsd_part, lvd.fsd_lbn)?;
        if !tag_ok(&fsd) || tag_id(&fsd) != 256 {
            return Err(UdfError::Malformed(
                "File Set Descriptor nicht gefunden".into(),
            ));
        }
        img.root = (le16(&fsd, 408), le32(&fsd, 404) as u64);
        Ok(img)
    }

    fn raw_block(&self, lba: u64) -> Result<Vec<u8>, UdfError> {
        let end = lba
            .checked_mul(BLOCK as u64)
            .and_then(|o| o.checked_add(BLOCK as u64))
            .ok_or_else(|| UdfError::Malformed("Blockadresse überläuft".into()))?;
        if end > self.size {
            return Err(UdfError::Malformed("Block außerhalb des Abbilds".into()));
        }
        let mut file = self.file.borrow_mut();
        file.seek(SeekFrom::Start(lba * BLOCK as u64))?;
        let mut buf = vec![0u8; BLOCK];
        file.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn resolve(&self, part: u16, lbn: u64) -> Option<u64> {
        match self.maps.get(part as usize).copied().flatten()? {
            MapKind::Physical { pd } => {
                let p = self.phys.get(&pd)?;
                (lbn < p.num_blocks).then(|| p.start_block + lbn)
            }
            MapKind::Metadata { pd } => {
                let p = self.phys.get(&pd)?;
                let meta = self.meta.get(&part)?;
                let mut off = lbn.checked_mul(BLOCK as u64)?;
                for (lba, len) in &meta.extents {
                    if off < *len {
                        return Some(p.start_block + lba + off / BLOCK as u64);
                    }
                    off -= len;
                }
                None
            }
        }
    }

    fn block(&self, part: u16, lbn: u64) -> Result<Vec<u8>, UdfError> {
        let lba = self
            .resolve(part, lbn)
            .ok_or_else(|| UdfError::Malformed(format!("Block {part}:{lbn} nicht abbildbar")))?;
        self.raw_block(lba)
    }

    fn read_fe(&self, part: u16, lbn: u64) -> Result<Option<Fe>, UdfError> {
        let block = self.block(part, lbn)?;
        Ok(parse_fe(&block))
    }

    /// Follow the allocation descriptors of one entry and read its data.
    /// `prefix`: return at most `max` bytes instead of refusing larger entries.
    fn entry_data(
        &self,
        part: u16,
        fe: &Fe,
        max: usize,
        prefix: bool,
    ) -> Result<Vec<u8>, UdfError> {
        if fe.file_type != 5 && fe.file_type != 4 {
            return Ok(Vec::new());
        }
        if fe.info_len > max as u64 && !prefix {
            return Err(UdfError::TooLarge);
        }
        match &fe.data {
            FeData::Inline(bytes) => {
                let n = (fe.info_len.min(max as u64) as usize).min(bytes.len());
                Ok(bytes[..n].to_vec())
            }
            FeData::Ads { ad_type, bytes } => {
                let extents = self.ad_extents(part, *ad_type, bytes, 0)?;
                let mut out = Vec::with_capacity(fe.info_len.min(max as u64) as usize);
                let mut remaining = fe.info_len.min(max as u64);
                for ext in extents {
                    if remaining == 0 || out.len() >= max {
                        break;
                    }
                    let take = ext.len.min(remaining);
                    if ext.zero {
                        out.resize(out.len() + take as usize, 0);
                    } else {
                        let mut done = 0u64;
                        while done < take {
                            let block = self.block(ext.part, ext.lba + done / BLOCK as u64)?;
                            let in_block = (done % BLOCK as u64) as usize;
                            let n = ((take - done) as usize).min(BLOCK - in_block);
                            out.extend_from_slice(&block[in_block..in_block + n]);
                            done += n as u64;
                        }
                    }
                    remaining -= take;
                }
                out.truncate(fe.info_len.min(max as u64) as usize);
                Ok(out)
            }
        }
    }

    fn ad_extents(
        &self,
        default_part: u16,
        ad_type: u8,
        bytes: &[u8],
        depth: usize,
    ) -> Result<Vec<Extent>, UdfError> {
        let mut out: Vec<Extent> = Vec::new();
        let entry_size = match ad_type {
            0 => 8,
            1 => 16,
            2 => 20,
            _ => return Ok(out),
        };
        let mut buf = bytes.to_vec();
        let mut p = 0usize;
        let mut chain = 0usize;
        loop {
            if p + entry_size > buf.len() || out.len() >= MAX_EXTENTS {
                break;
            }
            let first = le32(&buf, p);
            let len = (first & 0x3FFF_FFFF) as u64;
            let etype = first >> 30;
            if etype == 3 {
                // Next allocation extent descriptor (tag 258).
                chain += 1;
                if chain > MAX_AED_CHAIN || depth > 2 {
                    return Err(UdfError::Malformed("AD-Kette zu lang".into()));
                }
                let (lbn, part) = match ad_type {
                    0 => (le32(&buf, p + 4) as u64, default_part),
                    1 => (le32(&buf, p + 4) as u64, le16(&buf, p + 8)),
                    _ => (le32(&buf, p + 12) as u64, le16(&buf, p + 16)),
                };
                let block = self.block(part, lbn)?;
                if !tag_ok(&block) || tag_id(&block) != 258 {
                    return Err(UdfError::Malformed(
                        "Allocation Extent Descriptor ungültig".into(),
                    ));
                }
                let ad_len = (le32(&block, 20) as usize).min(BLOCK - 24);
                buf = block[24..24 + ad_len].to_vec();
                p = 0;
                continue;
            }
            let (lba, part) = match ad_type {
                0 => (le32(&buf, p + 4) as u64, default_part),
                1 => (le32(&buf, p + 4) as u64, le16(&buf, p + 8)),
                _ => (le32(&buf, p + 12) as u64, le16(&buf, p + 16)),
            };
            p += entry_size;
            if len == 0 {
                continue;
            }
            out.push(Extent {
                part,
                lba,
                len,
                zero: etype != 0,
            });
        }
        Ok(out)
    }

    /// Parse the File Identifier Descriptors of a directory. FIDs may cross
    /// block boundaries (ECMA-167 4/14.4), so the data is read as one stream.
    fn dir_entries(&self, data: &[u8]) -> Vec<DirEntry> {
        let mut out = Vec::new();
        let mut p = 0usize;
        while p + 38 <= data.len() {
            if !tag_like(data, p) || le16(data, p) != 257 {
                // Padding at the end of a block: continue at the next block.
                let next = (p / BLOCK + 1) * BLOCK;
                if next >= data.len() || data[p..next].iter().any(|b| *b != 0) {
                    break;
                }
                p = next;
                continue;
            }
            let file_char = data[p + 18];
            let l_fi = data[p + 19] as usize;
            let l_iu = le16(data, p + 36) as usize;
            let total = (38 + l_iu + l_fi + 3) & !3;
            if p + total > data.len() {
                break;
            }
            let raw = &data[p + 38 + l_iu..p + 38 + l_iu + l_fi];
            let part = le16(data, p + 28);
            let lbn = le32(data, p + 24) as u64;
            p += total;
            if file_char & 0x0C != 0 || raw.is_empty() {
                continue;
            }
            if let Some(name) = decode_name(raw) {
                out.push(DirEntry { name, part, lbn });
            }
        }
        out
    }

    fn lookup(&self, path: &str) -> Result<Option<(u16, u64)>, UdfError> {
        let comps: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
        let mut cur = self.root;
        for comp in &comps {
            let Some(fe) = self.read_fe(cur.0, cur.1)? else {
                return Ok(None);
            };
            if fe.file_type != 4 {
                return Ok(None);
            }
            let data = self.entry_data(cur.0, &fe, MAX_FILE_BYTES, false)?;
            let entries = self.dir_entries(&data);
            let hit = entries
                .iter()
                .find(|e| e.name == *comp)
                .or_else(|| entries.iter().find(|e| e.name.eq_ignore_ascii_case(comp)));
            match hit {
                Some(e) => cur = (e.part, e.lbn),
                None => return Ok(None),
            }
        }
        Ok(Some(cur))
    }

    /// Read one regular file; `None` when it does not exist.
    pub fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, UdfError> {
        self.read_file_limited(path, MAX_FILE_BYTES)
    }

    /// Like [`read_file`](Self::read_file), but refuses files above `max`.
    pub fn read_file_limited(&self, path: &str, max: usize) -> Result<Option<Vec<u8>>, UdfError> {
        let Some((part, lbn)) = self.lookup(path)? else {
            return Ok(None);
        };
        let Some(fe) = self.read_fe(part, lbn)? else {
            return Ok(None);
        };
        if fe.file_type != 5 {
            return Ok(None);
        }
        Ok(Some(self.entry_data(part, &fe, max, false)?))
    }

    /// First `n` bytes of a regular file (all of it when shorter); `None`
    /// when it does not exist. For headers of large files (MKB, certificates).
    pub fn read_file_prefix(&self, path: &str, n: usize) -> Result<Option<Vec<u8>>, UdfError> {
        let Some((part, lbn)) = self.lookup(path)? else {
            return Ok(None);
        };
        let Some(fe) = self.read_fe(part, lbn)? else {
            return Ok(None);
        };
        if fe.file_type != 5 {
            return Ok(None);
        }
        Ok(Some(self.entry_data(part, &fe, n, true)?))
    }

    /// Names in a directory; `None` when it does not exist.
    pub fn list_dir(&self, path: &str) -> Result<Option<Vec<String>>, UdfError> {
        let Some((part, lbn)) = self.lookup(path)? else {
            return Ok(None);
        };
        let Some(fe) = self.read_fe(part, lbn)? else {
            return Ok(None);
        };
        if fe.file_type != 4 {
            return Ok(None);
        }
        let data = self.entry_data(part, &fe, MAX_FILE_BYTES, false)?;
        Ok(Some(
            self.dir_entries(&data)
                .into_iter()
                .map(|e| e.name)
                .collect(),
        ))
    }
}

#[derive(Debug, Clone, Copy)]
struct Extent {
    part: u16,
    lba: u64,
    len: u64,
    zero: bool,
}

/// FID tags are small and not CRC-checked here; only a plausible id is needed.
fn tag_like(chunk: &[u8], p: usize) -> bool {
    let id = le16(chunk, p);
    id != 0 && id < 0x400
}

struct DirEntry {
    name: String,
    part: u16,
    lbn: u64,
}

fn decode_name(raw: &[u8]) -> Option<String> {
    match raw[0] {
        8 => Some(raw[1..].iter().map(|b| *b as char).collect()),
        16 => {
            let units: Vec<u16> = raw[1..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            let s: String = char::decode_utf16(units).filter_map(|r| r.ok()).collect();
            (!s.is_empty()).then_some(s)
        }
        _ => None,
    }
}

enum FeData {
    Inline(Vec<u8>),
    Ads { ad_type: u8, bytes: Vec<u8> },
}

struct Fe {
    file_type: u8,
    info_len: u64,
    data: FeData,
}

fn parse_fe(block: &[u8]) -> Option<Fe> {
    if block.len() < BLOCK || !tag_ok(block) {
        return None;
    }
    let id = tag_id(block);
    if id != 261 && id != 266 {
        return None;
    }
    if le16(block, 20) != 4 {
        return None;
    }
    let file_type = block[27];
    let ad_type = (le16(block, 34) & 7) as u8;
    let info_len = le64(block, 56);
    let (l_ea, l_ad, header): (usize, usize, usize) = if id == 266 {
        (le32(block, 208) as usize, le32(block, 212) as usize, 216)
    } else {
        (le32(block, 168) as usize, le32(block, 172) as usize, 176)
    };
    let start = header.checked_add(l_ea)?;
    let end = start.checked_add(l_ad)?.min(BLOCK);
    if start > BLOCK || end < start {
        return None;
    }
    let data = if ad_type == 3 {
        FeData::Inline(block[start..end].to_vec())
    } else {
        FeData::Ads {
            ad_type,
            bytes: block[start..end].to_vec(),
        }
    };
    Some(Fe {
        file_type,
        info_len,
        data,
    })
}

fn read_block(file: &mut File, size: u64, lba: u64) -> Result<Vec<u8>, UdfError> {
    let end = lba
        .checked_mul(BLOCK as u64)
        .and_then(|o| o.checked_add(BLOCK as u64))
        .ok_or(UdfError::NotUdf)?;
    if end > size {
        return Err(UdfError::NotUdf);
    }
    file.seek(SeekFrom::Start(lba * BLOCK as u64))?;
    let mut buf = vec![0u8; BLOCK];
    file.read_exact(&mut buf)?;
    Ok(buf)
}
