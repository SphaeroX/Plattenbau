mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::dvd::{CssMethod, has_css_support};
use plattenbau_core::encode::{self, Codec, Container, Deinterlace, EncoderChoice, Quality};
use plattenbau_core::export::{ExportJob, remux_command, stage_command};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{Title, TitleInput, analyze_source};

const DVD_JSON: &str = include_str!("fixtures/ffprobe/dvd_title.json");
const PROTECTED: &str = "libdvdread: Encrypted DVD support unavailable.\n\
libdvdcss error: failed to read disc key\n";

fn env_of(spec: &CommandSpec, key: &str) -> Option<String> {
    spec.env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.to_string_lossy().into_owned())
}

/// Fake probe that only decrypts when the expected `DVDCSS_METHOD` is set.
struct CssProbe {
    /// Title numbers that always fail, even with a fallback method.
    broken: Vec<u32>,
    durations: Vec<f64>,
    calls: Mutex<Vec<(Vec<String>, Option<String>)>>,
}

impl CssProbe {
    fn new(broken: Vec<u32>, durations: Vec<f64>) -> Self {
        Self {
            broken,
            durations,
            calls: Mutex::new(Vec::new()),
        }
    }

    fn title_of(args: &[String]) -> u32 {
        args.windows(2)
            .find(|w| w[0] == "-title")
            .map(|w| w[1].parse().unwrap())
            .unwrap_or(0)
    }
}

impl ProcessRunner for CssProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let method = env_of(spec, "DVDCSS_METHOD");
        self.calls
            .lock()
            .unwrap()
            .push((args.clone(), method.clone()));
        let t = Self::title_of(&args);
        if t == 0 || t as usize > self.durations.len() {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "ffprobe: No such title".into(),
                ..Default::default()
            });
        }
        if self.broken.contains(&t) || method.as_deref() != Some("title") {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: PROTECTED.into(),
                ..Default::default()
            });
        }
        let json = DVD_JSON.replace(
            "2688.480000",
            &format!("{:.6}", self.durations[t as usize - 1]),
        );
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: json,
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

fn dvd_folder(name: &str, titles: u8) -> PathBuf {
    let d = common::scratch_dir(name);
    let disc = d.join("DISC");
    std::fs::create_dir_all(disc.join("VIDEO_TS")).unwrap();
    let mut ifo = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    ifo[2049] = titles;
    std::fs::write(disc.join("VIDEO_TS/VIDEO_TS.IFO"), ifo).unwrap();
    disc
}

#[test]
fn protected_title_is_retried_with_libdvdcss_fallback_methods() {
    let d = common::scratch_dir("css-retry");
    let iso = d.join("DISC.iso");
    std::fs::write(&iso, b"x").unwrap();
    let runner = CssProbe::new(vec![], vec![100.0]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &iso,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.titles.len(), 1);
    assert_eq!(a.titles[0].css_method, Some(CssMethod::Title));
    let calls = runner.calls.lock().unwrap();
    // The trailing `None` is the probe of title 2 that discovers the end of the ISO.
    let methods: Vec<Option<String>> = calls.iter().take(3).map(|(_, m)| m.clone()).collect();
    assert_eq!(
        methods,
        vec![None, Some("key".into()), Some("title".into())],
        "default, then key, then title"
    );
}

#[test]
fn a_single_broken_title_does_not_abort_the_whole_analysis() {
    let disc = dvd_folder("css-partial", 3);
    let runner = CssProbe::new(vec![2], vec![100.0, 200.0, 300.0]);
    let mut progress = vec![];
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |done, total| progress.push((done, total)),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        a.titles.iter().map(|t| t.number).collect::<Vec<_>>(),
        vec![1, 3]
    );
    assert!(
        a.warnings.iter().any(|w| w.contains("Titel 2")),
        "{:?}",
        a.warnings
    );
    assert_eq!(progress.last(), Some(&(3, 3)));
}

#[test]
fn a_fully_unreadable_protected_disc_reports_copy_protection() {
    let disc = dvd_folder("css-all-broken", 1);
    let runner = CssProbe::new(vec![1], vec![100.0]);
    let err = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("kopiergeschützt"), "{msg}");
    assert!(msg.contains("Entschlüsselung"), "{msg}");
}

fn dvd_title() -> Title {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 100.0;
    t.css_method = Some(CssMethod::Title);
    t
}

#[test]
fn export_and_staging_keep_the_css_method() {
    let job = ExportJob {
        title: dvd_title(),
        output: PathBuf::from("out.mkv"),
        range: None,
    };
    let remux = remux_command(Path::new("ffmpeg"), &job.title, &job.output, None);
    assert_eq!(env_of(&remux, "DVDCSS_METHOD").as_deref(), Some("title"));
    let stage = stage_command(Path::new("ffmpeg"), &job.title, &job.output, None);
    assert_eq!(env_of(&stage, "DVDCSS_METHOD").as_deref(), Some("title"));
    let profile = encode::OutputProfile {
        codec: Codec::H265,
        container: Container::Mkv,
        quality: Quality::Medium,
        encoder: EncoderChoice::Cpu,
        deinterlace: Deinterlace::Auto,
        burn_forced: false,
    };
    let enc = encode::encode_command(
        Path::new("ffmpeg"),
        &job.title,
        &job.output,
        None,
        &profile,
        "libx265",
    );
    assert_eq!(env_of(&enc, "DVDCSS_METHOD").as_deref(), Some("title"));
}

#[test]
fn css_support_is_detected_from_binary_marker_and_neighbouring_dll() {
    let d = common::scratch_dir("css-detect");
    let static_ffmpeg = d.join("ffmpeg-static.exe");
    let filler = vec![b'x'; 3 * 1024 * 1024];
    let mut bytes = filler.clone();
    bytes.extend_from_slice(b"...DVDCSS_METHOD...");
    std::fs::write(&static_ffmpeg, bytes).unwrap();
    assert!(has_css_support(&static_ffmpeg));

    let plain = d.join("plain").join("ffmpeg.exe");
    std::fs::create_dir_all(plain.parent().unwrap()).unwrap();
    std::fs::write(&plain, b"nothing here").unwrap();
    assert!(!has_css_support(&plain));
    std::fs::write(plain.parent().unwrap().join("libdvdcss-2.dll"), b"dll").unwrap();
    assert!(has_css_support(&plain));
}
