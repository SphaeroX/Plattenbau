mod common;

use std::fs;
use std::path::Path;

use plattenbau_core::process::{
    CancelToken, CommandSpec, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{SourceError, SourceKind, analyze_source, detect_source};

/// Analyzed Blu-ray sources never probe, so the runner can simply panic.
struct NoProbe;

impl ProcessRunner for NoProbe {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        _: Box<dyn FnMut(&str) + Send + 'static>,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

/// Echoes the playlist's own duration and chapters, like ffprobe would.
struct EchoProbe;

impl ProcessRunner for EchoProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let playlist: u32 = args
            .windows(2)
            .find(|w| w[0] == "-playlist")
            .and_then(|w| w[1].parse().ok())
            .unwrap_or(0);
        let root = args
            .iter()
            .find_map(|a| a.strip_prefix("bluray:"))
            .map(std::path::PathBuf::from)
            .unwrap();
        if root.is_file() {
            // An image has no playlist files to echo: FFmpeg lists its
            // playlists first, then each one is probed.
            if !args.iter().any(|a| a == "-playlist") {
                return Ok(ProcessOutput {
                    exit_code: Some(1),
                    stderr: "[bluray @ 1] playlist 00800.mpls (0:05:00)\n".into(),
                    ..Default::default()
                });
            }
            return Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: serde_json::json!({
                    "streams": [],
                    "format": {"duration": "300.0"},
                    "chapters": []
                })
                .to_string(),
                ..Default::default()
            });
        }
        let bytes = fs::read(
            root.join("BDMV/PLAYLIST")
                .join(format!("{playlist:05}.mpls")),
        )
        .unwrap();
        let mpls = plattenbau_core::bluray::mpls::parse_mpls(&bytes).unwrap();
        let duration = mpls.duration_secs();
        let starts: Vec<f64> = mpls.chapter_secs().collect();
        let chapters: Vec<serde_json::Value> = starts
            .iter()
            .enumerate()
            .map(|(i, s)| {
                serde_json::json!({
                    "id": i,
                    "start_time": format!("{s:.6}"),
                    "end_time": format!("{:.6}", starts.get(i + 1).copied().unwrap_or(duration))
                })
            })
            .collect();
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: serde_json::json!({
                "streams": [],
                "format": {"duration": format!("{duration:.6}")},
                "chapters": chapters
            })
            .to_string(),
            ..Default::default()
        })
    }

    fn spawn(
        &self,
        _: &CommandSpec,
        _: Box<dyn FnMut(&str) + Send + 'static>,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

#[test]
fn analyzing_a_bluray_folder_names_aacs_and_bdplus() {
    let d = common::fake_bluray_dir("bd-analyze-aacs", true);
    fs::create_dir_all(d.join("BDSVM")).unwrap();
    fs::write(d.join("BDSVM/00000.svm"), b"vm").unwrap();
    let a = analyze_source(
        &NoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.kind, "bluray");
    assert!(a.titles.is_empty());
    assert!(
        a.warnings.iter().any(|w| w.contains("AACS")),
        "{:?}",
        a.warnings
    );
    assert!(
        a.warnings.iter().any(|w| w.contains("BD+")),
        "{:?}",
        a.warnings
    );
}

#[test]
fn disc_info_reports_the_mkb_version() {
    let d = common::fake_bluray_dir("bd-mkb-version", true);
    let a = analyze_source(
        &NoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.mkb_version, Some(0x30));
}

#[test]
fn playlists_become_titles_with_duration_and_chapters() {
    let d = common::fake_bluray_with_playlists(
        "bd-playlists",
        &[
            ("00800.mpls", common::mpls_blob(300, &[0, 120, 240])),
            ("00001.mpls", common::mpls_blob(45, &[])),
        ],
    );
    let mut progress = Vec::new();
    let a = analyze_source(
        &EchoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |done, total| progress.push((done, total)),
        &CancelToken::new(),
    )
    .unwrap();
    let numbers: Vec<u32> = a.titles.iter().map(|t| t.number).collect();
    assert_eq!(numbers, vec![1, 800], "sorted by playlist number");
    assert!((a.titles[1].duration_secs - 300.0).abs() < 1e-6);
    assert_eq!(a.titles[1].chapters.len(), 3);
    assert_eq!(a.titles[1].chapters[1].start_secs, 120.0);
    assert_eq!(a.titles[1].chapters[1].end_secs, 240.0);
    assert_eq!(a.titles[1].bluray.as_ref().unwrap().playlist, 800);
    assert_eq!(progress.last(), Some(&(2, 2)));
    let input = &a.titles[1].input;
    assert_eq!(
        input,
        &plattenbau_core::source::TitleInput::BlurayTitle {
            path: d.clone(),
            playlist: 800
        }
    );
}

#[test]
fn short_playlists_start_deselected() {
    let d = common::fake_bluray_with_playlists(
        "bd-short",
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("00002.mpls", common::mpls_blob(20, &[])),
        ],
    );
    let a = analyze_source(
        &EchoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert!(!a.titles[0].selected, "short playlist starts deselected");
    assert!(a.titles[1].selected);
}

#[test]
fn broken_playlist_warns_and_stays_unreadable() {
    let d = common::fake_bluray_with_playlists(
        "bd-broken-playlist",
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("00801.mpls", b"nope".to_vec()),
        ],
    );
    let a = analyze_source(
        &EchoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.titles.len(), 1);
    assert_eq!(a.unreadable.len(), 1);
    assert_eq!(a.unreadable[0].number, 801);
    assert!(!a.warnings.is_empty());
}

