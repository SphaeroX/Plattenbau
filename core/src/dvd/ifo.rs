//! Where a DVD title lies on the disc (Task_34): title table of
//! `VIDEO_TS.IFO`, PTT/PGC tables and cell playback list of `VTS_xx_0.IFO`.
//! Only what the sector rescue needs; FFmpeg reads the titles itself.
//!
//! All values are big endian. Sector numbers of cells count from the start of
//! the VTS title VOBs (VTSTT_VOBS); the title table holds absolute sectors.

use std::path::{Path, PathBuf};

const SECTOR: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("IFO: {0}")]
pub struct IfoError(pub String);

fn err<T>(msg: impl Into<String>) -> Result<T, IfoError> {
    Err(IfoError(msg.into()))
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, IfoError> {
    b.get(at..at + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
        .ok_or_else(|| IfoError(format!("zu kurz (Offset {at})")))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, IfoError> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| IfoError(format!("zu kurz (Offset {at})")))
}

fn u8_at(b: &[u8], at: usize) -> Result<u8, IfoError> {
    b.get(at)
        .copied()
        .ok_or_else(|| IfoError(format!("zu kurz (Offset {at})")))
}

/// `(vts number, title number inside the VTS, absolute start sector of the
/// VTS)` of the 1-based `title` from `VIDEO_TS.IFO`.
pub fn title_location(vmg: &[u8], title: u32) -> Result<(u8, u8, u32), IfoError> {
    if vmg.get(..12) != Some(b"DVDVIDEO-VMG".as_slice()) {
        return err("keine VMG-Kennung");
    }
    let table = u32_at(vmg, 0xC4)? as usize * SECTOR;
    let count = u16_at(vmg, table)? as u32;
    if title == 0 || title > count {
        return err(format!("Titel {title} fehlt (Disc hat {count})"));
    }
    let e = table + 8 + 12 * (title as usize - 1);
    Ok((u8_at(vmg, e + 6)?, u8_at(vmg, e + 7)?, u32_at(vmg, e + 8)?))
}

/// Sector offset of VTSTT_VOBS from the start of the VTS.
pub fn vobs_offset(vts: &[u8]) -> Result<u32, IfoError> {
    if vts.get(..12) != Some(b"DVDVIDEO-VTS".as_slice()) {
        return err("keine VTS-Kennung");
    }
    u32_at(vts, 0xC4)
}

/// Cells `(first, last)` (inclusive, relative to VTSTT_VOBS) of the title
/// `vts_ttn` in play order: its PGC from the first chapter's program on.
/// In angle blocks only the first angle is taken.
pub fn title_cells(vts: &[u8], vts_ttn: u8) -> Result<Vec<(u32, u32)>, IfoError> {
    let (pgc, pgn) = title_pgc(vts, vts_ttn)?;
    let programs = u8_at(vts, pgc + 2)?;
    let cells = u8_at(vts, pgc + 3)?;
    if pgn == 0 || pgn > u16::from(programs) {
        return err(format!("Programm {pgn} fehlt"));
    }
    let pmap = pgc + u16_at(vts, pgc + 0xE6)? as usize;
    let first_cell = u8_at(vts, pmap + pgn as usize - 1)?.max(1);
    let cpb = pgc + u16_at(vts, pgc + 0xE8)? as usize;

    let mut out = Vec::new();
    for c in first_cell..=cells {
        let at = cpb + 24 * (c as usize - 1);
        let flags = u8_at(vts, at)?;
        let (mode, ty) = (flags >> 6, (flags >> 4) & 3);
        // Angle block: keep the first cell (mode 1), skip the other angles.
        if ty == 1 && mode >= 2 {
            continue;
        }
        let first = u32_at(vts, at + 8)?;
        let last = u32_at(vts, at + 20)?;
        if last < first {
            return err(format!("Zelle {c} ist leer"));
        }
        out.push((first, last));
    }
    if out.is_empty() {
        return err("Titel ohne Zellen");
    }
    Ok(out)
}

/// Byte offset of the PGC of `vts_ttn` and the program it starts at.
fn title_pgc(vts: &[u8], vts_ttn: u8) -> Result<(usize, u16), IfoError> {
    vobs_offset(vts)?;
    let ptt = u32_at(vts, 0xC8)? as usize * SECTOR;
    let titles = u16_at(vts, ptt)?;
    if vts_ttn == 0 || u16::from(vts_ttn) > titles {
        return err(format!("VTS-Titel {vts_ttn} fehlt"));
    }
    let entry = ptt + u32_at(vts, ptt + 8 + 4 * (vts_ttn as usize - 1))? as usize;
    let pgcn = u16_at(vts, entry)?;
    let pgn = u16_at(vts, entry + 2)?;
    let pgcit = u32_at(vts, 0xCC)? as usize * SECTOR;
    let pgcs = u16_at(vts, pgcit)?;
    if pgcn == 0 || pgcn > pgcs {
        return err(format!("PGC {pgcn} fehlt"));
    }
    Ok((
        pgcit + u32_at(vts, pgcit + 8 + 8 * (pgcn as usize - 1) + 4)? as usize,
        pgn,
    ))
}

/// Playback time `hh mm ss ff` (BCD; the top two bits of `ff` are the frame
/// rate: `01` = 25 fps, `11` = 30 fps) in milliseconds; `None` if not BCD.
pub fn playback_ms(t: [u8; 4]) -> Option<u64> {
    let bcd = |b: u8| -> Option<u64> {
        let (hi, lo) = (b >> 4, b & 0x0F);
        (hi < 10 && lo < 10).then(|| u64::from(hi * 10 + lo))
    };
    let fps = if t[3] >> 6 == 3 { 30 } else { 25 };
    let frames = bcd(t[3] & 0x3F)?;
    let secs = bcd(t[0])? * 3600 + bcd(t[1])? * 60 + bcd(t[2])?;
    Some(secs * 1000 + frames * 1000 / fps)
}

/// Playback time of the PGC that title `vts_ttn` plays (whole PGC).
pub fn pgc_playback_ms(vts: &[u8], vts_ttn: u8) -> Result<u64, IfoError> {
    let (pgc, _) = title_pgc(vts, vts_ttn)?;
    let t = vts
        .get(pgc + 4..pgc + 8)
        .ok_or_else(|| IfoError("zu kurz (Spielzeit)".into()))?;
    playback_ms([t[0], t[1], t[2], t[3]]).ok_or_else(|| IfoError("Spielzeit kein BCD".into()))
}

/// Chapters of title `vts_ttn` as `(start, end)` in milliseconds from the
/// title start, from its PTT entries (programs) and the cell playback times.
/// Chapters in another PGC than the first end the list.
pub fn title_chapters_ms(vts: &[u8], vts_ttn: u8) -> Result<Vec<(u64, u64)>, IfoError> {
    let ptt = u32_at(vts, 0xC8)? as usize * SECTOR;
    let titles = u16_at(vts, ptt)?;
    if vts_ttn == 0 || u16::from(vts_ttn) > titles {
        return err(format!("VTS-Titel {vts_ttn} fehlt"));
    }
    let start = u32_at(vts, ptt + 8 + 4 * (vts_ttn as usize - 1))? as usize;
    let end = if u16::from(vts_ttn) < titles {
        u32_at(vts, ptt + 8 + 4 * vts_ttn as usize)? as usize
    } else {
        u32_at(vts, ptt + 4)? as usize + 1
    };
    // A missing end offset: at least the first chapter.
    let end = end.max(start + 4);
    let (pgc, _) = title_pgc(vts, vts_ttn)?;
    let first_pgcn = u16_at(vts, ptt + start)?;
    let programs = u8_at(vts, pgc + 2)?;
    let cells = u8_at(vts, pgc + 3)?;
    let pmap = pgc + u16_at(vts, pgc + 0xE6)? as usize;
    let cpb = pgc + u16_at(vts, pgc + 0xE8)? as usize;
    let cell_ms = |c: u8| -> Result<u64, IfoError> {
        let at = cpb + 24 * (c as usize - 1) + 4;
        let t = vts
            .get(at..at + 4)
            .ok_or_else(|| IfoError("zu kurz (Zelle)".into()))?;
        Ok(playback_ms([t[0], t[1], t[2], t[3]]).unwrap_or(0))
    };
    let first_cell_of = |pgn: u16| -> Result<u8, IfoError> {
        if pgn == 0 || pgn > u16::from(programs) {
            return err(format!("Programm {pgn} fehlt"));
        }
        Ok(u8_at(vts, pmap + pgn as usize - 1)?.max(1))
    };
    let mut starts = Vec::new();
    let mut at = start;
    while at + 4 <= end {
        let (pgcn, pgn) = (u16_at(vts, ptt + at)?, u16_at(vts, ptt + at + 2)?);
        if pgcn != first_pgcn {
            break;
        }
        starts.push(first_cell_of(pgn)?);
        at += 4;
    }
    let Some(&first) = starts.first() else {
        return Ok(Vec::new());
    };
    // Time from the first chapter's cell to the start of cell `c`.
    let offset =
        |c: u8| -> Result<u64, IfoError> { (first..c).try_fold(0, |sum, k| Ok(sum + cell_ms(k)?)) };
    let total = offset(cells + 1)?;
    let mut out = Vec::new();
    for (i, &c) in starts.iter().enumerate() {
        let from = offset(c)?;
        let to = match starts.get(i + 1) {
            Some(&n) => offset(n)?,
            None => total,
        };
        out.push((from, to));
    }
    Ok(out)
}

/// Chapters of DVD title `title` from the IFO, for titles where ffprobe
/// reports none.
pub fn title_chapters(root: &Path, title: u32) -> Option<Vec<(u64, u64)>> {
    let dir = video_ts(root);
    let vmg = read_ifo(&dir, "VIDEO_TS").ok()?;
    let (vts, ttn, _) = title_location(&vmg, title).ok()?;
    let ifo = read_ifo(&dir, &format!("VTS_{vts:02}_0")).ok()?;
    title_chapters_ms(&ifo, ttn).ok().filter(|c| !c.is_empty())
}

/// Below this a title is filler, if it is also this small (2 MB). The same
/// second FFmpeg's `dvdvideo -trim` uses for "padding cells"; cells at the
/// start or end of a title that add less than this are filler, too
/// (`source::flags`).
pub(crate) const PADDING_MS: u64 = 1000;
const PADDING_SECTORS: u64 = 1024;

/// The title is a filler of the authoring (well under a second, a few
/// sectors), not damage: FFmpeg's `dvdvideo` reports it as "looks empty".
/// Both conditions must hold, so a wrong time alone never hides a title.
pub fn is_padding_title(root: &Path, title: u32) -> bool {
    let Ok(t) = title_sectors(root, title) else {
        return false;
    };
    if t.sector_count() >= PADDING_SECTORS {
        return false;
    }
    title_playback_ms(root, title).is_none_or(|ms| ms < PADDING_MS)
}

/// Playback time of title `title` from the IFO, `None` if unreadable.
pub fn title_playback_ms(root: &Path, title: u32) -> Option<u64> {
    let dir = video_ts(root);
    let vmg = read_ifo(&dir, "VIDEO_TS").ok()?;
    let (vts, ttn, _) = title_location(&vmg, title).ok()?;
    let ifo = read_ifo(&dir, &format!("VTS_{vts:02}_0")).ok()?;
    pgc_playback_ms(&ifo, ttn).ok()
}

/// Absolute sectors of a title on the disc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleSectors {
    pub vts: u8,
    /// Absolute sector of VTSTT_VOBS (title key lives there).
    pub vobs_start: u32,
    /// Absolute `(first, last)` sectors, inclusive, in play order.
    pub cells: Vec<(u32, u32)>,
}

