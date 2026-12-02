//! Task_33: rescue export with segment restarts. A fake FFmpeg simulates a
//! scratched disc: it reads from `-ss` until the next damaged interval, then
//! ends like the real one (exit 0 + "Error during demuxing").

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::export::{ExportError, ExportJob, remux_command, stage_command};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::rescue::run_rescue;
use plattenbau_core::source::{Chapter, Title, TitleInput};

struct Disc {
    /// Unreadable (start, end) seconds.
    bad: Vec<(f64, f64)>,
    /// stderr for a failing concat (to test error propagation).
    fail_concat: bool,
    /// Plain FFmpeg error on the first read (not a read error).
    other_error: bool,
    cancel_at_call: Option<usize>,
    calls: Mutex<Vec<Vec<String>>>,
    lists: Mutex<Vec<String>>,
}

impl Disc {
    fn new(bad: Vec<(f64, f64)>) -> Self {
        Self {
            bad,
            fail_concat: false,
            other_error: false,
            cancel_at_call: None,
            calls: Mutex::new(Vec::new()),
            lists: Mutex::new(Vec::new()),
        }
    }
    fn reads(&self) -> Vec<Vec<String>> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|a| !a.iter().any(|x| x == "concat"))
            .cloned()
            .collect()
    }
}

fn value_after(a: &[String], key: &str) -> Option<f64> {
    let i = a.iter().position(|x| x == key)?;
    a.get(i + 1)?.parse().ok()
}

impl ProcessRunner for Disc {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        let n = {
            let mut c = self.calls.lock().unwrap();
            c.push(a.clone());
            c.len()
        };
        if self.cancel_at_call == Some(n) {
            return Ok(ProcessOutput {
                cancelled: true,
                ..Default::default()
            });
        }
        let out = PathBuf::from(a.last().unwrap());
        if a.iter().any(|x| x == "concat") {
            let i = a.iter().position(|x| x == "-i").unwrap();
            self.lists
                .lock()
                .unwrap()
                .push(std::fs::read_to_string(&a[i + 1]).unwrap());
            if self.fail_concat {
                return Ok(ProcessOutput {
                    exit_code: Some(1),
                    stderr: "No space left on device".into(),
                    ..Default::default()
                });
            }
            std::fs::write(&out, b"joined").unwrap();
            return Ok(ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            });
        }
        if self.other_error {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "Permission denied".into(),
                ..Default::default()
            });
        }
        let start = value_after(&a, "-ss").unwrap_or(0.0);
        let len = value_after(&a, "-t").unwrap_or(f64::INFINITY);
        let stop = self
            .bad
            .iter()
            .filter(|(s, e)| *e > start && *s < start + len)
            .map(|(s, _)| s.max(start))
            .fold(f64::INFINITY, f64::min);
        std::fs::write(&out, format!("from {start}")).unwrap();
        if stop.is_finite() {
            on_line(&format!("out_time_us={}", ((stop - start) * 1e6) as u64));
            on_line("progress=continue");
            return Ok(ProcessOutput {
                exit_code: Some(0),
                stderr: "[dvdvideo @ 0x1] Unable to read next block of PGC\nError during demuxing: Generic error in an external library\n".into(),
                ..Default::default()
            });
        }
        on_line(&format!("out_time_us={}", (len.min(1e6) * 1e6) as u64));
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn job(name: &str, duration: f64) -> ExportJob {
    let mut t = Title::empty(
        2,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 2,
        },
    );
    t.duration_secs = duration;
    t.chapters = vec![
        Chapter {
            start_secs: 0.0,
            end_secs: 50.0,
            title: None,
        },
        Chapter {
            start_secs: 50.0,
            end_secs: duration,
            title: None,
        },
    ];
    let dir = common::scratch_dir(&format!("rescue-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    ExportJob {
        title: t,
        output: dir.join("Film.mkv"),
        range: None,
    }
}

fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "Film.mkv")
        .collect()
}

fn ffmpeg() -> &'static Path {
    Path::new("ffmpeg")
}

#[test]
fn unbeschaedigter_titel_ein_durchlauf_ohne_concat() {
    let j = job("clean", 100.0);
    let disc = Disc::new(vec![]);
    let r = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert!(r.gaps.is_empty());
    assert_eq!(std::fs::read_to_string(&j.output).unwrap(), "from 0");
    assert_eq!(disc.calls.lock().unwrap().len(), 1);
    assert!(leftovers(j.output.parent().unwrap()).is_empty());
}

