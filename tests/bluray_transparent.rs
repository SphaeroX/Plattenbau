//! Transparent reading through a running background decrypter.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::bluray::decrypter::{Decrypter, DecrypterKind};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{
    AnalyzeOptions, BlurayProtectionReason, FlagRules, SourceAnalysis, SourceError, TitleInput,
    analyze_source_options,
};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");

/// Fails every `bluray:` probe, but reads `.m2ts` files transparently.
struct Transparent {
    /// Segment file names that cannot be read.
    broken: Vec<String>,
    bluray_calls: Mutex<u32>,
}

impl Transparent {
    fn new(broken: &[&str]) -> Self {
        Self {
            broken: broken.iter().map(|s| s.to_string()).collect(),
            bluray_calls: Mutex::new(0),
        }
    }
}

impl ProcessRunner for Transparent {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let input = args.last().cloned().unwrap_or_default();
        if input.starts_with("bluray:") {
            *self.bluray_calls.lock().unwrap() += 1;
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "libaacs: no valid AACS key found".into(),
                ..Default::default()
            });
        }
        if input.contains("concat:") || input.ends_with(".m2ts") {
            let broken = self.broken.iter().any(|b| input.contains(b.as_str()));
            if broken {
                return Ok(ProcessOutput {
                    exit_code: Some(1),
                    stderr: "Invalid data".into(),
                    ..Default::default()
                });
            }
            return Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: MKV_JSON.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: MKV_JSON.into(),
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

/// A Blu-ray with a playlist, a stream segment and a KEYDB without this disc.
fn disc(name: &str, segments: &[&str]) -> (PathBuf, PathBuf) {
    let root = common::scratch_dir(name);
    std::fs::create_dir_all(root.join("BDMV/PLAYLIST")).unwrap();
    std::fs::create_dir_all(root.join("BDMV/STREAM")).unwrap();
    std::fs::create_dir_all(root.join("AACS")).unwrap();
    std::fs::write(
        root.join("BDMV/PLAYLIST/00800.mpls"),
        common::mpls_blob(600, &[0, 300]),
    )
    .unwrap();
    std::fs::write(root.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    for s in segments {
        std::fs::write(root.join("BDMV/STREAM").join(s), b"m2ts").unwrap();
    }
    let keys = root.join("KEYDB.cfg");
    std::fs::write(
        &keys,
        "0x0000000000000000000000000000000000000001 = Other | D | 2024-01-01 | M | 0xab | I | 0xab | V | 0xab | V | 1-0xab ; MKBv68\n",
    )
    .unwrap();
    let ff = common::scratch_dir(&format!("{name}-ff"));
    std::fs::write(ff.join("libaacs.dll"), b"x").unwrap();
    std::fs::write(ff.join("ffprobe.exe"), b"x").unwrap();
    (root, ff.join("ffprobe.exe"))
}

fn decrypter() -> Vec<Decrypter> {
    vec![Decrypter {
        kind: DecrypterKind::Xreveal,
        process: "Xreveal.exe".into(),
    }]
}

fn analyze(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    root: &Path,
    options: AnalyzeOptions,
) -> Result<SourceAnalysis, SourceError> {
    analyze_source_options(
        runner,
        ffprobe,
        root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
}

fn options(root: &Path, decrypters: Vec<Decrypter>) -> AnalyzeOptions {
    AnalyzeOptions {
        keydb: Some(root.join("KEYDB.cfg")),
        decrypters,
        ..Default::default()
    }
}

#[test]
fn reads_segments_when_a_decrypter_is_running() {
    let (root, ff) = disc("transparent-ok", &["00001.m2ts"]);
    let runner = Transparent::new(&[]);
    let a = analyze(&runner, &ff, &root, options(&root, decrypter())).unwrap();
    assert_eq!(a.titles.len(), 1);
    assert!(a.titles[0].transparent);
    assert!(matches!(
        a.titles[0].input,
        TitleInput::BluraySegments { .. }
    ));
    assert!(a.titles[0].chapters.is_empty());
    assert!(a.warnings.iter().any(|w| w.contains("Transparent")));
    assert!(a.warnings.iter().any(|w| w.contains("Kapitel")));
    assert!(!a.needs_key);
    assert!(a.unreadable.is_empty());
}

#[test]
fn without_decrypter_the_normal_error_stays() {
    let (root, ff) = disc("transparent-none", &["00001.m2ts"]);
    let runner = Transparent::new(&[]);
    let err = analyze(&runner, &ff, &root, options(&root, Vec::new())).unwrap_err();
    assert!(matches!(
        err,
        SourceError::BlurayProtected {
            reason: BlurayProtectionReason::MissingKey,
            ..
        }
    ));
}

#[test]
fn unreadable_first_segment_discards_the_fallback() {
    let (root, ff) = disc("transparent-broken", &["00001.m2ts"]);
    let runner = Transparent::new(&["00001.m2ts"]);
    let err = analyze(&runner, &ff, &root, options(&root, decrypter())).unwrap_err();
    assert!(matches!(
        err,
        SourceError::BlurayProtected {
            reason: BlurayProtectionReason::MissingKey,
            ..
        }
    ));
}

#[test]
fn missing_segment_keeps_only_complete_titles() {
    let root = common::scratch_dir("transparent-missing");
    std::fs::create_dir_all(root.join("BDMV/PLAYLIST")).unwrap();
    std::fs::create_dir_all(root.join("BDMV/STREAM")).unwrap();
    std::fs::create_dir_all(root.join("AACS")).unwrap();
    std::fs::write(
        root.join("BDMV/PLAYLIST/00800.mpls"),
        common::mpls_blob(600, &[]),
    )
    .unwrap();
    std::fs::write(root.join("BDMV/PLAYLIST/00801.mpls"), b"kaputt").unwrap();
    std::fs::write(root.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    std::fs::write(root.join("BDMV/STREAM/00001.m2ts"), b"m2ts").unwrap();
    let keys = root.join("KEYDB.cfg");
    std::fs::write(&keys, "").unwrap();
    let ff = common::scratch_dir("transparent-missing-ff");
    std::fs::write(ff.join("libaacs.dll"), b"x").unwrap();

    let runner = Transparent::new(&[]);
    // Second playlist is unreadable at MPLS level; the first stays readable.
    let a = analyze(
        &runner,
        &ff.join("ffprobe.exe"),
        &root,
        options(&root, decrypter()),
    )
    .unwrap();
    assert_eq!(a.titles.len(), 1);
    assert_eq!(a.unreadable.len(), 1);
}

#[test]
fn concat_arguments_join_segments_with_pipes() {
    let input = TitleInput::BluraySegments {
        files: vec![PathBuf::from("a.m2ts"), PathBuf::from("b.m2ts")],
    };
    let args = input.input_args(true);
    let text: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        text,
        vec!["-i".to_string(), "concat:a.m2ts|b.m2ts".to_string()]
    );
}

#[test]
fn pipe_in_a_file_name_switches_to_a_list_file() {
    let dir = common::scratch_dir("transparent-pipe");
    let a = dir.join("a|b.m2ts");
    let b = dir.join("c.m2ts");
    let input = TitleInput::BluraySegments {
        files: vec![a, b.clone()],
    };
    let args = input.input_args(true);
    let text: Vec<String> = args
        .iter()
        .map(|x| x.to_string_lossy().into_owned())
        .collect();
    let list_pos = text.iter().position(|x| x == "-i").unwrap();
    assert_eq!(
        &text[list_pos - 4..list_pos],
        ["-f", "concat", "-safe", "0"]
    );
    assert_eq!(
        text[list_pos + 1],
        *b.parent()
            .unwrap()
            .join("plattenbau.concat.txt")
            .to_string_lossy()
    );
    let list = std::fs::read_to_string(std::path::Path::new(&text[list_pos + 1])).unwrap();
    assert!(list.contains("a|b.m2ts"));
    assert!(list.contains("c.m2ts"));
}

#[test]
fn segments_survive_a_queue_roundtrip() {
    let input = TitleInput::BluraySegments {
        files: vec![PathBuf::from("a.m2ts")],
    };
    let json = serde_json::to_string(&input).unwrap();
    assert_eq!(serde_json::from_str::<TitleInput>(&json).unwrap(), input);
}
