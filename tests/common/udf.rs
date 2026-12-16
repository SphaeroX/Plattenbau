//! Minimal UDF 2.50 image builder for tests.
//!
//! Builds only what the UDF reader needs: AVDP, Volume Descriptor Sequence
//! (PVD, two Partition Descriptors, LVD with a Type-1 map for the data
//! partition and a Type-2 metadata map), the Metadata File, FSD, directory
//! File Identifiers and file entries (FE and EFE). File data lives either in
//! the physical data partition (long_ad), in the metadata partition (short_ad,
//! optionally chained through an Allocation Extent Descriptor) or inline
//! (embedded).
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

const SEC: usize = 2048;
const VDS_BLOCK: usize = 257;
const PD0_START: usize = 300;
const PD1_START: usize = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdMode {
    /// Data in the physical data partition, long_ad (the normal case).
    Long,
    /// Data in the metadata partition, short_ad.
    Short,
    /// Data inline in the File Entry.
    Embedded,
    /// short_ad chain: the FE points to an Allocation Extent Descriptor.
    ShortChain,
}

pub struct UdfBuilder {
    files: Vec<(String, Vec<u8>, AdMode)>,
    old_fe: Option<String>,
    corrupt_tag: Option<String>,
    block_size: Option<u32>,
    unknown_map: bool,
}

impl UdfBuilder {
    pub fn new() -> Self {
        Self {
            files: Vec::new(),
            old_fe: None,
            corrupt_tag: None,
            block_size: None,
            unknown_map: false,
        }
    }

    pub fn add_file(mut self, path: &str, data: &[u8]) -> Self {
        self.files
            .push((path.to_string(), data.to_vec(), AdMode::Long));
        self
    }

    pub fn add_file_mode(mut self, path: &str, data: &[u8], mode: AdMode) -> Self {
        self.files.push((path.to_string(), data.to_vec(), mode));
        self
    }

    /// Write this file's File Entry as plain FE (tag 261) instead of EFE (266).
    pub fn with_old_fe(mut self, path: &str) -> Self {
        self.old_fe = Some(path.to_string());
        self
    }

    /// Break the descriptor checksum of this file's File Entry.
    pub fn corrupt_tag(mut self, path: &str) -> Self {
        self.corrupt_tag = Some(path.to_string());
        self
    }

    /// Write a wrong logical block size into the LVD.
    pub fn block_size(mut self, v: u32) -> Self {
        self.block_size = Some(v);
        self
    }

    /// Append a third, unknown partition map after the metadata map.
    pub fn with_unknown_map(mut self) -> Self {
        self.unknown_map = true;
        self
    }

    pub fn write(&self, dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, self.bytes()).unwrap();
        p
    }

    pub fn bytes(&self) -> Vec<u8> {
        build(self)
    }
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

/// Finish a descriptor tag at the start of `block` (crc over the rest of the block).
fn finish_tag(block: &mut [u8], id: u16, loc: u32) {
    put16(block, 0, id);
    put16(block, 2, 3);
    put16(block, 6, 0);
    put32(block, 12, loc);
    put16(block, 10, (block.len() - 16) as u16);
    let crc = crc16(&block[16..]);
    put16(block, 8, crc);
    let mut sum: u8 = 0;
    for i in (0..4).chain(5..16) {
        sum = sum.wrapping_add(block[i]);
    }
    block[4] = sum;
}

fn alloc(meta: &mut Vec<Vec<u8>>, block: Vec<u8>) -> u32 {
    let n = meta.len() as u32;
    meta.push(block);
    n
}

fn short_ad(lba: u32, len: u32) -> [u8; 8] {
    let mut a = [0u8; 8];
    a[0..4].copy_from_slice(&len.to_le_bytes());
    a[4..8].copy_from_slice(&lba.to_le_bytes());
    a
}

fn long_ad(lba: u32, part: u16, len: u32) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[0..4].copy_from_slice(&len.to_le_bytes());
    a[4..8].copy_from_slice(&lba.to_le_bytes());
    a[8..10].copy_from_slice(&part.to_le_bytes());
    a
}