impl TitleSectors {
    pub fn sector_count(&self) -> u64 {
        self.cells.iter().map(|(f, l)| u64::from(l - f) + 1).sum()
    }
}

/// `VIDEO_TS` below a disc root (or the folder itself).
fn video_ts(root: &Path) -> PathBuf {
    if root
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("VIDEO_TS"))
    {
        root.to_path_buf()
    } else {
        root.join("VIDEO_TS")
    }
}

/// IFO first, then its backup (scratched discs).
fn read_ifo(dir: &Path, stem: &str) -> Result<Vec<u8>, IfoError> {
    let mut last = String::new();
    for ext in ["IFO", "BUP"] {
        match std::fs::read(dir.join(format!("{stem}.{ext}"))) {
            Ok(b) => return Ok(b),
            Err(e) => last = format!("{stem}.{ext}: {e}"),
        }
    }
    err(last)
}

/// Absolute cells of DVD title `title` (1-based) of the disc at `root`.
/// Cell sectors of every readable title, for structural duplicate and
/// "play all" detection (`source::flag_titles_with_structure`). Titles whose
/// IFO cannot be read are left out and fall back to the length rules.
pub fn disc_structure(root: &Path, titles: &[u32]) -> crate::source::Structure {
    titles
        .iter()
        .filter_map(|&n| {
            let t = title_sectors(root, n).ok()?;
            let cells = t.cells.iter().map(|&(a, b)| (a as u64, b as u64)).collect();
            Some((n, cells))
        })
        .collect()
}

