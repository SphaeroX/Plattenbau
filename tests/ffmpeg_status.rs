mod common;

use std::sync::Mutex;

use plattenbau_core::ffmpeg::{LocateConfig, status};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};

/// Fake runner answering FFmpeg queries from recorded fixture outputs.
struct FakeFfmpeg {
    calls: Mutex<Vec<Vec<String>>>,
}

impl ProcessRunner for FakeFfmpeg {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(args.clone());
        let stdout = match args.last().map(String::as_str) {
            Some("-version") => include_str!("fixtures/ffmpeg/version.txt"),
            Some("-demuxers") => include_str!("fixtures/ffmpeg/demuxers.txt"),
            Some("-protocols") => include_str!("fixtures/ffmpeg/protocols.txt"),
            Some("-encoders") => include_str!("fixtures/ffmpeg/encoders.txt"),
            Some("-hwaccels") => include_str!("fixtures/ffmpeg/hwaccels.txt"),
            _ => "",
        };
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: stdout.into(),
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
fn status_reports_version_dvd_and_hardware_encoders() {
    let dir = common::scratch_dir("status-fake");
    std::fs::write(dir.join("ffmpeg.exe"), b"").unwrap();
    std::fs::write(dir.join("ffprobe.exe"), b"").unwrap();
    let runner = FakeFfmpeg {
        calls: Mutex::new(vec![]),
    };
    let s = status(
        &runner,
        &LocateConfig {
            configured_dir: Some(dir),
            ..Default::default()
        },
    );
    assert!(s.found);
    assert!(s.dvd_video);
    assert!(!s.css, "empty fake binary has no CSS marker");
    assert!(!s.bluray, "empty fake binary has no libbluray marker");
    assert_eq!(s.version.as_deref(), Some("9.1-full_build-www.gyan.dev"));
    assert!(s.hardware_encoders.contains(&"hevc_nvenc".to_string()));
    assert_eq!(runner.calls.lock().unwrap().len(), 5);
}

#[test]
fn status_reports_bluray_support_from_protocol_and_marker() {
    let dir = common::scratch_dir("status-bluray");
    std::fs::write(dir.join("ffmpeg.exe"), b"xxlibblurayxx").unwrap();
    std::fs::write(dir.join("ffprobe.exe"), b"").unwrap();
    let runner = FakeFfmpeg {
        calls: Mutex::new(vec![]),
    };
    let s = status(
        &runner,
        &LocateConfig {
            configured_dir: Some(dir),
            ..Default::default()
        },
    );
    assert!(s.found);
    assert!(s.bluray);
}

#[test]
fn status_reports_css_support_from_binary_or_dll() {
    let dir = common::scratch_dir("status-css");
    std::fs::write(dir.join("ffmpeg.exe"), b"xxDVDCSS_METHODxx").unwrap();
    std::fs::write(dir.join("ffprobe.exe"), b"").unwrap();
    let runner = FakeFfmpeg {
        calls: Mutex::new(vec![]),
    };
    let s = status(
        &runner,
        &LocateConfig {
            configured_dir: Some(dir.clone()),
            ..Default::default()
        },
    );
    assert!(s.found);
    assert!(s.css);

    std::fs::write(dir.join("ffmpeg.exe"), b"no marker").unwrap();
    std::fs::write(dir.join("libdvdcss-2.dll"), b"dll").unwrap();
    let s = status(
        &runner,
        &LocateConfig {
            configured_dir: Some(dir),
            ..Default::default()
        },
    );
    assert!(s.css);
}

#[test]
fn status_without_ffmpeg_contains_error_instead_of_panicking() {
    let dir = common::scratch_dir("status-missing");
    let runner = FakeFfmpeg {
        calls: Mutex::new(vec![]),
    };
    let s = status(
        &runner,
        &LocateConfig {
            configured_dir: Some(dir),
            ..Default::default()
        },
    );
    assert!(!s.found);
    assert!(s.error.unwrap().contains("FFmpeg wurde nicht gefunden"));
}

#[test]
fn real_sidecar_supports_dvd_video() {
    let paths = common::ffmpeg_paths();
    let dir = paths.ffmpeg.parent().unwrap().to_path_buf();
    let s = status(
        &plattenbau_core::process::SystemRunner,
        &LocateConfig {
            configured_dir: Some(dir),
            ..Default::default()
        },
    );
    assert!(s.found, "{:?}", s.error);
    assert!(
        s.dvd_video,
        "bundled FFmpeg must contain the dvdvideo demuxer"
    );
    assert!(
        s.css,
        "bundled FFmpeg/libdvdcss must be able to decrypt CSS discs"
    );
}

#[test]
fn status_serializes_camel_case_for_the_ui() {
    let s = plattenbau_core::ffmpeg::FfmpegStatus {
        found: true,
        version: Some("x".into()),
        dvd_video: true,
        css: true,
        bluray: true,
        hardware_encoders: vec![],
        error: None,
    };
    let json = serde_json::to_value(&s).unwrap();
    assert!(json.get("dvdVideo").is_some());
    assert!(json.get("css").is_some());
    assert!(json.get("bluray").is_some());
    assert!(json.get("hardwareEncoders").is_some());
}