/// File Entry (261) or Extended File Entry (266) block.
fn fe_block(
    old_fe: bool,
    loc: u32,
    file_type: u8,
    flags: u16,
    info_len: u64,
    ad_bytes: &[u8],
    inline: Option<&[u8]>,
) -> Vec<u8> {
    let header = if old_fe { 176 } else { 216 };
    let mut b = vec![0u8; SEC];
    // ICB tag at 16: strategy type 4 @20, file type @27, flags @34
    put16(&mut b, 20, 4);
    b[27] = file_type;
    put16(&mut b, 34, flags);
    put64(&mut b, 56, info_len);
    let l_ad = inline.map_or(ad_bytes.len(), |d| d.len());
    if !old_fe {
        put32(&mut b, 208, 0); // L_EA
        put32(&mut b, 212, l_ad as u32);
    } else {
        put32(&mut b, 168, 0);
        put32(&mut b, 172, l_ad as u32);
    }
    if let Some(data) = inline {
        let n = data.len().min(SEC - header);
        b[header..header + n].copy_from_slice(&data[..n]);
    } else {
        let n = ad_bytes.len().min(SEC - header);
        b[header..header + n].copy_from_slice(&ad_bytes[..n]);
    }
    finish_tag(&mut b, if old_fe { 261 } else { 266 }, loc);
    b
}

fn fid(name: &str, file_char: u8, fe_lbn: u32) -> Vec<u8> {
    let raw: Vec<u8> = if name.is_empty() {
        Vec::new()
    } else {
        let mut v = vec![8u8];
        v.extend_from_slice(name.as_bytes());
        v
    };
    let total = (38 + raw.len() + 3) & !3;
    let mut v = vec![0u8; total];
    put16(&mut v, 0, 257);
    put16(&mut v, 2, 3);
    v[18] = file_char;
    v[19] = raw.len() as u8;
    // icb long_ad at 20
    v[20..36].copy_from_slice(&long_ad(fe_lbn, 1, 0));
    put16(&mut v, 36, 0);
    v[38..38 + raw.len()].copy_from_slice(&raw);
    v
}

