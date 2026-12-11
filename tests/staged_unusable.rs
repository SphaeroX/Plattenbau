//! Jobs from 0.6.7 kept a nearly empty work file of a DVD title that FFmpeg
//! had stopped reading after seconds. "Erneut" went straight to the encode
//! and failed again with "Error opening input files: End of file". A work
//! file that cannot be opened, or is far shorter than the title, is thrown
//! away and the title is read again – without anything done by hand.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{FfmpegExecutor, Job, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{Title, TitleInput};

const SECS: f64 = 1232.48;

/// FFmpeg stand-in. Reading the disc (`dvdvideo`) writes a good work file.
/// Encoding looks at its input: "kaputt" cannot be opened, "kurz" holds 4 s,
/// anything else the whole title.
struct Fake;

impl ProcessRunner for Fake {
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
        let out = a.last().unwrap().clone();
        if a.iter().any(|x| x == "dvdvideo") {
            std::fs::write(&out, b"gut").unwrap();
            on_line(&format!("out_time_us={}", (SECS * 1e6) as u64));
            on_line("progress=end");
            return Ok(ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            });
        }
        let input = &a[a.iter().position(|x| x == "-i").unwrap() + 1];
        let content = std::fs::read(input).unwrap_or_default();
        if content == b"kaputt" {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "[in#0 @ 0x1] Error opening input: End of file\nError opening input file item-0.mkv.\nError opening input files: End of file\n".into(),
                ..Default::default()
            });
        }
        let reached = if content == b"kurz" { 4.0 } else { SECS };
        std::fs::write(&out, b"episode").unwrap();
        on_line(&format!("out_time_us={}", (reached * 1e6) as u64));
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

/// A job saved by 0.6.7: read completely, the work file is broken, the
/// encode failed.
fn old_job(dir: &Path, staged: &[u8]) -> Job {
    let mut t = Title::empty(
        3,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 3,
        },
    );
    t.duration_secs = SECS;
    let mut j = Job::new(
        3,
        "TWO_AND_A_HALF_MEN_S12_DISC_1".into(),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: dir.join("Archiv").join("S12E02.mkv"),
            episode: None,
        }],
        Some(Default::default()),
        None,
    );
    let work = dir.join("work").join("job-3");
    std::fs::create_dir_all(&work).unwrap();
    let file = work.join("item-0.mkv");
    std::fs::write(&file, staged).unwrap();
    j.staged = vec![Some(file)];
    j.read_next = 1;
    j.status = JobStatus::Failed;
    j.error = Some("FFmpeg meldet einen Fehler: Error opening input files: End of file".into());
    j
}

fn retry_and_run(dir: &Path, job: Job) -> Job {
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })));
    assert!(q.lock().unwrap().retry(3));
    let exec = FfmpegExecutor {
        runner: Box::new(Fake),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx265".into(),
        work_root: dir.join("work"),
        http: None,
    };
    run_until_idle(q, &exec, 1);
    q.lock().unwrap().jobs[0].clone()
}

#[test]
fn erneut_liest_eine_kaputte_zwischendatei_neu_ein() {
    let dir = common::scratch_dir("staged-broken");
    let j = retry_and_run(&dir, old_job(&dir, b"kaputt"));
    assert_eq!(j.status, JobStatus::Done, "{:?}\n{:#?}", j.error, j.log);
    assert!(dir.join("Archiv").join("S12E02.mkv").is_file());
    assert!(
        j.log
            .iter()
            .any(|l| l.contains("unbrauchbar") && l.contains("neu eingelesen")),
        "{:#?}",
        j.log
    );
}

#[test]
fn eine_zu_kurze_zwischendatei_wird_ebenso_neu_eingelesen() {
    let dir = common::scratch_dir("staged-short");
    let j = retry_and_run(&dir, old_job(&dir, b"kurz"));
    assert_eq!(j.status, JobStatus::Done, "{:?}\n{:#?}", j.error, j.log);
    assert!(
        j.log.iter().any(|l| l.contains("neu eingelesen")),
        "{:#?}",
        j.log
    );
}

#[test]
fn eine_brauchbare_zwischendatei_wird_nicht_neu_gelesen() {
    let dir = common::scratch_dir("staged-good");
    let j = retry_and_run(&dir, old_job(&dir, b"gut"));
    assert_eq!(j.status, JobStatus::Done);
    assert!(
        !j.log.iter().any(|l| l.contains("neu eingelesen")),
        "{:#?}",
        j.log
    );
    assert!(
        !j.log.iter().any(|l| l.starts_with("Einlesen")),
        "{:#?}",
        j.log
    );
}

/// FFmpeg cannot open even the freshly read work file: one new read, then
/// the job fails instead of reading the disc over and over.
#[test]
fn nur_einmal_neu_einlesen_dann_fehler() {
    struct NeverOpens;
    impl ProcessRunner for NeverOpens {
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
            if a.iter().any(|x| x == "dvdvideo") {
                std::fs::write(a.last().unwrap(), b"gut").unwrap();
                on_line(&format!("out_time_us={}", (SECS * 1e6) as u64));
                on_line("progress=end");
                return Ok(ProcessOutput {
                    exit_code: Some(0),
                    ..Default::default()
                });
            }
            Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "Error opening input files: End of file\n".into(),
                ..Default::default()
            })
        }
    }
    let dir = common::scratch_dir("staged-never");
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![old_job(&dir, b"kaputt")],
        paused: false,
    })));
    assert!(q.lock().unwrap().retry(3));
    let exec = FfmpegExecutor {
        runner: Box::new(NeverOpens),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx265".into(),
        work_root: dir.join("work"),
        http: None,
    };
    run_until_idle(q, &exec, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Failed);
    let rereads = j
        .log
        .iter()
        .filter(|l| l.contains("neu eingelesen"))
        .count();
    assert_eq!(rereads, 1, "{:#?}", j.log);
}

/// A work file of "Mit Lücken retten" is shorter by its gaps on purpose:
/// it is encoded, not read again.
#[test]
fn zwischendatei_mit_rettungsluecken_bleibt() {
    let dir = common::scratch_dir("staged-rescue");
    let mut job = old_job(&dir, b"kurz");
    job.rescue = true;
    let j = retry_and_run(&dir, job);
    assert_eq!(j.status, JobStatus::Done, "{:?}\n{:#?}", j.error, j.log);
    assert!(
        !j.log.iter().any(|l| l.contains("neu eingelesen")),
        "{:#?}",
        j.log
    );
}
