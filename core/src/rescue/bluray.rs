//! Sector-exact rescue of a Blu-ray title (Task_34).
//!
//! The playlist's stream files are copied still encrypted, one aligned
//! 6144-byte unit at a time; units that stay unreadable are replaced by 32 TS
//! null packets whose TP_extra_header marks them unencrypted, so libaacs
//! (`aacs_decrypt_unit`) leaves them alone. Everything else the disc needs
//! (`AACS/`, `BDMV/` without streams, `CERTIFICATE/`) is copied as is; FFmpeg
//! then opens the copy with `bluray:` (VUK from KEYDB or cache as before).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::sectors::{
    RescueOptions, SectorError, SectorProgress, SectorReport, SectorSource, rescue_sectors,
};
use crate::process::CancelToken;

/// Aligned unit: 32 source packets of 192 bytes (AACS encryption unit).
pub const UNIT: usize = 6144;
const PACKET: usize = 192;

/// One unit of TS null packets (PID 0x1FFF), marked as not encrypted.
pub fn null_unit() -> Vec<u8> {
    let mut u = Vec::with_capacity(UNIT);
    for _ in 0..UNIT / PACKET {
        // TP_extra_header: copy_permission_indicator 00, arrival time 0.
        u.extend_from_slice(&[0, 0, 0, 0]);
        u.extend_from_slice(&[0x47, 0x1F, 0xFF, 0x10]);
        u.extend(std::iter::repeat_n(0xFF, PACKET - 8));
    }
    u
}

/// Stream file read in units through the file system (the drive's UDF driver).
pub struct FileSectorSource {
    file: File,
    len: u64,
}

impl FileSectorSource {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self { file, len })
    }
}

impl SectorSource for FileSectorSource {
    fn sector_size(&self) -> usize {
        UNIT
    }
    fn sector_count(&self) -> u64 {
        self.len.div_ceil(UNIT as u64)
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), String> {
        let start = lba * UNIT as u64;
        let want = (buf.len() as u64).min(self.len.saturating_sub(start)) as usize;
        buf.fill(0);
        self.file
            .seek(SeekFrom::Start(start))
            .map_err(|e| e.to_string())?;
        self.file
            .read_exact(&mut buf[..want])
            .map_err(|e| e.to_string())
    }
}

/// Default opener for [`rescue_bluray_title`].
pub fn open_file(path: &Path) -> std::io::Result<Box<dyn SectorSource>> {
    Ok(Box::new(FileSectorSource::open(path)?))
}

/// Any unit source, filled with null units instead of zeros.
struct NullFilled<'a>(&'a mut dyn SectorSource);

impl SectorSource for NullFilled<'_> {
    fn sector_size(&self) -> usize {
        self.0.sector_size()
    }
    fn sector_count(&self) -> u64 {
        self.0.sector_count()
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), String> {
        self.0.read(lba, buf)
    }
    fn fill(&self, _lba: u64, buf: &mut [u8]) {
        let unit = null_unit();
        for chunk in buf.chunks_mut(UNIT) {
            chunk.copy_from_slice(&unit[..chunk.len()]);
        }
    }
}

#[derive(Debug, Clone)]
pub struct BlurayRescue {
    /// Disc root of the copy (open with `bluray:`).
    pub root: PathBuf,
    /// All stream files together; unit numbers count across the files.
    pub report: SectorReport,
}

fn io_err(path: &Path, e: std::io::Error) -> SectorError {
    SectorError::Io(format!("{}: {e}", path.display()))
}

/// Copy `from` to `to` recursively, leaving out `skip`.
fn copy_tree(from: &Path, to: &Path, skip: &Path) -> Result<(), SectorError> {
    std::fs::create_dir_all(to).map_err(|e| io_err(to, e))?;
    for entry in std::fs::read_dir(from).map_err(|e| io_err(from, e))? {
        let entry = entry.map_err(|e| io_err(from, e))?;
        let p = entry.path();
        let target = to.join(entry.file_name());
        if p == skip {
            continue;
        }
        if p.is_dir() {
            copy_tree(&p, &target, skip)?;
        } else {
            std::fs::copy(&p, &target).map_err(|e| io_err(&p, e))?;
        }
    }
    Ok(())
}

/// Rescue the stream files of `clips` (clip ids in play order) from the disc at
/// `disc_root` into a disc copy at `dest`. Each stream file keeps its mapfile
/// (`<clip>.m2ts.map.json`) so a cancelled run continues later.
#[allow(clippy::too_many_arguments)]
pub fn rescue_bluray_title(
    disc_root: &Path,
    clips: &[String],
    dest: &Path,
    opts: &RescueOptions,
    now: &dyn Fn() -> Duration,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(SectorProgress),
    open: &dyn Fn(&Path) -> std::io::Result<Box<dyn SectorSource>>,
) -> Result<BlurayRescue, SectorError> {
    if cancel.is_cancelled() {
        return Err(SectorError::Cancelled);
    }
    let streams = disc_root.join("BDMV").join("STREAM");
    for dir in ["AACS", "BDMV", "CERTIFICATE"] {
        let from = disc_root.join(dir);
        if from.is_dir() {
            copy_tree(&from, &dest.join(dir), &streams)?;
        }
    }
    let out_streams = dest.join("BDMV").join("STREAM");
    std::fs::create_dir_all(&out_streams).map_err(|e| io_err(&out_streams, e))?;

    let mut unique: Vec<&String> = Vec::new();
    for c in clips {
        if !unique.contains(&c) {
            unique.push(c);
        }
    }
    let files: Vec<(PathBuf, u64)> = unique
        .iter()
        .map(|c| {
            let p = streams.join(format!("{c}.m2ts"));
            let len = std::fs::metadata(&p).map_err(|e| io_err(&p, e))?.len();
            Ok((p, len))
        })
        .collect::<Result<_, SectorError>>()?;
    let total: u64 = files.iter().map(|(_, l)| l.div_ceil(UNIT as u64)).sum();

    let mut report = SectorReport {
        total,
        good: 0,
        bad: Vec::new(),
        timed_out: false,
        sector_size: UNIT,
    };
    let mut base = 0u64;
    let started = now();
    for (path, len) in files {
        let name = path.file_name().unwrap_or_default();
        let image = out_streams.join(name);
        let mut map = image.clone().into_os_string();
        map.push(".map.json");
        let map = PathBuf::from(map);
        // The time limit counts for the whole title, not per file.
        let left = opts
            .time_limit
            .map(|l| l.saturating_sub(now().saturating_sub(started)));
        let file_opts = RescueOptions {
            time_limit: left,
            ..opts.clone()
        };
        let mut src = open(&path).map_err(|e| io_err(&path, e))?;
        let mut filled = NullFilled(src.as_mut());
        let (good_before, done_before) = (report.good, base);
        let mut sink = |p: SectorProgress| {
            progress(SectorProgress {
                pass: p.pass,
                done: done_before + p.done,
                total,
                good: good_before + p.good,
                bad: p.bad,
            })
        };
        let r = rescue_sectors(
            &mut filled,
            &image,
            &map,
            &file_opts,
            now,
            cancel,
            &mut sink,
        )?;
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&image)
            .map_err(|e| io_err(&image, e))?;
        file.set_len(len).map_err(|e| io_err(&image, e))?;
        report.good += r.good;
        report.timed_out |= r.timed_out;
        report
            .bad
            .extend(r.bad.iter().map(|(s, e)| (base + s, base + e)));
        base += r.total;
    }
    Ok(BlurayRescue {
        root: dest.to_path_buf(),
        report,
    })
}