#[test]
fn eine_luecke_wird_uebersprungen_und_zusammengefuegt() {
    let j = job("one", 100.0);
    let disc = Disc::new(vec![(40.0, 41.0)]);
    let r = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert_eq!(r.gaps, vec![(40.0, 42.0)]);
    assert_eq!(std::fs::read_to_string(&j.output).unwrap(), "joined");
    let reads = disc.reads();
    assert_eq!(reads.len(), 2);
    assert_eq!(value_after(&reads[1], "-ss"), Some(42.0));
    // `-ss` sits before `-i` (input seek), the length follows.
    let ss = reads[1].iter().position(|x| x == "-ss").unwrap();
    let i = reads[1].iter().position(|x| x == "-i").unwrap();
    assert!(ss < i);
    assert_eq!(value_after(&reads[1], "-t"), Some(58.0));
    let list = &disc.lists.lock().unwrap()[0];
    assert!(list.starts_with("ffconcat version 1.0"));
    let r0 = list.find(".r00").unwrap();
    let r1 = list.find(".r01").unwrap();
    assert!(r0 < r1);
    assert!(
        leftovers(j.output.parent().unwrap()).is_empty(),
        "Teile/Liste aufgeräumt"
    );
}

#[test]
fn concat_nimmt_alle_spuren_und_verschobene_kapitel() {
    let j = job("concat-args", 100.0);
    let disc = Disc::new(vec![(30.0, 31.0)]);
    run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    let calls = disc.calls.lock().unwrap();
    let concat = calls
        .iter()
        .find(|a| a.iter().any(|x| x == "concat"))
        .unwrap();
    let s = concat.join(" ");
    assert!(s.contains("-f concat -safe 0 -i"), "{s}");
    assert!(s.contains("-f ffmetadata -i"), "{s}");
    assert!(
        s.contains("-map 0 -map_chapters 1 -c copy -f matroska"),
        "{s}"
    );
}

#[test]
fn sofortiger_fehler_nach_dem_sprung_vergroessert_den_sprung() {
    let j = job("grow", 200.0);
    // 40–50 unreadable: jumps 2 → 42 (fails), +5 → 47 (fails), +15 → 62 (ok).
    let disc = Disc::new(vec![(40.0, 50.0)]);
    let r = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    let starts: Vec<f64> = disc
        .reads()
        .iter()
        .map(|a| value_after(a, "-ss").unwrap_or(0.0))
        .collect();
    assert_eq!(starts, vec![0.0, 42.0, 47.0, 62.0]);
    assert_eq!(r.gaps, vec![(40.0, 62.0)]);
}

#[test]
fn mehrere_luecken() {
    let j = job("many", 300.0);
    let disc = Disc::new(vec![(10.0, 11.0), (100.0, 101.0), (250.0, 251.0)]);
    let r = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert_eq!(r.gaps, vec![(10.0, 12.0), (100.0, 102.0), (250.0, 252.0)]);
    assert_eq!(disc.lists.lock().unwrap()[0].matches("file '").count(), 4);
}

#[test]
fn luecke_bis_zum_ende() {
    let j = job("tail", 100.0);
    let disc = Disc::new(vec![(90.0, 1000.0)]);
    let r = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert_eq!(r.gaps.last().unwrap().1, 100.0);
    assert_eq!(r.gaps.len(), 1);
    assert!(j.output.is_file());
}

#[test]
fn komplett_unlesbarer_titel_ist_ein_lesefehler() {
    let j = job("dead", 100.0);
    let disc = Disc::new(vec![(0.0, 1000.0)]);
    let err = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::ReadError { .. }), "{err:?}");
    assert!(!j.output.exists());
    assert!(leftovers(j.output.parent().unwrap()).is_empty());
}

#[test]
fn anderer_fehler_wird_weitergegeben() {
    let j = job("other", 100.0);
    let mut disc = Disc::new(vec![]);
    disc.other_error = true;
    let err = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Ffmpeg(_)), "{err:?}");
}

