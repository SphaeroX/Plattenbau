//! DVD structural protection (ARccOS, PuppetLock, RipGuard): the last probe
//! attempt reads fault-tolerantly, the title is marked as risky and exports keep
//! the same tolerances. Single scratches stay ordinary read errors.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::encode::{self, Codec, Container, Deinterlace, EncoderChoice, Quality};
use plattenbau_core::export::{ExportJob, remux_command, stage_command};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{Title, TitleInput, analyze_source};

const DVD_JSON: &str = include_str!("fixtures/ffprobe/dvd_title.json");
/// Encryption noise plus structural markers: both classes are present.
const PROTECTED_AND_STRUCTURAL: &str =
    "libdvdcss error: failed to read disc key\nmd5 mismatch at sector 4096\n";
const STRUCTURAL: &str = "libdvdread: Arccos protection found\nbad sector at 4096\n\
sector read error 4097\n";

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

struct StructuralProbe {
    /// Titles that succeed only with the fault-tolerant attempt.
    structural: Vec<u32>,
    /// Titles that fail even fault-tolerantly.
    broken: Vec<u32>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl StructuralProbe {
    fn new(structural: Vec<u32>, broken: Vec<u32>) -> Self {
        Self {
            structural,
            broken,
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

impl ProcessRunner for StructuralProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(args.clone());
        let t = Self::title_of(&args);
        if t == 0 {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "ffprobe: No such title".into(),
                ..Default::default()
            });
        }
        let tolerant = has_flag(&args, "-err_detect") && has_flag(&args, "-fflags");
        if self.broken.contains(&t) {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: STRUCTURAL.into(),
                ..Default::default()
            });
        }
        if self.structural.contains(&t) && !tolerant {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: PROTECTED_AND_STRUCTURAL.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: DVD_JSON.into(),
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
fn fault_tolerant_attempt_comes_after_all_css_methods() {
    let disc = dvd_folder("structural-retry", 1);
    let runner = StructuralProbe::new(vec![1], vec![]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.titles.len(), 1);
    let calls = runner.calls.lock().unwrap();
    assert_eq!(calls.len(), 4, "default, key, title and fault tolerant");
    let last = &calls[3];
    // Both tolerances must stand before the input (FFmpeg wants them as input options).
    let err = last.iter().position(|a| a == "-err_detect").unwrap();
    let flags = last.iter().position(|a| a == "-fflags").unwrap();
    let title = last.iter().position(|a| a == "-title").unwrap();
    assert!(err < title && flags < title, "{last:?}");
    assert_eq!(last[err + 1], "ignore_err");
    assert_eq!(last[flags + 1], "+discardcorrupt");
}

#[test]
fn successful_fault_tolerant_title_carries_risk_and_warning() {
    let disc = dvd_folder("structural-risk", 2);
    let runner = StructuralProbe::new(vec![1], vec![]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert!(a.structural_protection);
    assert!(a.titles[0].structural_risk);
    assert!(!a.titles[1].structural_risk);
    assert!(
        a.warnings.iter().any(|w| w.contains("Strukturschutz")),
        "{:?}",
        a.warnings
    );
    let json = serde_json::to_value(&a).unwrap();
    assert_eq!(json["structuralProtection"], true);
    assert_eq!(json["titles"][0]["structuralRisk"], true);
}

#[test]
fn a_title_that_stays_broken_is_unreadable_with_a_structural_reason() {
    let disc = dvd_folder("structural-broken", 2);
    let runner = StructuralProbe::new(vec![], vec![1]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        a.titles.iter().map(|t| t.number).collect::<Vec<_>>(),
        vec![2]
    );
    assert!(a.structural_protection);
    let reason = &a.unreadable[0].reason;
    assert!(reason.contains("Strukturschutz"), "{reason}");
    assert!(reason.contains("Lücken"), "{reason}");
}

#[test]
fn a_fully_unreadable_protected_disc_reports_the_structural_protection() {
    let disc = dvd_folder("structural-all-broken", 1);
    let runner = StructuralProbe::new(vec![], vec![1]);
    let err = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("Strukturschutz"), "{err}");
}

fn title(risk: bool) -> Title {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 100.0;
    t.structural_risk = risk;
    t
}

fn position(args: &[std::ffi::OsString], needle: &str) -> Option<usize> {
    args.iter().position(|a| a.to_string_lossy() == needle)
}

#[test]
fn exports_use_the_tolerances_only_for_risky_titles() {
    let out = PathBuf::from("out.mkv");
    let risky = title(true);
    let clean = title(false);
    for cmd in [
        remux_command(Path::new("ffmpeg"), &risky, &out, None),
        stage_command(Path::new("ffmpeg"), &risky, &out, None),
        encode::encode_command(
            Path::new("ffmpeg"),
            &risky,
            &out,
            None,
            &encode::OutputProfile {
                codec: Codec::H265,
                container: Container::Mkv,
                quality: Quality::Medium,
                encoder: EncoderChoice::Cpu,
                deinterlace: Deinterlace::Auto,
                burn_forced: false,
            },
            "libx265",
        ),
    ] {
        let err = position(&cmd.args, "-err_detect").expect("tolerance missing");
        let flags = position(&cmd.args, "-fflags").expect("tolerance missing");
        let i = position(&cmd.args, "-i").expect("-i missing");
        assert!(err < i && flags < i, "{:?}", cmd.args);
    }

    let plain = remux_command(Path::new("ffmpeg"), &clean, &out, None);
    assert!(position(&plain.args, "-err_detect").is_none());
    assert!(position(&plain.args, "-fflags").is_none());
}

#[test]
fn a_seek_keeps_the_tolerances_before_the_seek() {
    let risky = title(true);
    let job = ExportJob {
        title: risky,
        output: PathBuf::from("out.mkv"),
        range: Some((10.0, 20.0)),
    };
    let cmd = remux_command(Path::new("ffmpeg"), &job.title, &job.output, job.range);
    let err = position(&cmd.args, "-err_detect").expect("tolerance missing");
    let ss = position(&cmd.args, "-ss").expect("-ss missing");
    let i = position(&cmd.args, "-i").expect("-i missing");
    assert!(err < ss && ss < i, "{:?}", cmd.args);
}