#[test]
fn playlist_folder_without_files_is_unsupported() {
    let d = common::fake_bluray_with_playlists("bd-empty-playlist", &[]);
    assert!(matches!(
        analyze_source(
            &EchoProbe,
            Path::new("ffprobe"),
            &d,
            &mut |_, _| {},
            &CancelToken::new()
        )
        .unwrap_err(),
        SourceError::Unsupported(_)
    ));
}

#[test]
fn non_numeric_playlist_files_are_ignored() {
    let d = common::fake_bluray_with_playlists(
        "bd-odd-file",
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("readme.txt", b"x".to_vec()),
        ],
    );
    let a = analyze_source(
        &EchoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.titles.len(), 1);
    assert!(a.unreadable.is_empty());
}

#[test]
fn equal_playlists_get_a_suspected_pick_and_warning() {
    let d = common::fake_bluray_with_playlists(
        "bd-screenpass",
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("00801.mpls", common::mpls_blob(300, &[])),
            ("00802.mpls", common::mpls_blob(300, &[])),
            ("00803.mpls", common::mpls_blob(300, &[])),
            ("00804.mpls", common::mpls_blob(300, &[])),
        ],
    );
    let a = analyze_source(
        &EchoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let report = a.obfuscation.as_ref().expect("report");
    assert_eq!(report.group_size, 5);
    assert_eq!(
        report.source,
        plattenbau_core::bluray::obfuscation::ObfuscationSource::Heuristic
    );
    assert!(report.warning.as_deref().unwrap().contains("prüfen"));
    let selected: Vec<u32> = a
        .titles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.number)
        .collect();
    assert_eq!(selected, vec![report.playlist]);
    assert_eq!(
        a.titles
            .iter()
            .filter(
                |t| t.obfuscation == Some(plattenbau_core::source::ObfuscationVerdict::Alternative)
            )
            .count(),
        4
    );
}

#[test]
fn disc_inf_confirms_the_playlist() {
    let d = common::fake_bluray_with_playlists(
        "bd-screenpass-discinf",
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("00801.mpls", common::mpls_blob(300, &[])),
            ("00802.mpls", common::mpls_blob(300, &[])),
            ("00803.mpls", common::mpls_blob(300, &[])),
            ("00804.mpls", common::mpls_blob(300, &[])),
        ],
    );
    fs::write(d.join("disc.inf"), b"[disc]\nplaylists=00803\n").unwrap();
    let overrides = common::scratch_dir("bd-screenpass-overrides").join("playlists.json");
    let a = plattenbau_core::source::analyze_source_options(
        &EchoProbe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
        &Default::default(),
        &plattenbau_core::source::AnalyzeOptions {
            overrides_path: Some(overrides),
            ..Default::default()
        },
    )
    .unwrap();
    let report = a.obfuscation.as_ref().expect("report");
    assert_eq!(report.playlist, 803);
    assert_eq!(
        report.source,
        plattenbau_core::bluray::obfuscation::ObfuscationSource::DiscInf
    );
    assert!(report.warning.is_none());
    assert_eq!(
        a.titles
            .iter()
            .find(|t| t.number == 803)
            .unwrap()
            .obfuscation,
        Some(plattenbau_core::source::ObfuscationVerdict::Confirmed)
    );
}

