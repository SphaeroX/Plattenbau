//! MakeMKV export path: `.part` work folder, cleanup, cancellation, encoding hand-off.
//!
//! `makemkvcon mkv <source> <title> <destination folder>` writes a file it
//! names itself into an existing folder; it never takes a target file name.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::export::{ExportError, ExportJob, run_export, run_stage};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::Job;
use plattenbau_core::source::{Title, TitleInput};

#[derive(Default)]
struct Fake {
    fail: bool,
    /// Robot lines printed before the process ends.
    lines: Vec<&'static str>,
    /// Exit code 1 without anything on stderr, like makemkvcon in robot mode.
    silent_failure: bool,
    /// Report success without writing a title.
    no_file: bool,
    /// Cancelled as soon as the rip is done, i.e. while FFmpeg cuts.
    cancel_after_rip: Option<CancelToken>,
    calls: Mutex<Vec<Vec<String>>>,
    cancel: CancelToken,
}

impl ProcessRunner for Fake {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        token: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        self.calls.lock().unwrap().push(a.clone());
        if self.cancel.is_cancelled() {
            return Ok(ProcessOutput {
                cancelled: true,
                ..Default::default()
            });
        }
        if self.fail {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "MakeMKV: Lizenz abgelaufen".into(),
                ..Default::default()
            });
        }
        let out = PathBuf::from(a.last().unwrap());
        if a.get(2).map(String::as_str) != Some("mkv") {
            // FFmpeg (cut after the rip) stops when its token is cancelled,
            // otherwise it writes the file it is given.
            if token.is_cancelled() {
                return Ok(ProcessOutput {
                    cancelled: true,
                    ..Default::default()
                });
            }
            std::fs::write(&out, b"cut").unwrap();
            return Ok(ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            });
        }
        // makemkvcon refuses a destination that is not an existing folder.
        if !out.is_dir() {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: format!("Failed to open output directory {}", out.display()),
                ..Default::default()
            });
        }
        for line in &self.lines {
            on_line(line);
        }
        if self.silent_failure {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                ..Default::default()
            });
        }
        if !self.no_file {
            // MakeMKV picks the file name itself.
            std::fs::write(out.join("title_t07.mkv"), b"rip").unwrap();
        }
        if self.lines.is_empty() {
            on_line("PRGV:50,0,100");
            on_line("PRGV:100,100,100");
        }
        if let Some(t) = &self.cancel_after_rip {
            t.cancel();
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn job(tool: &Path, title_id: u32) -> ExportJob {
    let mut t = Title::empty(
        1,
        TitleInput::MakeMkvTitle {
            exe: tool.to_path_buf(),
            disc_index: 2,
            title_id,
        },
    );
    t.duration_secs = 60.0;
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ExportJob {
        title: t,
        output: common::scratch_dir(&format!("mkv-export-out-{n}")).join("Film_t01.mkv"),
        range: None,
    }
}

fn tool() -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = common::scratch_dir(&format!("mkv-export-tool-{n}"));
    std::fs::create_dir_all(&d).unwrap();
    let exe = d.join("makemkvcon64.exe");
    std::fs::write(&exe, b"x").unwrap();
    exe
}

fn job_queue(j: &ExportJob) -> plattenbau_core::queue::Job {
    plattenbau_core::queue::Job::new(
        1,
        "Job 1".into(),
        true,
        vec![plattenbau_core::queue::JobItem {
            title: j.title.clone(),
            range: None,
            output: j.output.clone(),
            episode: None,
        }],
        None,
        None,
    )
}

fn part(p: &Path) -> PathBuf {
    plattenbau_core::archive::part_path(p)
}

#[test]
fn stage_rips_through_makemkv_into_a_part_folder() {
    let f = Fake::default();
    let exe = tool();
    let j = job(&exe, 7);
    let updates = std::sync::Arc::new(Mutex::new(Vec::new()));
    let sink = updates.clone();
    run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(move |u| sink.lock().unwrap().push(u.percent)),
        CancelToken::new(),
    )
    .unwrap();
    assert!(j.output.is_file());
    assert_eq!(std::fs::read(&j.output).unwrap(), b"rip");
    assert!(!part(&j.output).exists(), "work folder is removed");
    let calls = f.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][2], "mkv");
    assert_eq!(calls[0][3], "disc:2");
    assert_eq!(calls[0][4], "7");
    assert!(
        calls[0].last().unwrap().ends_with(".mkv.part"),
        "{:?}",
        calls[0]
    );
    assert_eq!(*updates.lock().unwrap(), vec![50.0, 100.0]);
}

#[test]
fn remux_without_range_needs_no_ffmpeg() {
    let f = Fake::default();
    let j = job(&tool(), 1);
    run_export(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    assert!(j.output.is_file());
    assert_eq!(f.calls.lock().unwrap().len(), 1);
}

#[test]
fn a_failure_removes_the_part_file() {
    let f = Fake {
        fail: true,
        ..Default::default()
    };
    let j = job(&tool(), 1);
    let err = run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Ffmpeg(_)));
    assert!(!part(&j.output).exists());
    assert!(!j.output.exists());
}