#[test]
fn fehlgeschlagenes_zusammenfuegen_raeumt_auf() {
    let j = job("concat-fail", 100.0);
    let mut disc = Disc::new(vec![(40.0, 41.0)]);
    disc.fail_concat = true;
    assert!(
        run_rescue(
            &disc,
            ffmpeg(),
            &j,
            Box::new(|_| {}),
            CancelToken::new(),
            remux_command
        )
        .is_err()
    );
    assert!(!j.output.exists());
    assert!(leftovers(j.output.parent().unwrap()).is_empty());
}

#[test]
fn abbruch_raeumt_teile_weg() {
    let j = job("cancel", 100.0);
    let mut disc = Disc::new(vec![(40.0, 41.0)]);
    disc.cancel_at_call = Some(2);
    let err = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Cancelled));
    assert!(!j.output.exists());
    assert!(leftovers(j.output.parent().unwrap()).is_empty());
}

#[test]
fn bereich_und_fortschritt_beziehen_sich_auf_den_ganzen_titel() {
    let mut j = job("range", 1000.0);
    j.range = Some((100.0, 200.0));
    let disc = Disc::new(vec![(150.0, 151.0)]);
    let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let r = run_rescue(
        &disc,
        ffmpeg(),
        &j,
        Box::new(move |u| s.lock().unwrap().push(u.percent)),
        CancelToken::new(),
        stage_command,
    )
    .unwrap();
    assert_eq!(r.gaps, vec![(150.0, 152.0)]);
    assert!((r.total_secs - 100.0).abs() < 1e-9);
    let starts: Vec<f64> = disc
        .reads()
        .iter()
        .map(|a| value_after(a, "-ss").unwrap())
        .collect();
    assert_eq!(starts, vec![100.0, 152.0]);
    let seen = seen.lock().unwrap();
    // The first segment stopped at 50 s of 100 s.
    assert!(seen.iter().any(|p| (p - 50.0).abs() < 0.01), "{seen:?}");
}

/// Real FFmpeg for everything; the first read stops after 4 s like a scratch
/// (shortened `-t`, exit 0, read-error marker), as the real sidecar would.
struct ScratchedSidecar {
    first: Mutex<bool>,
}

impl ProcessRunner for ScratchedSidecar {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        plattenbau_core::process::SystemRunner.run(spec)
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        on_line: LineSink,
        token: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let mut spec = spec.clone();
        let scratch = std::mem::replace(&mut *self.first.lock().unwrap(), false);
        if scratch {
            let a = spec.args_lossy();
            let t = a.iter().position(|x| x == "-t").unwrap();
            spec.args[t + 1] = "4".into();
        }
        let mut out = plattenbau_core::process::SystemRunner.spawn(&spec, on_line, token)?;
        if scratch {
            out.stderr
                .push_str("Error during demuxing: Input/output error\n");
        }
        Ok(out)
    }
}

#[test]
fn echtes_ffmpeg_fuegt_die_teile_zusammen() {
    let paths = common::ffmpeg_paths();
    let src = common::generate_video(&common::VideoSpec {
        duration_secs: 12,
        chapters: 3,
        ..Default::default()
    });
    let title = plattenbau_core::source::analyze_source(
        &plattenbau_core::process::SystemRunner,
        &paths.ffprobe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0);
    let dir = common::scratch_dir("rescue-real");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("Film.mkv");
    let _ = std::fs::remove_file(&out);
    let j = ExportJob {
        title,
        output: out.clone(),
        range: None,
    };
    let runner = ScratchedSidecar {
        first: Mutex::new(true),
    };
    let r = run_rescue(
        &runner,
        &paths.ffmpeg,
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert_eq!(r.gaps.len(), 1);
    assert!((r.gaps[0].0 - 4.0).abs() < 0.5, "{:?}", r.gaps);
    let probe = common::ffprobe_json(&out);
    let d = common::duration_secs(&probe);
    // 12 s minus the 2 s jump.
    assert!((d - 10.0).abs() < 1.0, "Dauer {d}");
    let types: Vec<&str> = probe["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["codec_type"].as_str().unwrap())
        .collect();
    assert!(
        types.contains(&"video") && types.contains(&"audio"),
        "{types:?}"
    );
    assert!(!probe["chapters"].as_array().unwrap().is_empty());
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}
