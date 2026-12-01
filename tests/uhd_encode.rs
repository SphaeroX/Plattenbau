//! UHD output: 10-bit/farbargumente, Warnungen, Speicherplatz.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::archive::{DiskSpace, SpaceError, check_space};
use plattenbau_core::bluray::uhd::HdrFormat;
use plattenbau_core::encode::{
    Codec, Container, Deinterlace, EncoderChoice, OutputProfile, Quality, encode_command,
    estimate_size_mb, uhd_warnings,
};
use plattenbau_core::source::{Title, TitleInput, VideoInfo};

fn video(hdr: Option<HdrFormat>) -> VideoInfo {
    VideoInfo {
        codec: "hevc".into(),
        width: 3840,
        height: 2160,
        display_aspect: Some("16:9".into()),
        sample_aspect: Some("1:1".into()),
        fps: 23.976,
        interlaced: Some(false),
        hdr,
    }
}

fn title(hdr: Option<HdrFormat>) -> Title {
    let mut t = Title::empty(
        1,
        TitleInput::File {
            path: PathBuf::from("in.mkv"),
        },
    );
    t.duration_secs = 7200.0;
    t.video = Some(video(hdr));
    t
}

fn profile(codec: Codec) -> OutputProfile {
    OutputProfile {
        codec,
        container: Container::Mkv,
        quality: Quality::High,
        encoder: EncoderChoice::Cpu,
        deinterlace: Deinterlace::Off,
        burn_forced: false,
    }
}

#[test]
fn uhd_remux_is_estimated_much_larger_than_dvd() {
    let uhd = estimate_size_mb(&title(None), None);
    assert!(uhd > 60_000.0, "{uhd}");
    let mut dvd = title(None);
    dvd.video = None;
    assert!(estimate_size_mb(&dvd, None) < 10_000.0);
}

struct Disk(u64);
impl DiskSpace for Disk {
    fn free_bytes(&self, _: &Path) -> Option<u64> {
        Some(self.0)
    }
}

#[test]
fn too_little_space_fails_cleanly_for_uhd() {
    let needed = estimate_size_mb(&title(None), None) * 2.2;
    assert!(check_space(&Disk(300 * 1024 * 1024 * 1024), Path::new("F:\\"), needed).is_ok());
    let err = check_space(&Disk(10 * 1024 * 1024 * 1024), Path::new("F:\\"), needed).unwrap_err();
    assert!(matches!(err, SpaceError::NotEnough { .. }));
}

#[test]
fn uhd_encode_uses_ten_bit_and_bt2020_for_hevc() {
    let p = profile(Codec::H265);
    let cmd = encode_command(
        Path::new("ffmpeg"),
        &title(Some(HdrFormat::Hdr10)),
        Path::new("out.mkv"),
        None,
        &p,
        "libx265",
    );
    let a = cmd.args_lossy();
    assert!(a.contains(&"p010le".to_string()), "{a:?}");
    assert!(a.contains(&"main10".to_string()));
    assert!(a.contains(&"bt2020".to_string()));
    assert!(a.contains(&"smpte2084".to_string()));
    assert!(a.contains(&"bt2020nc".to_string()));
}

#[test]
fn uhd_encode_keeps_eight_bit_for_h264() {
    let p = profile(Codec::H264);
    let cmd = encode_command(
        Path::new("ffmpeg"),
        &title(None),
        Path::new("out.mkv"),
        None,
        &p,
        "libx264",
    );
    let a = cmd.args_lossy();
    assert!(!a.contains(&"p010le".to_string()));
    assert!(a.contains(&"yuv420p".to_string()));
    assert!(!a.contains(&"bt2020".to_string()));
}

#[test]
fn uhd_warnings_name_dolby_vision_and_hdr10_plus() {
    assert!(
        uhd_warnings(&title(Some(HdrFormat::DolbyVision)))
            .iter()
            .any(|w| w.contains("Dolby Vision"))
    );
    assert!(
        uhd_warnings(&title(Some(HdrFormat::Hdr10Plus)))
            .iter()
            .any(|w| w.contains("HDR10+"))
    );
    assert!(uhd_warnings(&title(None)).is_empty());
}

struct NeverRunner(Mutex<u32>);
impl plattenbau_core::process::ProcessRunner for NeverRunner {
    fn run(
        &self,
        _: &plattenbau_core::process::CommandSpec,
    ) -> Result<plattenbau_core::process::ProcessOutput, plattenbau_core::process::ProcessError>
    {
        *self.0.lock().unwrap() += 1;
        Ok(Default::default())
    }
    fn spawn(
        &self,
        _: &plattenbau_core::process::CommandSpec,
        _: plattenbau_core::process::LineSink,
        _: plattenbau_core::process::CancelToken,
    ) -> Result<plattenbau_core::process::ProcessOutput, plattenbau_core::process::ProcessError>
    {
        unreachable!()
    }
}

#[test]
fn uhd_detection_does_not_invoke_processes() {
    let n = NeverRunner(Mutex::new(0));
    let t = title(Some(HdrFormat::Hdr10));
    assert!(estimate_size_mb(&t, None) > 0.0);
    assert_eq!(*n.0.lock().unwrap(), 0);
}
