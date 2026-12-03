//! Task_34: sector-exact rescue (ddrescue-like) against a simulated disc.

mod common;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use plattenbau_core::process::CancelToken;
use plattenbau_core::rescue::sectors::{
    RescueOptions, SectorError, SectorProgress, SectorSource, rescue_sectors,
};

const SIZE: usize = 16;

/// Simulated disc: sector `n` holds the byte `n % 251 + 1` repeated.
/// `bad` maps a sector to the number of reads that still fail
/// (`u32::MAX` = never readable).
struct FakeSource {
    count: u64,
    bad: HashMap<u64, u32>,
    reads: Rc<Cell<u64>>,
    /// Seconds a read costs on the fake clock.
    clock: Rc<Cell<u64>>,
    cancel_after: Option<(u64, CancelToken)>,
}

impl FakeSource {
    fn new(count: u64, bad: &[(u64, u32)]) -> Self {
        Self {
            count,
            bad: bad.iter().copied().collect(),
            reads: Rc::new(Cell::new(0)),
            clock: Rc::new(Cell::new(0)),
            cancel_after: None,
        }
    }
}

fn byte(lba: u64) -> u8 {
    (lba % 251 + 1) as u8
}

impl SectorSource for FakeSource {
    fn sector_size(&self) -> usize {
        SIZE
    }
    fn sector_count(&self) -> u64 {
        self.count
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), String> {
        self.reads.set(self.reads.get() + 1);
        self.clock.set(self.clock.get() + 1);
        if let Some((n, c)) = &self.cancel_after
            && self.reads.get() >= *n
        {
            c.cancel();
        }
        let n = (buf.len() / SIZE) as u64;
        let mut failed = false;
        for s in lba..lba + n {
            if let Some(left) = self.bad.get_mut(&s)
                && *left > 0
            {
                if *left != u32::MAX {
                    *left -= 1;
                }
                failed = true;
            }
        }
        if failed {
            return Err("Lesefehler".into());
        }
        for (i, chunk) in buf.chunks_mut(SIZE).enumerate() {
            chunk.fill(byte(lba + i as u64));
        }
        Ok(())
    }
}

