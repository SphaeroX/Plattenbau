use plattenbau_core::ffmpeg::{
    Capabilities, parse_demuxers, parse_encoders, parse_hwaccels, parse_version,
};

const VERSION: &str = include_str!("fixtures/ffmpeg/version.txt");
const DEMUXERS: &str = include_str!("fixtures/ffmpeg/demuxers.txt");
const PROTOCOLS: &str = include_str!("fixtures/ffmpeg/protocols.txt");
const ENCODERS: &str = include_str!("fixtures/ffmpeg/encoders.txt");
const HWACCELS: &str = include_str!("fixtures/ffmpeg/hwaccels.txt");

#[test]
fn parses_version_from_first_line() {
    let v = parse_version(VERSION).expect("version");
    assert_eq!(v, "9.1-full_build-www.gyan.dev");
    assert!(!v.contains("Copyright"));
}

#[test]
fn version_parse_fails_on_garbage() {
    assert!(parse_version("hello world").is_none());
    assert!(parse_version("").is_none());
}

#[test]
fn detects_dvdvideo_demuxer() {
    let demuxers = parse_demuxers(DEMUXERS);
    assert!(demuxers.contains("dvdvideo"));
    assert!(demuxers.contains("matroska,webm") || demuxers.contains("matroska"));
}

#[test]
fn missing_dvdvideo_is_reported() {
    let demuxers = parse_demuxers(
        " D  mov,mp4,m4a,3gp,3g2,mj2 QuickTime / MOV\n D  avi             AVI (Audio Video Interleaved)\n",
    );
    assert!(!demuxers.contains("dvdvideo"));
    assert!(demuxers.contains("avi"));
}

#[test]
fn detects_encoders() {
    let encoders = parse_encoders(ENCODERS);
    assert!(encoders.contains("libx264"));
    assert!(encoders.contains("libx265"));
    assert!(encoders.contains("aac"));
    // header lines must not be parsed as encoders
    assert!(!encoders.contains("="));
    assert!(!encoders.contains("------"));
}

#[test]
fn detects_hwaccels() {
    let hw = parse_hwaccels(HWACCELS);
    assert!(
        hw.iter()
            .any(|h| h == "cuda" || h == "d3d11va" || h == "qsv")
    );
    assert!(!hw.iter().any(|h| h.contains("Hardware")));
}

#[test]
fn capabilities_combine_outputs() {
    let caps =
        Capabilities::from_outputs(VERSION, DEMUXERS, PROTOCOLS, ENCODERS, HWACCELS).expect("caps");
    assert!(caps.dvd_video);
    assert!(caps.bluray);
    assert!(!caps.bluray_ready(), "protocol alone is not enough");
    assert!(caps.has_encoder("libx265"));
    assert!(!caps.has_encoder("does_not_exist"));
}