fn build(builder: &UdfBuilder) -> Vec<u8> {
    // ---- collect directories ----
    let mut dirs: Vec<String> = vec![String::new()];
    for (path, _, _) in &builder.files {
        let parts: Vec<&str> = path.split('/').collect();
        let mut cur = String::new();
        for p in &parts[..parts.len() - 1] {
            cur = if cur.is_empty() {
                p.to_string()
            } else {
                format!("{cur}/{p}")
            };
            if !dirs.contains(&cur) {
                dirs.push(cur.clone());
            }
        }
    }
    dirs.sort_by_key(|d| (d.matches('/').count(), d.clone()));
    let dir_idx = |p: &str| dirs.iter().position(|d| d == p).unwrap();

    // ---- allocate metadata blocks: 0 = FSD ----
    let mut meta: Vec<Vec<u8>> = vec![vec![0u8; SEC]];
    // FE lbns for dirs and files
    let mut dir_fe: Vec<u32> = Vec::new();
    for _ in &dirs {
        dir_fe.push(alloc(&mut meta, vec![0u8; SEC]));
    }
    let mut file_fe: Vec<u32> = Vec::new();
    for _ in &builder.files {
        file_fe.push(alloc(&mut meta, vec![0u8; SEC]));
    }

    // ---- physical data partition (PD0): long_ad data ----
    let mut pd0: Vec<u8> = Vec::new();
    let mut pd0_lba: Vec<Option<u32>> = vec![None; builder.files.len()];
    for (i, (_, data, mode)) in builder.files.iter().enumerate() {
        if *mode == AdMode::Long && !data.is_empty() {
            let blocks = data.len().div_ceil(SEC);
            let lba = (pd0.len() / SEC) as u32;
            pd0_lba[i] = Some(lba);
            pd0.resize(pd0.len() + blocks * SEC, 0);
            pd0[lba as usize * SEC..lba as usize * SEC + data.len()].copy_from_slice(data);
        }
    }

    // ---- file entries ----
    for (i, (_, data, mode)) in builder.files.iter().enumerate() {
        let lbn = file_fe[i];
        let old = builder.old_fe.as_deref() == Some(builder.files[i].0.as_str());
        let block = match mode {
            AdMode::Embedded => fe_block(old, lbn, 5, 3, data.len() as u64, &[], Some(data)),
            AdMode::Long => {
                let ads: Vec<u8> = match pd0_lba[i] {
                    Some(lba) => long_ad(lba, 0, data.len() as u32).to_vec(),
                    None => Vec::new(),
                };
                fe_block(old, lbn, 5, 1, data.len() as u64, &ads, None)
            }
            AdMode::Short => {
                let blocks = data.len().div_ceil(SEC);
                let first = meta.len() as u32;
                for k in 0..blocks {
                    let mut b = vec![0u8; SEC];
                    let start = k * SEC;
                    let end = (start + SEC).min(data.len());
                    b[..end - start].copy_from_slice(&data[start..end]);
                    alloc(&mut meta, b);
                }
                let ads: Vec<u8> = if data.is_empty() {
                    Vec::new()
                } else {
                    short_ad(first, data.len() as u32).to_vec()
                };
                fe_block(old, lbn, 5, 0, data.len() as u64, &ads, None)
            }
            AdMode::ShortChain => {
                // two extents, referenced through an Allocation Extent Descriptor
                let half = data.len() / 2;
                let parts = [&data[..half], &data[half..]];
                let mut ads = Vec::new();
                for part in parts {
                    if part.is_empty() {
                        continue;
                    }
                    let blocks = part.len().div_ceil(SEC);
                    let first = meta.len() as u32;
                    for k in 0..blocks {
                        let mut b = vec![0u8; SEC];
                        let start = k * SEC;
                        let end = (start + SEC).min(part.len());
                        b[..end - start].copy_from_slice(&part[start..end]);
                        alloc(&mut meta, b);
                    }
                    ads.extend_from_slice(&short_ad(first, part.len() as u32));
                }
                let aed_lbn = {
                    let mut b = vec![0u8; SEC];
                    put32(&mut b, 16, 0); // previous AED
                    put32(&mut b, 20, ads.len() as u32);
                    b[24..24 + ads.len()].copy_from_slice(&ads);
                    finish_tag(&mut b, 258, 0);
                    alloc(&mut meta, b)
                };
                let link = short_ad(aed_lbn, 0);
                // mark as "next AD extent": top two bits of the length word
                let mut link = link;
                link[0..4].copy_from_slice(&(3u32 << 30).to_le_bytes());
                fe_block(old, lbn, 5, 0, data.len() as u64, &link, None)
            }
        };
        meta[lbn as usize] = block;
    }

    // ---- directories ----
    // children of each dir: (name, is_dir, target index)
    let mut children: Vec<Vec<(String, bool, usize)>> = vec![Vec::new(); dirs.len()];
    for (i, (path, _, _)) in builder.files.iter().enumerate() {
        let parent = path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        let name = path.rsplit('/').next().unwrap().to_string();
        children[dir_idx(parent)].push((name, false, i));
    }
    for (di, d) in dirs.iter().enumerate() {
        if d.is_empty() {
            continue;
        }
        let parent = d.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        let name = d.rsplit('/').next().unwrap().to_string();
        children[dir_idx(parent)].push((name, true, di));
    }
    for c in &mut children {
        c.sort_by(|a, b| a.0.cmp(&b.0));
    }
    for (di, d) in dirs.iter().enumerate() {
        let mut data: Vec<u8> = Vec::new();
        // parent FID (must be skipped by readers)
        data.extend_from_slice(&fid("", 0x08, dir_fe[di]));
        for (name, is_dir, idx) in &children[di] {
            let target = if *is_dir { dir_fe[*idx] } else { file_fe[*idx] };
            data.extend_from_slice(&fid(name, if *is_dir { 0x02 } else { 0x00 }, target));
        }
        // pad to block
        while !data.len().is_multiple_of(SEC) {
            data.push(0);
        }
        // wait: info length excludes padding? keep exact length before padding
        let info_len = {
            let mut exact = 0usize;
            exact += 40;
            for (name, _, _) in &children[di] {
                let raw = 1 + name.len();
                exact += (38 + raw + 3) & !3;
            }
            exact
        };
        let first = meta.len() as u32;
        for chunk in data.chunks(SEC) {
            alloc(&mut meta, chunk.to_vec());
        }
        let ads = short_ad(first, info_len as u32);
        let lbn = dir_fe[di];
        meta[lbn as usize] = fe_block(false, lbn, 4, 0, info_len as u64, &ads, None);
        let _ = d;
    }

    // ---- FSD ----
    {
        let mut b = vec![0u8; SEC];
        b[400..416].copy_from_slice(&long_ad(dir_fe[0], 1, 2048));
        finish_tag(&mut b, 256, 0);
        meta[0] = b;
    }

    // ---- Metadata File EFE (PD1 rel 0) ----
    let meta_len = meta.len() * SEC;
    let mut ads = Vec::new();
    if meta.len() >= 4 {
        let half = meta.len() / 2;
        ads.extend_from_slice(&short_ad(1, (half * SEC) as u32));
        ads.extend_from_slice(&short_ad(
            1 + half as u32,
            ((meta.len() - half) * SEC) as u32,
        ));
    } else {
        ads.extend_from_slice(&short_ad(1, meta_len as u32));
    }
    let meta_fe = fe_block(false, 0, 250, 0, meta_len as u64, &ads, None);

    // ---- image ----
    let total_blocks = PD1_START + 1 + meta.len() + 8;
    let mut img = vec![0u8; total_blocks * SEC];

    // AVDP @ 256: main VDS extent, reserve VDS extent
    {
        let mut b = vec![0u8; SEC];
        put32(&mut b, 16, (16 * SEC) as u32);
        put32(&mut b, 20, VDS_BLOCK as u32);
        put32(&mut b, 24, (16 * SEC) as u32);
        put32(&mut b, 28, (VDS_BLOCK + 32) as u32);
        finish_tag(&mut b, 2, 256);
        img[256 * SEC..257 * SEC].copy_from_slice(&b);
    }
    // PVD
    {
        let mut b = vec![0u8; SEC];
        put32(&mut b, 16, 1);
        finish_tag(&mut b, 1, VDS_BLOCK as u32);
        img[VDS_BLOCK * SEC..(VDS_BLOCK + 1) * SEC].copy_from_slice(&b);
    }
    // PD 0
    let pd_block = |part_num: u16, start: u32, num: u32, loc: u32| -> Vec<u8> {
        let mut b = vec![0u8; SEC];
        put32(&mut b, 16, 1);
        put16(&mut b, 22, part_num);
        put32(&mut b, 188, start);
        put32(&mut b, 192, num);
        finish_tag(&mut b, 5, loc);
        b
    };
    img[(VDS_BLOCK + 1) * SEC..(VDS_BLOCK + 2) * SEC].copy_from_slice(&pd_block(
        0,
        PD0_START as u32,
        1200,
        (VDS_BLOCK + 1) as u32,
    ));
    img[(VDS_BLOCK + 2) * SEC..(VDS_BLOCK + 3) * SEC].copy_from_slice(&pd_block(
        1,
        PD1_START as u32,
        (1 + meta.len()) as u32,
        (VDS_BLOCK + 2) as u32,
    ));

    // LVD
    {
        let mut b = vec![0u8; SEC];
        put32(&mut b, 16, 1);
        put32(&mut b, 212, builder.block_size.unwrap_or(SEC as u32));
        // FSD long_ad @248 -> metadata partition (map index 1), lbn 0
        b[248..264].copy_from_slice(&long_ad(0, 1, SEC as u32));
        put32(
            &mut b,
            264,
            if builder.unknown_map {
                6 + 64 + 6
            } else {
                6 + 64
            },
        );
        put32(&mut b, 268, if builder.unknown_map { 3 } else { 2 });
        // map 0: type 1, len 6, vol_seq 1, partition 0
        let m0 = 440;
        b[m0] = 1;
        b[m0 + 1] = 6;
        put16(&mut b, m0 + 2, 1);
        put16(&mut b, m0 + 4, 0);
        // map 1: type 2, len 64, "*UDF Metadata Partition" identifier
        let m1 = m0 + 6;
        b[m1] = 2;
        b[m1 + 1] = 64;
        let ident = b"*UDF Metadata Partition";
        b[m1 + 5..m1 + 5 + 23].copy_from_slice(ident);
        put16(&mut b, m1 + 36, 1);
        put16(&mut b, m1 + 38, 1);
        put32(&mut b, m1 + 40, 0);
        put32(&mut b, m1 + 44, 0);
        put32(&mut b, m1 + 48, 0);
        put32(&mut b, m1 + 52, 0);
        put16(&mut b, m1 + 56, 0);
        b[m1 + 58] = 0;
        if builder.unknown_map {
            let m2 = m1 + 64;
            b[m2] = 99;
            b[m2 + 1] = 6;
        }
        finish_tag(&mut b, 6, (VDS_BLOCK + 3) as u32);
        img[(VDS_BLOCK + 3) * SEC..(VDS_BLOCK + 4) * SEC].copy_from_slice(&b);
    }
    // Terminator
    {
        let mut b = vec![0u8; SEC];
        finish_tag(&mut b, 8, (VDS_BLOCK + 4) as u32);
        img[(VDS_BLOCK + 4) * SEC..(VDS_BLOCK + 5) * SEC].copy_from_slice(&b);
    }

    // PD0 data
    let off0 = PD0_START * SEC;
    img[off0..off0 + pd0.len()].copy_from_slice(&pd0);
    // PD1: metadata file EFE at rel 0, content at rel 1..
    let off1 = PD1_START * SEC;
    img[off1..off1 + SEC].copy_from_slice(&meta_fe);
    for (k, block) in meta.iter().enumerate() {
        let off = off1 + (1 + k) * SEC;
        img[off..off + SEC].copy_from_slice(block);
    }

    // corrupt a File Entry tag checksum if requested
    if let Some(path) = &builder.corrupt_tag
        && let Some(i) = builder.files.iter().position(|(p, _, _)| p == path)
    {
        let lbn = file_fe[i] as usize;
        let off = off1 + (1 + lbn) * SEC;
        img[off + 4] ^= 0xFF;
    }
    img
}