#[test]
fn analyzing_a_bluray_iso_does_not_inspect_a_file_as_folder() {
    let iso = common::write_iso_blob("bd-analyze-iso", &[b"BDMV"]);
    let a = analyze_source(
        &EchoProbe,
        Path::new("ffprobe"),
        &iso,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.kind, "bluray");
    assert_eq!(a.name, "image");
    assert!(
        a.warnings.iter().any(|w| w.contains("ISO")),
        "{:?}",
        a.warnings
    );
    let numbers: Vec<u32> = a.titles.iter().map(|t| t.number).collect();
    assert_eq!(numbers, vec![800], "playlists of an image are listed");
}

#[test]
fn detects_bluray_folder() {
    let d = common::scratch_dir("bd-detect-folder");
    fs::create_dir_all(d.join("BDMV")).unwrap();
    fs::write(d.join("BDMV/index.bdmv"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::BlurayFolder { root: d.clone() }
    );
}

#[test]
fn selecting_bdmv_directly_uses_parent_as_root() {
    let d = common::scratch_dir("bd-detect-bdmv");
    let bdmv = d.join("BDMV");
    fs::create_dir_all(&bdmv).unwrap();
    fs::write(bdmv.join("index.bdmv"), b"x").unwrap();
    assert_eq!(
        detect_source(&bdmv).unwrap(),
        SourceKind::BlurayFolder { root: d.clone() }
    );
}

#[test]
fn playlist_folder_without_index_still_counts() {
    let d = common::scratch_dir("bd-detect-playlist");
    fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::BlurayFolder { root: d.clone() }
    );
}

#[test]
fn bluray_iso_marker_is_detected() {
    let d = common::scratch_dir("bd-detect-iso");
    let iso = d.join("FILM.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[100..108].copy_from_slice(b"BDMV\x00\x00\x00\x00");
    fs::write(&iso, bytes).unwrap();
    assert_eq!(
        detect_source(&iso).unwrap(),
        SourceKind::BlurayIso { path: iso }
    );
}

#[test]
fn dvd_marker_wins_on_mixed_iso() {
    let d = common::scratch_dir("bd-detect-mixed");
    let iso = d.join("MIXED.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[100..108].copy_from_slice(b"VIDEO_TS");
    bytes[2000..2004].copy_from_slice(b"BDMV");
    fs::write(&iso, bytes).unwrap();
    assert_eq!(
        detect_source(&iso).unwrap(),
        SourceKind::DvdIso { path: iso }
    );
}

#[test]
fn dvd_iso_marker_is_detected() {
    let d = common::scratch_dir("bd-detect-dvd-iso");
    let iso = d.join("DVD.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[512..520].copy_from_slice(b"VIDEO_TS");
    fs::write(&iso, bytes).unwrap();
    assert_eq!(
        detect_source(&iso).unwrap(),
        SourceKind::DvdIso { path: iso }
    );
}

#[test]
fn iso_without_marker_is_unsupported() {
    let d = common::scratch_dir("bd-detect-empty-iso");
    let iso = d.join("EMPTY.iso");
    fs::write(&iso, vec![0u8; 4096]).unwrap();
    assert!(matches!(
        detect_source(&iso).unwrap_err(),
        SourceError::Unsupported(_)
    ));
}

#[test]
fn tiny_iso_does_not_panic() {
    let d = common::scratch_dir("bd-detect-tiny-iso");
    let iso = d.join("TINY.iso");
    fs::write(&iso, b"x").unwrap();
    assert!(matches!(
        detect_source(&iso).unwrap_err(),
        SourceError::Unsupported(_)
    ));
}

#[test]
fn case_insensitive_bluray_paths() {
    let d = common::scratch_dir("bd-detect-case");
    fs::create_dir_all(d.join("bdmv/playlist")).unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::BlurayFolder { root: d.clone() }
    );
}
