//! Task_41: empty filler titles ("looks empty (may consist of padding cells)")
//! are not damage. They are listed apart, take no episode slot and never stop
//! the enumeration of an ISO. Titles that cannot be decrypted or read but
//! whose IFO is intact are kept as titles to rescue sector by sector.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::analyze_source;

const DVD_JSON: &str = include_str!("fixtures/ffprobe/dvd_title.json");
const S: usize = 2048;

/// Real stderr of ffprobe for title 9 of the sitcom disc (`-v error`).
const LOOKS_EMPTY: &str = "[dvdvideo @ 1] libdvdnav: Unable to open device file D:.\n\
[dvdvideo @ 1] Title 9, PGC 9 looks empty (may consist of padding cells), if you want to try anyway, disable the -trim option\n\
D:: Invalid data found when processing input\n";
const INVALID: &str = "D:: Invalid data found when processing input\n";
const NOT_FOUND: &str = "[dvdvideo @ 1] Title 5 not found\nD:: Stream not found\n";

/// Fake ffprobe: title number → stderr of a failure; others succeed.
struct Probe(Vec<(u32, &'static str)>);

impl ProcessRunner for Probe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let title: u32 = args
            .windows(2)
            .find(|w| w[0] == "-title")
            .and_then(|w| w[1].parse().ok())
            .unwrap();
        if let Some((_, err)) = self.0.iter().find(|(n, _)| *n == title) {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: (*err).into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: DVD_JSON.into(),
            ..Default::default()
        })
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        _: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}
fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

/// DVD folder with one VTS: every title is one PGC with one cell
/// `(first, last, BCD playback time)`.
fn dvd(name: &str, titles: &[(u32, u32, [u8; 4])]) -> PathBuf {
    let n = titles.len();
    let mut vmg = vec![0u8; 2 * S];
    vmg[..12].copy_from_slice(b"DVDVIDEO-VMG");
    put32(&mut vmg, 0xC4, 1);
    put16(&mut vmg, S, n as u16);
    put32(&mut vmg, S + 4, (8 + 12 * n - 1) as u32);
    for i in 0..n {
        let e = S + 8 + 12 * i;
        vmg[e] = 0x3C;
        vmg[e + 1] = 1;
        put16(&mut vmg, e + 2, 1);
        vmg[e + 6] = 1;
        vmg[e + 7] = i as u8 + 1;
        put32(&mut vmg, e + 8, 300);
    }
    let mut vts = vec![0u8; 3 * S + 0x120 * n];
    vts[..12].copy_from_slice(b"DVDVIDEO-VTS");
    put32(&mut vts, 0xC4, 20);
    put32(&mut vts, 0xC8, 1);
    put32(&mut vts, 0xCC, 2);
    put16(&mut vts, S, n as u16);
    for i in 0..n {
        let at = 8 + 4 * n + 4 * i;
        put32(&mut vts, S + 8 + 4 * i, at as u32);
        put16(&mut vts, S + at, i as u16 + 1);
        put16(&mut vts, S + at + 2, 1);
    }
    let g = 2 * S;
    put16(&mut vts, g, n as u16);
    for (i, (first, last, time)) in titles.iter().enumerate() {
        let off = 8 + 8 * n + 0x110 * i;
        put32(&mut vts, g + 8 + 8 * i + 4, off as u32);
        let pgc = g + off;
        vts[pgc + 2] = 1;
        vts[pgc + 3] = 1;
        vts[pgc + 4..pgc + 8].copy_from_slice(time);
        put16(&mut vts, pgc + 0xE6, 0xEC);
        vts[pgc + 0xEC] = 1;
        put16(&mut vts, pgc + 0xE8, 0xEE);
        put32(&mut vts, pgc + 0xEE + 8, *first);
        put32(&mut vts, pgc + 0xEE + 20, *last);
        // The single cell lasts as long as the PGC.
        vts[pgc + 0xEE + 4..pgc + 0xEE + 8].copy_from_slice(time);
    }
    let d = common::scratch_dir(name);
    let _ = std::fs::remove_dir_all(&d);
    let vt = d.join("VIDEO_TS");
    std::fs::create_dir_all(&vt).unwrap();
    std::fs::write(vt.join("VIDEO_TS.IFO"), vmg).unwrap();
    std::fs::write(vt.join("VTS_01_0.IFO"), vts).unwrap();
    d
}

