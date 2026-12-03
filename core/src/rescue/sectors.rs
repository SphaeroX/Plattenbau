//! Sector-exact rescue (Task_34, ddrescue-like): read a sector source into an
//! image file, losing only the sectors that stay unreadable.
//!
//! Passes:
//! 1. forward in blocks; after a failed block the following area is skipped
//!    (growing jump) so a scratch does not cost minutes per sector;
//! 2. the skipped areas backwards in blocks;
//! 3. trim every failed run with single reads from both ends;
//! 4. scrape the rest sector by sector with retries.
//!
//! What stays unreadable is filled by [`SectorSource::fill`] (zeros for DVD,
//! null packets for Blu-ray). A JSON mapfile beside the image records the state
//! of every sector, so a cancelled run continues where it stopped.

use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::process::CancelToken;

/// A readable medium addressed in fixed-size sectors.
pub trait SectorSource {
    fn sector_size(&self) -> usize;
    fn sector_count(&self) -> u64;
    /// Read `buf.len() / sector_size()` sectors starting at `lba`.
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), String>;
    /// Content written for unreadable sectors starting at `lba`.
    fn fill(&self, _lba: u64, buf: &mut [u8]) {
        buf.fill(0);
    }
}

#[derive(Debug, Clone)]
pub struct RescueOptions {
    /// Sectors per read in the block passes (DVD 32, Blu-ray 96 → here units).
    pub block: u64,
    /// Single reads per sector in the scraping pass.
    pub retries: u32,
    /// Stop reading after this long and fill the rest.
    pub time_limit: Option<Duration>,
}

