//! MakeMKV export path: `.part`, cleanup, cancellation, encoding hand-off.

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
        _: CancelToken,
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
        std::fs::write(&out, b"rip").unwrap();
        on_line("PRGV:50,0,100");
        on_line("PRGV:100,100,100");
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
fn stage_rips_through_makemkv_into_a_part_file() {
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
    assert!(!part(&j.output).exists());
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
