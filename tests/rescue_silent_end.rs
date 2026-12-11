//! "Mit Lücken retten": a piece that FFmpeg's `dvdvideo` ends silently
//! (exit code 0, empty stderr) long before its end is no complete rescue.
//! The missing rest is treated like a read error: a gap in the report, and
//! the rescue goes on behind it.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::export::{ExportJob, remux_command};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::rescue::run_rescue;
use plattenbau_core::source::{Title, TitleInput};

const SECS: f64 = 1200.0;

fn value_after(a: &[String], flag: &str) -> Option<f64> {
    a.iter()
        .position(|x| x == flag)
        .and_then(|i| a.get(i + 1))
        .and_then(|v| v.parse().ok())
}

/// Pieces starting before `silent_until` stop after 4 s without an error;
/// later pieces read to their end. The join just writes its output.
struct SilentEnd {
    silent_until: f64,
}

impl ProcessRunner for SilentEnd {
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
        std::fs::write(&out, b"piece").unwrap();
        if a.iter().any(|x| x == "concat") {
            on_line("progress=end");
            return Ok(ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            });
        }
        let start = value_after(&a, "-ss").unwrap_or(0.0);
        let len = value_after(&a, "-t").unwrap_or(SECS - start);
        let reached = if start < self.silent_until { 4.0 } else { len };
        on_line(&format!("out_time_us={}", (reached * 1e6) as u64));
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn job(name: &str) -> ExportJob {
    let mut t = Title::empty(
        3,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 3,
        },
    );
    t.duration_secs = SECS;
    let dir = common::scratch_dir(&format!("rescue-silent-{name}"));
    ExportJob {
        title: t,
        output: dir.join("S12E02.mkv"),
        range: None,
    }
}

#[test]
fn stilles_fruehes_ende_wird_zur_luecke() {
    let j = job("gap");
    let report = run_rescue(
        &SilentEnd {
            silent_until: 600.0,
        },
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert!(
        !report.gaps.is_empty(),
        "kein vollständiger Erfolg: {report:?}"
    );
    assert!((report.gaps[0].0 - 4.0).abs() < 0.01, "{report:?}");
    // Each restart reads 4 s again: every jump behind it is reported.
    assert!(report.lost_secs() > 100.0, "{report:?}");
    assert!(report.gaps.iter().all(|(_, e)| *e <= 600.0), "{report:?}");
    assert!(j.output.is_file());
}

#[test]
fn vollstaendige_teile_bleiben_ohne_luecke() {
    let j = job("full");
    let report = run_rescue(
        &SilentEnd { silent_until: 0.0 },
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
        remux_command,
    )
    .unwrap();
    assert!(report.gaps.is_empty(), "{report:?}");
}