impl Default for RescueOptions {
    fn default() -> Self {
        Self {
            block: 32,
            retries: 3,
            time_limit: Some(Duration::from_secs(30 * 60)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectorProgress {
    /// 1 = forward, 2 = backward, 3 = trimming, 4 = scraping.
    pub pass: u8,
    /// Sectors tried at least once.
    pub done: u64,
    pub total: u64,
    pub good: u64,
    pub bad: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectorReport {
    pub total: u64,
    pub good: u64,
    /// Unreadable runs `[start, end)`; filled in the image.
    pub bad: Vec<(u64, u64)>,
    pub timed_out: bool,
    pub sector_size: usize,
}

impl SectorReport {
    pub fn bad_sectors(&self) -> u64 {
        self.bad.iter().map(|(s, e)| e - s).sum()
    }

    /// „10 von 1000 Sektoren unlesbar (20 KiB, 1,0 %), mit Füllwerten ersetzt.“
    pub fn summary(&self) -> String {
        let bad = self.bad_sectors();
        if bad == 0 {
            return format!("Alle {} Sektoren gelesen.", self.total);
        }
        let percent = if self.total > 0 {
            bad as f64 / self.total as f64 * 100.0
        } else {
            0.0
        };
        let mut text = format!(
            "{bad} von {} Sektoren unlesbar ({}, {} %), mit Füllwerten ersetzt.",
            self.total,
            size_text(bad * self.sector_size as u64),
            format!("{percent:.1}").replace('.', ",")
        );
        if self.timed_out {
            text.push_str(" Zeitlimit erreicht.");
        }
        text
    }
}

fn size_text(bytes: u64) -> String {
    let kib = bytes as f64 / 1024.0;
    if kib < 10.0 * 1024.0 {
        format!("{} KiB", kib.round())
    } else {
        format!("{} MiB", (kib / 1024.0).round())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SectorError {
    #[error("Abgebrochen")]
    Cancelled,
    #[error("Rettungsabbild: {0}")]
    Io(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Untried,
    Good,
    /// Part of a failed block read; trimmed and scraped later.
    Failed,
    /// Single reads failed as well.
    Bad,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MapFile {
    sector_size: usize,
    count: u64,
    ranges: Vec<(u64, u64, State)>,
}

/// Save the map this often while reading (and at the end of every pass).
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

struct Run<'a> {
    src: &'a mut dyn SectorSource,
    image: File,
    map_path: &'a Path,
    states: Vec<State>,
    size: usize,
    opts: &'a RescueOptions,
    now: &'a dyn Fn() -> Duration,
    start: Duration,
    cancel: &'a CancelToken,
    progress: &'a mut dyn FnMut(SectorProgress),
    pass: u8,
    last_save: std::time::Instant,
    timed_out: bool,
    good: u64,
    tried_bad: u64,
}

/// Stop reason inside the passes.
enum Stop {
    Time,
    Cancel,
    Io(String),
}

impl Run<'_> {
    fn count(&self) -> u64 {
        self.states.len() as u64
    }

    fn check(&mut self) -> Result<(), Stop> {
        if self.cancel.is_cancelled() {
            return Err(Stop::Cancel);
        }
        if let Some(limit) = self.opts.time_limit
            && (self.now)().saturating_sub(self.start) >= limit
        {
            self.timed_out = true;
            return Err(Stop::Time);
        }
        Ok(())
    }

    /// Read `[lba, lba + n)`; on success the data lands in the image.
    fn read(&mut self, lba: u64, n: u64) -> Result<bool, Stop> {
        self.check()?;
        let mut buf = vec![0u8; n as usize * self.size];
        let ok = self.src.read(lba, &mut buf).is_ok();
        if ok && let Err(e) = self.write_at(lba, &buf) {
            return Err(Stop::Io(e.to_string()));
        }
        for i in lba..lba + n {
            let new = if ok {
                State::Good
            } else if self.states[i as usize] == State::Bad {
                State::Bad
            } else {
                State::Failed
            };
            self.set(i, new);
        }
        if self.last_save.elapsed() >= SAVE_EVERY {
            self.save();
        }
        self.report();
        Ok(ok)
    }

    /// Change one sector's state and keep the counters right.
    fn set(&mut self, lba: u64, new: State) {
        let old = std::mem::replace(&mut self.states[lba as usize], new);
        let delta = |s: State| match s {
            State::Untried => (0, 0),
            State::Good => (1, 0),
            State::Failed | State::Bad => (0, 1),
        };
        let (og, ob) = delta(old);
        let (ng, nb) = delta(new);
        self.good = self.good + ng - og;
        self.tried_bad = self.tried_bad + nb - ob;
    }

    fn write_at(&mut self, lba: u64, buf: &[u8]) -> std::io::Result<()> {
        self.image.seek(SeekFrom::Start(lba * self.size as u64))?;
        self.image.write_all(buf)
    }

    fn report(&mut self) {
        let p = SectorProgress {
            pass: self.pass,
            done: self.good + self.tried_bad,
            total: self.count(),
            good: self.good,
            bad: self.tried_bad,
        };
        (self.progress)(p);
    }

    fn save(&mut self) {
        self.last_save = std::time::Instant::now();
        let map = MapFile {
            sector_size: self.size,
            count: self.count(),
            ranges: runs(&self.states),
        };
        if let Ok(text) = serde_json::to_string(&map) {
            let tmp = self.map_path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, self.map_path);
            }
        }
    }

    /// Next run of sectors in `state` at or after `from`.
    fn next_run(&self, from: u64, state: State) -> Option<(u64, u64)> {
        self.next_run_capped(from, state, u64::MAX)
    }

    /// Like [`Self::next_run`], but the run ends after at most `cap` sectors
    /// (keeps the block pass linear on large discs).
    fn next_run_capped(&self, from: u64, state: State, cap: u64) -> Option<(u64, u64)> {
        let start = (from..self.count()).find(|l| self.states[*l as usize] == state)?;
        let limit = start.saturating_add(cap).min(self.count());
        let end = (start..limit)
            .find(|l| self.states[*l as usize] != state)
            .unwrap_or(limit);
        Some((start, end))
    }

    fn forward(&mut self) -> Result<(), Stop> {
        self.pass = 1;
        let block = self.opts.block.max(1);
        let max_skip = block.max(self.count() / 64);
        let mut skip = block;
        let mut lba = 0;
        while let Some((start, end)) = self.next_run_capped(lba, State::Untried, block) {
            let n = end - start;
            if self.read(start, n)? {
                skip = block;
                lba = start + n;
            } else {
                lba = start + n + skip;
                skip = (skip * 2).min(max_skip);
            }
        }
        self.save();
        Ok(())
    }

    fn backward(&mut self) -> Result<(), Stop> {
        self.pass = 2;
        let block = self.opts.block.max(1);
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let mut lba = 0;
        while let Some(r) = self.next_run(lba, State::Untried) {
            runs.push(r);
            lba = r.1;
        }
        for (start, end) in runs.into_iter().rev() {
            let mut hi = end;
            while hi > start {
                let lo = hi.saturating_sub(block).max(start);
                self.read(lo, hi - lo)?;
                hi = lo;
            }
        }
        self.save();
        Ok(())
    }

    fn trim(&mut self) -> Result<(), Stop> {
        self.pass = 3;
        let mut lba = 0;
        while let Some((start, end)) = self.next_run(lba, State::Failed) {
            let mut lo = start;
            while lo < end && self.read(lo, 1)? {
                lo += 1;
            }
            let mut hi = end;
            while hi > lo + 1 && self.read(hi - 1, 1)? {
                hi -= 1;
            }
            lba = end;
        }
        self.save();
        Ok(())
    }

    fn scrape(&mut self) -> Result<(), Stop> {
        self.pass = 4;
        let mut lba = 0;
        while let Some((start, end)) = self.next_run(lba, State::Failed) {
            for s in start..end {
                let mut ok = false;
                for _ in 0..self.opts.retries.max(1) {
                    if self.read(s, 1)? {
                        ok = true;
                        break;
                    }
                }
                if !ok {
                    self.set(s, State::Bad);
                }
            }
            lba = end;
        }
        self.save();
        Ok(())
    }

    /// Fill every sector that is not good; returns the unreadable runs.
    fn fill_rest(&mut self) -> std::io::Result<Vec<(u64, u64)>> {
        let mut bad = Vec::new();
        let mut lba = 0;
        while let Some((start, end)) = (lba..self.count())
            .find(|l| self.states[*l as usize] != State::Good)
            .map(|s| {
                let e = (s..self.count())
                    .find(|l| self.states[*l as usize] == State::Good)
                    .unwrap_or(self.count());
                (s, e)
            })
        {
            let chunk = 1024u64;
            let mut at = start;
            while at < end {
                let n = chunk.min(end - at);
                let mut buf = vec![0u8; n as usize * self.size];
                self.src.fill(at, &mut buf);
                self.write_at(at, &buf)?;
                at += n;
            }
            for s in start..end {
                self.set(s, State::Bad);
            }
            bad.push((start, end));
            lba = end;
        }
        Ok(bad)
    }
}

/// Run-length encoding of the sector states.
fn runs(states: &[State]) -> Vec<(u64, u64, State)> {
    let mut out: Vec<(u64, u64, State)> = Vec::new();
    for (i, s) in states.iter().enumerate() {
        match out.last_mut() {
            Some(last) if last.2 == *s => last.1 = i as u64 + 1,
            _ => out.push((i as u64, i as u64 + 1, *s)),
        }
    }
    out
}

/// States from an earlier run, if the mapfile belongs to this source.
fn load_map(path: &Path, size: usize, count: u64) -> Option<Vec<State>> {
    let text = std::fs::read_to_string(path).ok()?;
    let map: MapFile = serde_json::from_str(&text).ok()?;
    if map.sector_size != size || map.count != count {
        return None;
    }
    let mut states = vec![State::Untried; count as usize];
    for (s, e, st) in map.ranges {
        if s > e || e > count {
            return None;
        }
        // Failed and bad sectors get a fresh chance on a new run.
        let st = if st == State::Good {
            State::Good
        } else {
            State::Untried
        };
        states[s as usize..e as usize].fill(st);
    }
    Some(states)
}

/// Read `src` into `image`, using and updating the mapfile `map_path`.
/// Cancel keeps image and mapfile for a later run; a time-out fills the rest.
pub fn rescue_sectors(
    src: &mut dyn SectorSource,
    image: &Path,
    map_path: &Path,
    opts: &RescueOptions,
    now: &dyn Fn() -> Duration,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(SectorProgress),
) -> Result<SectorReport, SectorError> {
    let size = src.sector_size();
    let count = src.sector_count();
    let io = |e: std::io::Error| SectorError::Io(format!("{}: {e}", image.display()));
    let states = if image.is_file() {
        load_map(map_path, size, count)
    } else {
        None
    }
    .unwrap_or_else(|| vec![State::Untried; count as usize]);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(image)
        .map_err(io)?;
    file.set_len(count * size as u64).map_err(io)?;
    let start = now();
    let mut run = Run {
        src,
        image: file,
        map_path,
        states,
        size,
        opts,
        now,
        start,
        cancel,
        progress,
        pass: 1,
        last_save: std::time::Instant::now(),
        timed_out: false,
        good: 0,
        tried_bad: 0,
    };
    run.good = run.states.iter().filter(|s| **s == State::Good).count() as u64;
    let result = run
        .forward()
        .and_then(|()| run.backward())
        .and_then(|()| run.trim())
        .and_then(|()| run.scrape());
    match result {
        Err(Stop::Cancel) => {
            run.save();
            return Err(SectorError::Cancelled);
        }
        Err(Stop::Io(e)) => {
            run.save();
            return Err(SectorError::Io(format!("{}: {e}", image.display())));
        }
        Ok(()) | Err(Stop::Time) => {}
    }
    let bad = run.fill_rest().map_err(io)?;
    run.save();
    run.image.flush().map_err(io)?;
    let good = run.good;
    run.report();
    Ok(SectorReport {
        total: count,
        good,
        bad,
        timed_out: run.timed_out,
        sector_size: size,
    })
}
