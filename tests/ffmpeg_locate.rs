use std::fs;
use std::path::Path;

use plattenbau_core::ffmpeg::{FfmpegError, LocateConfig, locate};

fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"").unwrap();
}

fn tempdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("plattenbau-locate-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn finds_plain_names_in_configured_dir() {
    let dir = tempdir("plain");
    touch(&dir.join("ffmpeg.exe"));
    touch(&dir.join("ffprobe.exe"));
    let paths = locate(&LocateConfig {
        configured_dir: Some(dir.clone()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(paths.ffmpeg, dir.join("ffmpeg.exe"));
    assert_eq!(paths.ffprobe, dir.join("ffprobe.exe"));
}

#[test]
fn finds_tauri_sidecar_names() {
    let dir = tempdir("sidecar");
    touch(&dir.join("binaries/ffmpeg-x86_64-pc-windows-msvc.exe"));
    touch(&dir.join("binaries/ffprobe-x86_64-pc-windows-msvc.exe"));
    let paths = locate(&LocateConfig {
        exe_dir: Some(dir.clone()),
        ..Default::default()
    })
    .unwrap();
    assert!(
        paths
            .ffmpeg
            .ends_with("binaries/ffmpeg-x86_64-pc-windows-msvc.exe")
    );
    assert!(
        paths
            .ffprobe
            .ends_with("binaries/ffprobe-x86_64-pc-windows-msvc.exe")
    );
}

#[test]
fn configured_dir_wins_over_exe_dir() {
    let a = tempdir("prio-a");
    let b = tempdir("prio-b");
    for d in [&a, &b] {
        touch(&d.join("ffmpeg.exe"));
        touch(&d.join("ffprobe.exe"));
    }
    let paths = locate(&LocateConfig {
        configured_dir: Some(a.clone()),
        env_dir: None,
        exe_dir: Some(b.clone()),
    })
    .unwrap();
    assert_eq!(paths.ffmpeg, a.join("ffmpeg.exe"));
}

#[test]
fn missing_ffmpeg_gives_understandable_error() {
    let dir = tempdir("missing");
    touch(&dir.join("ffmpeg.exe")); // ffprobe fehlt
    let err = locate(&LocateConfig {
        configured_dir: Some(dir),
        ..Default::default()
    })
    .unwrap_err();
    assert!(matches!(err, FfmpegError::NotFound { .. }));
    let msg = err.to_string();
    assert!(
        msg.contains("FFmpeg"),
        "message should be user friendly: {msg}"
    );
}

#[test]
fn finds_ffmpeg_next_to_the_installed_exe() {
    // Installed layout (NSIS): the sidecars are copied next to the app as plain names.
    let dir = tempdir("installed");
    touch(&dir.join("Plattenbau.exe"));
    touch(&dir.join("ffmpeg.exe"));
    touch(&dir.join("ffprobe.exe"));
    let paths = locate(&LocateConfig {
        exe_dir: Some(dir.clone()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(paths.ffmpeg, dir.join("ffmpeg.exe"));
    assert_eq!(paths.ffprobe, dir.join("ffprobe.exe"));
}
