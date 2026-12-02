//! Task_32: a scratch in the middle of a title must not leave a silently
//! truncated file. FFmpeg ends with exit code 0 after "Error during demuxing"
//! (fftools/ffmpeg_demux.c), so the export looks at stderr.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::export::{
    ExportError, ExportJob, READ_ERROR_PREFIX, has_read_error, run_export,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{Title, TitleInput};

/// FFmpeg stand-in: reports progress up to `reached` seconds, writes the
/// output it is given and ends with `exit` and `stderr`.
struct Fake {
    reached: f64,
    exit: i32,
    stderr: &'static str,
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
        let out = PathBuf::from(spec.args_lossy().last().unwrap());
        std::fs::write(&out, b"mkv").unwrap();
        on_line(&format!("out_time_us={}", (self.reached * 1e6) as u64));
        on_line("progress=continue");
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(self.exit),
            stderr: self.stderr.into(),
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
    t.duration_secs = 5520.0;
    let dir = common::scratch_dir(&format!("read-error-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    ExportJob {
        title: t,
        output: dir.join("Film.mkv"),
        range: None,
    }
}

fn part_of(p: &Path) -> PathBuf {
    plattenbau_core::archive::part_path(p)
}

#[test]
fn erkennt_lesefehler_marker() {
    assert!(has_read_error(
        "[dvdvideo @ 0x1] Unable to read next block of PGC\n"
    ));
    assert!(has_read_error(
        "Error during demuxing: Generic error in an external library"
    ));
    assert!(has_read_error("libdvdnav: Error reading from DVD."));
    assert!(has_read_error("libdvdnav: Error reading NAV packet."));
    assert!(has_read_error("E:\\: Input/output error"));
    assert!(!has_read_error(""));
    assert!(!has_read_error("No space left on device"));
    assert!(!has_read_error("Past duration 0.999 too large"));
}

#[test]
fn exit_null_mit_lesefehler_ist_kein_erfolg() {
    let j = job("exit0");
    let fake = Fake {
        reached: 2472.0,
        exit: 0,
        stderr: "[dvdvideo @ 0x1] Unable to read next block of PGC\nError during demuxing: Generic error in an external library\n",
    };
    let err = run_export(
        &fake,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    match &err {
        ExportError::ReadError {
            reached_secs,
            total_secs,
        } => {
            assert!((reached_secs - 2472.0).abs() < 0.01);
            assert!((total_secs - 5520.0).abs() < 0.01);
        }
        other => panic!("ReadError erwartet, war {other:?}"),
    }
    assert!(
        !j.output.exists(),
        "abgeschnittene Datei darf nicht bleiben"
    );
    assert!(!part_of(&j.output).exists(), ".part muss weg");
}

#[test]
fn exit_ungleich_null_mit_lesefehler_ebenso() {
    let j = job("exit1");
    let fake = Fake {
        reached: 10.0,
        exit: 1,
        stderr: "libdvdnav: Error reading from DVD.\n",
    };
    let err = run_export(
        &fake,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::ReadError { .. }), "{err:?}");
    assert!(!part_of(&j.output).exists());
}

#[test]
fn ohne_marker_bleibt_alles_wie_bisher() {
    let j = job("ok");
    let fake = Fake {
        reached: 5520.0,
        exit: 0,
        stderr: "",
    };
    run_export(
        &fake,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    assert!(j.output.is_file());
}

#[test]
fn meldung_nennt_stelle_und_rettungsmodus() {
    let text = ExportError::ReadError {
        reached_secs: 2472.0,
        total_secs: 5520.0,
    }
    .to_string();
    assert!(text.starts_with(READ_ERROR_PREFIX), "{text}");
    assert!(text.contains("0:41:12"), "{text}");
    assert!(text.contains("1:32:00"), "{text}");
    assert!(text.contains("Mit Lücken retten"), "{text}");
}