pub fn title_sectors(root: &Path, title: u32) -> Result<TitleSectors, IfoError> {
    let dir = video_ts(root);
    let vmg = read_ifo(&dir, "VIDEO_TS")?;
    let (vts, ttn, vts_start) = title_location(&vmg, title).or_else(|e| {
        // The backup may be intact where the IFO is not.
        std::fs::read(dir.join("VIDEO_TS.BUP"))
            .ok()
            .and_then(|b| title_location(&b, title).ok())
            .ok_or(e)
    })?;
    let ifo = read_ifo(&dir, &format!("VTS_{vts:02}_0"))?;
    let (offset, cells) = match vobs_offset(&ifo).and_then(|o| Ok((o, title_cells(&ifo, ttn)?))) {
        Ok(v) => v,
        Err(e) => {
            let bup =
                std::fs::read(dir.join(format!("VTS_{vts:02}_0.BUP"))).map_err(|_| e.clone())?;
            (vobs_offset(&bup)?, title_cells(&bup, ttn)?)
        }
    };
    let vobs_start = vts_start + offset;
    Ok(TitleSectors {
        vts,
        vobs_start,
        cells: cells
            .into_iter()
            .map(|(f, l)| (vobs_start + f, vobs_start + l))
            .collect(),
    })
}

/// Linear view of a title's cells: sector `n` of the rescued VOB → disc sector.
#[derive(Debug, Clone)]
pub struct CellMap {
    cells: Vec<(u32, u32)>,
    /// Linear start of every cell.
    starts: Vec<u64>,
    count: u64,
}

impl CellMap {
    pub fn new(cells: Vec<(u32, u32)>) -> Self {
        let mut starts = Vec::with_capacity(cells.len());
        let mut count = 0u64;
        for (f, l) in &cells {
            starts.push(count);
            count += u64::from(l - f) + 1;
        }
        Self {
            cells,
            starts,
            count,
        }
    }

    pub fn sector_count(&self) -> u64 {
        self.count
    }

    /// Disc runs `(sector, count)` covering linear `[lba, lba + n)`.
    pub fn physical_runs(&self, lba: u64, n: u64) -> Vec<(u32, u32)> {
        let end = (lba + n).min(self.count);
        let mut out = Vec::new();
        let mut at = lba;
        let mut i = self.starts.partition_point(|s| *s <= lba).saturating_sub(1);
        while at < end && i < self.cells.len() {
            let (first, last) = self.cells[i];
            let cell_end = self.starts[i] + u64::from(last - first) + 1;
            let take = end.min(cell_end) - at;
            let phys = first + (at - self.starts[i]) as u32;
            out.push((phys, take as u32));
            at += take;
            i += 1;
        }
        out
    }
}
