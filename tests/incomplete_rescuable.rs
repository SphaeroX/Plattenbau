//! A DVD title that stays too short (even after the sector copy) must still
//! be archivable: the job offers „Mit Lücken retten“, and that ends with
//! what was read plus a reported gap – not with the same error again.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{FfmpegExecutor, Job, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{Title, TitleInput};

const SECS: f64 = 1232.48;

fn value_after(a: &[String], flag: &str) -> Option<f64> {
    a.iter()
        .position(|x| x == flag)
        .and_then(|i| a.get(i + 1))
        .and_then(|v| v.parse().ok())
}

/// The disc holds 600 s of the title: `dvdvideo` always stops there (or
/// after 4 s for a piece starting before 600 s). Encodes and joins succeed.
struct ShortDisc;

impl ProcessRunner for ShortDisc {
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
        std::fs::write(a.last().unwrap(), b"mkv").unwrap();
        let reached = if a.iter().any(|x| x == "dvdvideo") {
            let start = value_after(&a, "-ss").unwrap_or(0.0);
            if start < 600.0 {
                4.0
            } else {
                value_after(&a, "-t").unwrap_or(SECS - start)
            }
        } else {
            value_after(&a, "-t").unwrap_or(SECS)
        };
        on_line(&format!("out_time_us={}", (reached * 1e6) as u64));
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn queue(dir: &Path, profile: bool, structure_known: bool) -> &'static Mutex<Queue> {
    let mut t = Title::empty(
        3,
        TitleInput::DvdTitle {
            // No IFO here: the sector copy fails as well.
            path: dir.join("laufwerk"),
            title: 3,
        },
    );
    t.duration_secs = SECS;
    t.structure_known = structure_known;
    let job = Job::new(
        3,
        "Disc".into(),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: dir.join("Archiv").join("S12E02.mkv"),
            episode: None,
        }],
        profile.then(Default::default),
        None,
    );
    Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })))
}

fn exec(dir: &Path) -> FfmpegExecutor {
    FfmpegExecutor {
        runner: Box::new(ShortDisc),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx265".into(),
        work_root: dir.join("work"),
        http: None,
    }
}

fn check(name: &str, profile: bool, structure_known: bool) {
    let dir = common::scratch_dir(name);
    let q = queue(&dir, profile, structure_known);
    let ex = exec(&dir);
    run_until_idle(q, &ex, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Failed);
    assert!(
        j.rescuable,
        "„Mit Lücken retten“ muss angeboten werden: {:?}",
        j.error
    );
    let err = j.error.clone().unwrap_or_default();
    assert!(err.contains("Mit Lücken retten"), "{err}");
    assert!(
        err.trim_end().ends_with("Bericht."),
        "Ausweg steht am Ende: {err}"
    );

    assert!(q.lock().unwrap().retry_rescue(3));
    run_until_idle(q, &ex, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Done, "{:?}\n{:#?}", j.error, j.log);
    assert!(dir.join("Archiv").join("S12E02.mkv").is_file());
    assert!(
        j.warnings
            .iter()
            .any(|w| w.contains("Rettungsmodus") && w.contains("Lücke")),
        "{:#?}",
        j.warnings
    );
    assert!(
        !j.log.iter().any(|l| l.contains("neu eingelesen")),
        "{:#?}",
        j.log
    );
}

#[test]
fn kodieren_zu_kurz_auch_nach_sektorkopie_bietet_retten_an() {
    check("incomplete-encode-fallback", true, true);
}

#[test]
fn kodieren_zu_kurz_ohne_zellstruktur_bietet_retten_an() {
    check("incomplete-encode", true, false);
}

#[test]
fn verlustfrei_zu_kurz_bietet_retten_an() {
    check("incomplete-remux", false, true);
}

/// The work file is still too short after reading it again (Paket C): the
/// job offers the rescue, and the bad work file does not stay – otherwise
/// the rescue would encode it without a gap in the report.
#[test]
fn zwischendatei_zweimal_zu_kurz_bietet_retten_an_und_wird_verworfen() {
    struct ShortEncode;
    impl ProcessRunner for ShortEncode {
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
            std::fs::write(a.last().unwrap(), b"mkv").unwrap();
            let reached = if a.iter().any(|x| x == "dvdvideo") {
                SECS
            } else {
                4.0
            };
            on_line(&format!("out_time_us={}", (reached * 1e6) as u64));
            on_line("progress=end");
            Ok(ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            })
        }
    }
    let dir = common::scratch_dir("incomplete-staged-twice");
    let q = queue(&dir, true, false);
    let ex = FfmpegExecutor {
        runner: Box::new(ShortEncode),
        ..exec(&dir)
    };
    run_until_idle(q, &ex, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Failed);
    assert!(j.rescuable, "{:?}", j.error);
    assert!(j.staged[0].is_none(), "{:?}", j.staged);
    assert_eq!(j.read_next, 0);
    assert!(!dir.join("work").join("job-3").join("item-0.mkv").exists());
}