fn paths(name: &str) -> (PathBuf, PathBuf) {
    let dir = common::scratch_dir(&format!("rescue_sectors_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    (dir.join("title.vob"), dir.join("title.vob.map.json"))
}

fn opts() -> RescueOptions {
    RescueOptions {
        block: 8,
        retries: 3,
        time_limit: None,
    }
}

fn run(
    src: &mut FakeSource,
    name: &str,
    opts: &RescueOptions,
) -> (
    Result<plattenbau_core::rescue::sectors::SectorReport, SectorError>,
    PathBuf,
    PathBuf,
) {
    let (image, map) = paths(name);
    let clock = src.clock.clone();
    let cancel = src
        .cancel_after
        .as_ref()
        .map(|(_, c)| c.clone())
        .unwrap_or_default();
    let now = move || Duration::from_secs(clock.get());
    let r = rescue_sectors(src, &image, &map, opts, &now, &cancel, &mut |_| {});
    (r, image, map)
}

fn image_sector(image: &PathBuf, lba: u64) -> Vec<u8> {
    let data = std::fs::read(image).unwrap();
    data[lba as usize * SIZE..(lba as usize + 1) * SIZE].to_vec()
}

fn assert_good(image: &PathBuf, lba: u64) {
    assert_eq!(
        image_sector(image, lba),
        vec![byte(lba); SIZE],
        "Sektor {lba}"
    );
}

fn assert_zero(image: &PathBuf, lba: u64) {
    assert_eq!(image_sector(image, lba), vec![0; SIZE], "Sektor {lba}");
}

#[test]
fn fehlerfreie_disc_wird_vollstaendig_und_in_bloecken_gelesen() {
    let mut src = FakeSource::new(100, &[]);
    let (r, image, map) = run(&mut src, "fehlerfrei", &opts());
    let r = r.unwrap();
    assert_eq!(r.total, 100);
    assert_eq!(r.good, 100);
    assert!(r.bad.is_empty());
    assert!(!r.timed_out);
    assert_eq!(std::fs::metadata(&image).unwrap().len(), 100 * SIZE as u64);
    for lba in 0..100 {
        assert_good(&image, lba);
    }
    // 100 sectors in blocks of 8 → 13 reads.
    assert_eq!(src.reads.get(), 13);
    assert!(map.is_file(), "Mapfile bleibt neben dem Abbild");
}

#[test]
fn einzelner_defekter_sektor_kostet_nur_diesen_sektor() {
    let mut src = FakeSource::new(64, &[(20, u32::MAX)]);
    let (r, image, _) = run(&mut src, "einzel", &opts());
    let r = r.unwrap();
    assert_eq!(r.bad, vec![(20, 21)]);
    assert_eq!(r.good, 63);
    assert_zero(&image, 20);
    for lba in (0..64).filter(|l| *l != 20) {
        assert_good(&image, lba);
    }
}

#[test]
fn grosser_defekter_block_wird_eingegrenzt_ohne_jeden_sektor_oft_zu_lesen() {
    let bad: Vec<(u64, u32)> = (300..340).map(|l| (l, u32::MAX)).collect();
    let mut src = FakeSource::new(1000, &bad);
    let (r, image, _) = run(&mut src, "block", &opts());
    let r = r.unwrap();
    assert_eq!(r.bad, vec![(300, 340)]);
    assert_eq!(r.good, 960);
    assert_good(&image, 299);
    assert_zero(&image, 300);
    assert_zero(&image, 339);
    assert_good(&image, 340);
    // Every bad sector is tried at most `retries` times as a single read, plus
    // the block reads – far below a sector-by-sector read of the disc.
    assert!(src.reads.get() < 400, "{} Lesezugriffe", src.reads.get());
}

#[test]
fn flackernder_sektor_wird_beim_wiederholen_gelesen() {
    // Fails twice, the third read works (retries = 3).
    let mut src = FakeSource::new(32, &[(9, 2)]);
    let (r, image, _) = run(&mut src, "flackern", &opts());
    let r = r.unwrap();
    assert!(r.bad.is_empty(), "{:?}", r.bad);
    assert_eq!(r.good, 32);
    assert_good(&image, 9);
}

#[test]
fn erster_und_letzter_sektor_defekt() {
    let mut src = FakeSource::new(50, &[(0, u32::MAX), (49, u32::MAX)]);
    let (r, image, _) = run(&mut src, "raender", &opts());
    let r = r.unwrap();
    assert_eq!(r.bad, vec![(0, 1), (49, 50)]);
    assert_eq!(r.good, 48);
    assert_zero(&image, 0);
    assert_zero(&image, 49);
    assert_good(&image, 1);
    assert_good(&image, 48);
    assert_eq!(std::fs::metadata(&image).unwrap().len(), 50 * SIZE as u64);
}

#[test]
fn abbruch_behaelt_abbild_und_mapfile_und_fortsetzen_liest_nur_den_rest() {
    let token = CancelToken::new();
    let mut src = FakeSource::new(200, &[]);
    src.cancel_after = Some((5, token.clone()));
    let (r, image, map) = run(&mut src, "fortsetzen", &opts());
    assert!(matches!(r, Err(SectorError::Cancelled)), "{r:?}");
    assert!(image.is_file() && map.is_file());

    // Second run with the same files: only the rest is read.
    let mut src2 = FakeSource::new(200, &[]);
    let clock = src2.clock.clone();
    let now = move || Duration::from_secs(clock.get());
    let r = rescue_sectors(
        &mut src2,
        &image,
        &map,
        &opts(),
        &now,
        &CancelToken::new(),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.good, 200);
    // 5 blocks of 8 were read before the cancel: 200/8 - 5 = 20 reads remain.
    assert_eq!(src2.reads.get(), 20);
    for lba in 0..200 {
        assert_good(&image, lba);
    }
}

#[test]
fn mapfile_ohne_abbild_wird_verworfen() {
    let (image, map) = paths("ohne_abbild");
    std::fs::write(
        &map,
        r#"{"sectorSize":16,"count":10,"ranges":[[0,10,"good"]]}"#,
    )
    .unwrap();
    let mut src = FakeSource::new(10, &[]);
    let now = || Duration::ZERO;
    let r = rescue_sectors(
        &mut src,
        &image,
        &map,
        &opts(),
        &now,
        &CancelToken::new(),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.good, 10);
    assert_eq!(src.reads.get(), 2);
    assert_good(&image, 3);
}

#[test]
fn zeitlimit_fuellt_den_rest_und_meldet_es() {
    let bad: Vec<(u64, u32)> = (10..60).map(|l| (l, u32::MAX)).collect();
    let mut src = FakeSource::new(100, &bad);
    let o = RescueOptions {
        time_limit: Some(Duration::from_secs(30)),
        ..opts()
    };
    let (r, image, _) = run(&mut src, "zeitlimit", &o);
    let r = r.unwrap();
    assert!(r.timed_out);
    assert!(src.clock.get() <= 31, "{} s", src.clock.get());
    assert!(r.good >= 50, "gute Bereiche zuerst: {}", r.good);
    assert_eq!(r.good + r.bad.iter().map(|(s, e)| e - s).sum::<u64>(), 100);
    assert_eq!(std::fs::metadata(&image).unwrap().len(), 100 * SIZE as u64);
    assert_good(&image, 99);
}

#[test]
fn fortschritt_wird_gemeldet() {
    let (image, map) = paths("fortschritt");
    let mut src = FakeSource::new(40, &[(5, u32::MAX)]);
    let now = || Duration::ZERO;
    let mut seen: Vec<SectorProgress> = Vec::new();
    rescue_sectors(
        &mut src,
        &image,
        &map,
        &opts(),
        &now,
        &CancelToken::new(),
        &mut |p| seen.push(p),
    )
    .unwrap();
    let last = seen.last().unwrap();
    assert_eq!(last.total, 40);
    assert_eq!(last.good, 39);
    assert!(seen.iter().all(|p| p.done <= p.total));
}

#[test]
fn leere_quelle_ist_sofort_fertig() {
    let mut src = FakeSource::new(0, &[]);
    let (r, image, _) = run(&mut src, "leer", &opts());
    let r = r.unwrap();
    assert_eq!(r.total, 0);
    assert!(image.is_file());
}

#[test]
fn bericht_als_text() {
    use plattenbau_core::rescue::sectors::SectorReport;
    let r = SectorReport {
        total: 1000,
        good: 990,
        bad: vec![(10, 14), (500, 506)],
        timed_out: false,
        sector_size: 2048,
    };
    assert_eq!(
        r.summary(),
        "10 von 1000 Sektoren unlesbar (20 KiB, 1,0 %), mit Füllwerten ersetzt."
    );
    let ok = SectorReport {
        total: 5,
        good: 5,
        bad: vec![],
        timed_out: false,
        sector_size: 2048,
    };
    assert_eq!(ok.summary(), "Alle 5 Sektoren gelesen.");
    let late = SectorReport {
        timed_out: true,
        ..r
    };
    assert!(late.summary().ends_with("Zeitlimit erreicht."));
}

/// One byte per sector, nothing broken: checks that the passes stay linear.
struct BigSource(u64);

impl SectorSource for BigSource {
    fn sector_size(&self) -> usize {
        1
    }
    fn sector_count(&self) -> u64 {
        self.0
    }
    fn read(&mut self, _lba: u64, buf: &mut [u8]) -> Result<(), String> {
        buf.fill(7);
        Ok(())
    }
}

#[test]
fn grosse_quelle_bleibt_schnell() {
    let (image, map) = paths("gross");
    let started = std::time::Instant::now();
    let r = rescue_sectors(
        &mut BigSource(3_000_000),
        &image,
        &map,
        &RescueOptions {
            block: 32,
            retries: 3,
            time_limit: None,
        },
        &|| Duration::ZERO,
        &CancelToken::new(),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.good, 3_000_000);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}