#[test]
fn cancellation_removes_the_part_file() {
    let tok = CancelToken::new();
    tok.cancel();
    let f = Fake {
        cancel: tok.clone(),
        ..Default::default()
    };
    let j = job(&tool(), 1);
    let err = run_stage(&f, Path::new("ffmpeg"), &j, Box::new(|_| {}), tok).unwrap_err();
    assert!(matches!(err, ExportError::Cancelled));
    assert!(!part(&j.output).exists());
}

#[test]
fn failed_rip_returns_a_readable_error() {
    let f = Fake {
        fail: true,
        ..Default::default()
    };
    let j = job(&tool(), 1);
    let err = run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Lizenz"), "{err}");
}

#[test]
fn a_range_is_cut_with_ffmpeg_after_the_rip() {
    let f = Fake::default();
    let exe = tool();
    let mut j = job(&exe, 3);
    j.range = Some((10.0, 20.0));
    run_export(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    let calls = f.calls.lock().unwrap();
    assert_eq!(calls.len(), 2, "rip, then cut");
    assert_eq!(calls[1][0], "-hide_banner");
    assert!(calls[1].contains(&"-ss".to_string()), "{:?}", calls[1]);
    assert!(j.output.is_file());
}

#[test]
fn queue_roundtrip_keeps_the_backend_input() {
    let j = job(&tool(), 9);
    let job = job_queue(&j);
    let text = serde_json::to_string(&job).unwrap();
    let back: Job = serde_json::from_str(&text).unwrap();
    assert!(matches!(
        back.items[0].title.input,
        TitleInput::MakeMkvTitle {
            disc_index: 2,
            title_id: 9,
            ..
        }
    ));
}

#[test]
fn a_stale_part_file_does_not_block_the_work_folder() {
    let f = Fake::default();
    let j = job(&tool(), 7);
    std::fs::write(part(&j.output), b"alt").unwrap();
    run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    assert_eq!(std::fs::read(&j.output).unwrap(), b"rip");
    assert!(!part(&j.output).exists());
}

#[test]
fn success_without_a_title_is_an_error() {
    let f = Fake {
        no_file: true,
        ..Default::default()
    };
    let j = job(&tool(), 7);
    let err = run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("keine Datei"), "{err}");
    assert!(!part(&j.output).exists());
    assert!(!j.output.exists());
}

/// `PRGV:current,total,max`: both bars count up to `max`.
#[test]
fn progress_is_measured_against_the_maximum() {
    let f = Fake {
        lines: vec!["PRGV:32768,16384,65536", "PRGV:65536,65536,65536"],
        ..Default::default()
    };
    let j = job(&tool(), 7);
    let updates = std::sync::Arc::new(Mutex::new(Vec::new()));
    let sink = updates.clone();
    run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(move |u| sink.lock().unwrap().push((u.percent, u.done))),
        CancelToken::new(),
    )
    .unwrap();
    assert_eq!(*updates.lock().unwrap(), vec![(25.0, false), (100.0, true)]);
}

/// In robot mode makemkvcon reports errors as `MSG` lines on stdout.
#[test]
fn a_silent_failure_reports_the_last_robot_message() {
    let f = Fake {
        silent_failure: true,
        lines: vec![
            "MSG:1005,0,1,\"MakeMKV v1.17.7 win(x64-release) started\",\"%1 started\",\"MakeMKV v1.17.7\"",
            "MSG:5021,260,1,\"Evaluation period has expired.\",\"Evaluation period has expired.\"",
        ],
        ..Default::default()
    };
    let j = job(&tool(), 7);
    let err = run_stage(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("Evaluation period has expired"), "{err}");
    assert!(!part(&j.output).exists());
}

fn files_beside(output: &Path) -> Vec<String> {
    std::fs::read_dir(output.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_cut_title_leaves_only_the_final_file() {
    let f = Fake::default();
    let mut j = job(&tool(), 3);
    j.range = Some((10.0, 20.0));
    run_export(
        &f,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    assert_eq!(std::fs::read(&j.output).unwrap(), b"cut");
    assert_eq!(files_beside(&j.output), vec!["Film_t01.mkv".to_string()]);
}

/// The uncut rip must never sit under the final name: a cancelled cut would
/// leave a complete title where only a part of it was asked for.
#[test]
fn cancelling_during_the_cut_stops_ffmpeg_and_leaves_nothing_behind() {
    let tok = CancelToken::new();
    let f = Fake {
        cancel_after_rip: Some(tok.clone()),
        ..Default::default()
    };
    let mut j = job(&tool(), 3);
    j.range = Some((10.0, 20.0));
    let err = run_export(&f, Path::new("ffmpeg"), &j, Box::new(|_| {}), tok).unwrap_err();
    assert!(matches!(err, ExportError::Cancelled), "{err:?}");
    assert!(!j.output.exists());
    assert_eq!(files_beside(&j.output), Vec::<String>::new());
}

#[test]
fn cancelling_during_the_cut_also_stops_the_staging_step() {
    let tok = CancelToken::new();
    let f = Fake {
        cancel_after_rip: Some(tok.clone()),
        ..Default::default()
    };
    let mut j = job(&tool(), 3);
    j.range = Some((10.0, 20.0));
    let err = run_stage(&f, Path::new("ffmpeg"), &j, Box::new(|_| {}), tok).unwrap_err();
    assert!(matches!(err, ExportError::Cancelled), "{err:?}");
    assert_eq!(files_beside(&j.output), Vec::<String>::new());
}