const EPISODE: [u8; 4] = [0x00, 0x22, 0x00, 0x40];
const FILLER: [u8; 4] = [0x00, 0x00, 0x00, 0x52];

fn analyze(runner: &Probe, path: &Path) -> plattenbau_core::source::SourceAnalysis {
    analyze_source(
        runner,
        Path::new("ffprobe"),
        path,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
}

#[test]
fn leerer_titel_laut_ffprobe_ist_kein_unlesbarer_titel() {
    let d = dvd(
        "empty_title_stderr",
        &[
            (0, 400_000, EPISODE),
            (400_001, 400_058, FILLER),
            (500_000, 900_000, EPISODE),
        ],
    );
    let a = analyze(&Probe(vec![(2, LOOKS_EMPTY)]), &d);
    let numbers: Vec<u32> = a.titles.iter().map(|t| t.number).collect();
    assert_eq!(numbers, vec![1, 3]);
    assert!(a.unreadable.is_empty(), "{:?}", a.unreadable);
    assert_eq!(a.empty.len(), 1);
    assert_eq!(a.empty[0].number, 2);
    assert!(
        a.empty[0].reason.contains("Leerer Titel"),
        "{}",
        a.empty[0].reason
    );
    assert!(!a.empty[0].reason.contains("beschädigt"));
    assert!(
        a.warnings.is_empty(),
        "keine Warnung für Fülldaten: {:?}",
        a.warnings
    );
}

#[test]
fn leerer_titel_laut_ifo_auch_ohne_eindeutige_meldung() {
    // Older FFmpeg builds only print the last line.
    let d = dvd(
        "empty_title_ifo",
        &[(0, 400_000, EPISODE), (400_001, 400_058, FILLER)],
    );
    let a = analyze(&Probe(vec![(2, INVALID)]), &d);
    assert!(a.unreadable.is_empty());
    assert_eq!(
        a.empty.iter().map(|u| u.number).collect::<Vec<_>>(),
        vec![2]
    );
    assert!(a.empty[0].reason.contains("0,5 s"), "{}", a.empty[0].reason);
}

#[test]
fn ein_grosser_titel_mit_ungueltigen_daten_bleibt_unlesbar() {
    let d = dvd(
        "empty_title_damaged",
        &[(0, 400_000, EPISODE), (400_001, 800_000, EPISODE)],
    );
    let a = analyze(&Probe(vec![(2, INVALID)]), &d);
    assert!(a.empty.is_empty());
    assert_eq!(
        a.unreadable.iter().map(|u| u.number).collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn iso_aufzaehlung_endet_nicht_am_leeren_titel() {
    let d = common::scratch_dir("empty_title_iso");
    let iso = d.join("SHOW_S1_D1.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[100..108].copy_from_slice(b"VIDEO_TS");
    std::fs::write(&iso, bytes).unwrap();
    let mut fails = vec![(2, LOOKS_EMPTY)];
    fails.extend((5..=99).map(|n| (n, NOT_FOUND)));
    let a = analyze(&Probe(fails), &iso);
    let numbers: Vec<u32> = a.titles.iter().map(|t| t.number).collect();
    assert_eq!(
        numbers,
        vec![1, 3, 4],
        "Titel nach dem leeren werden gelesen"
    );
    assert_eq!(
        a.empty.iter().map(|u| u.number).collect::<Vec<_>>(),
        vec![2]
    );
    assert!(a.unreadable.is_empty());
}

const CSS_FAIL: &str = "libdvdcss error: failed to read disc key
";
const IO_FAIL: &str = "[dvdvideo @ 1] libdvdread: read error
D:: Input/output error
";

#[test]
fn nicht_entschluesselbarer_titel_mit_lesbarer_ifo_wird_gerettet() {
    let d = dvd(
        "rescue_pending_css",
        &[(0, 400_000, EPISODE), (400_001, 800_000, EPISODE)],
    );
    let a = analyze(&Probe(vec![(2, CSS_FAIL)]), &d);
    assert!(a.unreadable.is_empty(), "{:?}", a.unreadable);
    let t = a
        .titles
        .iter()
        .find(|t| t.number == 2)
        .expect("Titel 2 bleibt wählbar");
    assert!(t.selected);
    assert_eq!(t.duration_secs, 1320.0, "Dauer aus der IFO");
    let reason = t.rescue.as_deref().expect("zur Rettung markiert");
    assert!(reason.contains("Sektor für Sektor"), "{reason}");
    assert!(
        a.warnings
            .iter()
            .any(|w| w.contains("Titel 2") && w.contains("Sektor für Sektor"))
    );
    assert!(
        a.titles
            .iter()
            .find(|t| t.number == 1)
            .unwrap()
            .rescue
            .is_none()
    );
}

#[test]
fn lesefehler_titel_wird_gerettet() {
    let d = dvd(
        "rescue_pending_io",
        &[(0, 400_000, EPISODE), (400_001, 800_000, EPISODE)],
    );
    let a = analyze(&Probe(vec![(2, IO_FAIL)]), &d);
    assert!(a.unreadable.is_empty());
    let t = a.titles.iter().find(|t| t.number == 2).unwrap();
    assert!(t.rescue.as_deref().unwrap().contains("Lesefehler"));
}

#[test]
fn ganz_geschuetzte_disc_mit_lesbarer_ifo_bricht_nicht_ab() {
    let d = dvd(
        "rescue_pending_all",
        &[(0, 400_000, EPISODE), (400_001, 800_000, EPISODE)],
    );
    let a = analyze(&Probe(vec![(1, CSS_FAIL), (2, CSS_FAIL)]), &d);
    assert_eq!(a.titles.len(), 2);
    assert!(a.titles.iter().all(|t| t.rescue.is_some()));
}

fn dvd_iso(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    let iso = d.join("SHOW_S1_D1.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[100..108].copy_from_slice(b"VIDEO_TS");
    std::fs::write(&iso, bytes).unwrap();
    iso
}

#[test]
fn iso_aufzaehlung_endet_erst_bei_fehlendem_titel() {
    let iso = dvd_iso("iso_not_found_ends");
    let mut fails = vec![(2, INVALID)];
    fails.extend((5..=99).map(|n| (n, NOT_FOUND)));
    let a = analyze(&Probe(fails), &iso);
    let numbers: Vec<u32> = a.titles.iter().map(|t| t.number).collect();
    assert_eq!(
        numbers,
        vec![1, 3, 4],
        "ein kaputter Titel beendet die Liste nicht"
    );
    assert_eq!(
        a.unreadable.iter().map(|u| u.number).collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn iso_ohne_klare_endemeldung_stoppt_nach_zwei_fehlern_in_folge() {
    let iso = dvd_iso("iso_two_failures_end");
    let fails: Vec<(u32, &str)> = (3..=99).map(|n| (n, INVALID)).collect();
    let a = analyze(&Probe(fails), &iso);
    assert_eq!(
        a.titles.iter().map(|t| t.number).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(
        a.unreadable.is_empty(),
        "Fehler am Ende gelten als Listenende: {:?}",
        a.unreadable
    );
}

/// Fake ffprobe without chapters (DVDs often report none).
struct NoChapters;

impl ProcessRunner for NoChapters {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let mut v: serde_json::Value = serde_json::from_str(DVD_JSON).unwrap();
        v["chapters"] = serde_json::json!([]);
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: v.to_string(),
            ..Default::default()
        })
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        _: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

#[test]
fn kapitel_aus_der_ifo_wenn_ffprobe_keine_meldet() {
    let d = dvd("chapters_from_ifo", &[(0, 400_000, EPISODE)]);
    let a = analyze_source(
        &NoChapters,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let ch = &a.titles[0].chapters;
    assert_eq!(ch.len(), 1);
    assert_eq!(ch[0].start_secs, 0.0);
    assert_eq!(ch[0].end_secs, 1320.0);
}
