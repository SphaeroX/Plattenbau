//! 3D Blu-ray (MVC) detection (Task_47): sub-path headers, index.bdmv flags,
//! SSIF directory and the single analysis warning.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::udf::UdfBuilder;
use plattenbau_core::bluray::mpls::{SUB_PATH_SS_VIDEO, parse_mpls};
use plattenbau_core::bluray::{self, index_info, index_info_bytes};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{FlagRules, analyze_source_options};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");
const WARNING: &str = "3D-Blu-ray (MVC) erkannt: archiviert wird nur die Basis-View (2D).";
const LISTING: &str = "\
[bluray @ 000002820b918740] 1 usable playlists:
[bluray @ 000002820b918740] playlist 00000.mpls (0:10:00)
[bluray @ 000002820b918740] selected 00000.mpls
";

fn item() -> common::MplsItem {
    common::MplsItem::new("00001", 600 * 45_000, 660 * 45_000)
}

fn mpls_with(kinds: &[u8]) -> Vec<u8> {
    common::mpls_bytes_with_subpaths(&[item()], &[], kinds)
}

fn folder(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    std::fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    std::fs::write(
        d.join("BDMV/PLAYLIST/00000.mpls"),
        common::mpls_blob(600, &[]),
    )
    .unwrap();
    d
}

fn index_blob(version: &[u8; 4], flags: u8) -> Vec<u8> {
    let mut v = vec![0u8; 64];
    v[..4].copy_from_slice(b"INDX");
    v[4..8].copy_from_slice(version);
    v[40..44].copy_from_slice(&34u32.to_be_bytes());
    v[44] = flags;
    v
}

#[test]
fn sub_path_type_8_marks_a_3d_playlist() {
    let m = parse_mpls(&mpls_with(&[SUB_PATH_SS_VIDEO])).unwrap();
    assert!(m.is_3d());
    assert_eq!(m.sub_paths.len(), 1);
    assert_eq!(m.sub_paths[0].kind, 8);
    assert!(!m.sub_paths[0].is_repeat);
    assert_eq!(m.sub_paths[0].sub_play_item_count, 0);
    for kinds in [&[1u8][..], &[2, 5][..]] {
        assert!(!parse_mpls(&mpls_with(kinds)).unwrap().is_3d(), "{kinds:?}");
    }
    // Existing fixtures without sub-paths stay 2D.
    let m = parse_mpls(&common::mpls_blob(600, &[0])).unwrap();
    assert!(m.sub_paths.is_empty() && !m.is_3d());
}

/// Echte Playlists haben mehrere Sub-Paths; der Typ-8-Pfad muss auch an
/// späterer Stelle erkannt werden.
#[test]
fn sub_path_type_8_after_other_sub_paths_is_found() {
    let m = parse_mpls(&mpls_with(&[1, 2, SUB_PATH_SS_VIDEO])).unwrap();
    assert_eq!(
        m.sub_paths.iter().map(|p| p.kind).collect::<Vec<_>>(),
        vec![1, 2, 8]
    );
    assert!(m.is_3d());
}

#[test]
fn a_broken_sub_path_length_only_loses_the_table() {
    let mut bytes = mpls_with(&[8]);
    let plen = u32::from_be_bytes([bytes[58], bytes[59], bytes[60], bytes[61]]) as usize;
    let record = 62 + plen - 10;
    bytes[record..record + 4].copy_from_slice(&0u32.to_be_bytes());
    let m = parse_mpls(&bytes).expect("playlist still parses");
    assert_eq!(m.playitems.len(), 1);
    // The header was readable before the bad length stopped the walk.
    assert_eq!(m.sub_paths.len(), 1);

    // A cut record is skipped without panicking.
    let mut bytes = mpls_with(&[8]);
    let plen = u32::from_be_bytes([bytes[58], bytes[59], bytes[60], bytes[61]]) as usize;
    let record = 62 + plen - 10;
    bytes[record..record + 4].copy_from_slice(&200u32.to_be_bytes());
    let m = parse_mpls(&bytes).expect("playlist still parses");
    assert_eq!(m.sub_paths.len(), 1);
}

#[test]
fn index_bdmv_carries_the_3d_flags() {
    let i = index_info_bytes(&index_blob(b"0200", 0x20)).unwrap();
    assert_eq!(i.version, "0200");
    assert!(i.content_exists_3d);
    assert_eq!(i.initial_output_mode, Some(false));
    let i = index_info_bytes(&index_blob(b"0200", 0x60)).unwrap();
    assert!(i.content_exists_3d && i.initial_output_mode == Some(true));
    let i = index_info_bytes(&index_blob(b"0200", 0x00)).unwrap();
    assert!(!i.content_exists_3d && i.initial_output_mode == Some(false));
    // Broken input.
    assert!(index_info_bytes(&index_blob(b"0200", 0x20)[..47]).is_none());
    let mut bad = index_blob(b"0200", 0x20);
    bad[..4].copy_from_slice(b"INDY");
    assert!(index_info_bytes(&bad).is_none());
    let mut short_app = index_blob(b"0200", 0x20);
    short_app[40..44].copy_from_slice(&33u32.to_be_bytes());
    assert!(index_info_bytes(&short_app).is_none());
    let mut non_text = index_blob(b"0200", 0x20);
    non_text[4] = 0x01;
    assert!(index_info_bytes(&non_text).is_none());

    let d = folder("3d-index");
    std::fs::write(d.join("BDMV/index.bdmv"), index_blob(b"0200", 0x20)).unwrap();
    assert!(index_info(&d).unwrap().content_exists_3d);
    assert!(bluray::inspect(&d).is_3d);
}

#[test]
fn inspect_reports_3d_from_each_signal_and_not_on_2d_discs() {
    let d = folder("3d-plain");
    assert!(!bluray::inspect(&d).is_3d);

    let d = folder("3d-ssif");
    std::fs::create_dir_all(d.join("BDMV/STREAM/SSIF")).unwrap();
    std::fs::write(d.join("BDMV/STREAM/SSIF/00001.smap"), b"x").unwrap();
    assert!(bluray::inspect(&d).is_3d);

    let d = folder("3d-mpls");
    std::fs::write(d.join("BDMV/PLAYLIST/00000.mpls"), mpls_with(&[8])).unwrap();
    assert!(bluray::inspect(&d).is_3d);
}

struct Runner {
    calls: Mutex<Vec<Vec<String>>>,
}

impl Runner {
    fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ProcessRunner for Runner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(args.clone());
        if spec.program.to_string_lossy().contains("ffprobe") {
            return Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: MKV_JSON.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(1),
            stderr: LISTING.into(),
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

fn analyze(runner: &dyn ProcessRunner, root: &Path) -> plattenbau_core::source::SourceAnalysis {
    analyze_source_options(
        runner,
        Path::new("ffprobe"),
        root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &Default::default(),
    )
    .unwrap()
}

#[test]
fn the_3d_warning_appears_once_and_only_for_3d() {
    let d = folder("3d-warn");
    std::fs::write(d.join("BDMV/PLAYLIST/00000.mpls"), mpls_with(&[8])).unwrap();
    let a = analyze(&Runner::new(), &d);
    assert!(a.three_d);
    assert_eq!(
        a.warnings.iter().filter(|w| w.contains(WARNING)).count(),
        1,
        "{:?}",
        a.warnings
    );

    let d = folder("3d-warn-off");
    let a = analyze(&Runner::new(), &d);
    assert!(!a.three_d);
    assert!(!a.warnings.iter().any(|w| w.starts_with("3D-Blu-ray")));
}

#[test]
fn iso_images_see_ssif_index_and_mpls() {
    let write =
        |name: &str, b: &UdfBuilder| -> PathBuf { b.write(&common::scratch_dir(name), "disc.iso") };
    let plain = write(
        "3d-iso-plain",
        &UdfBuilder::new()
            .add_file("BDMV/index.bdmv", &index_blob(b"0200", 0x00))
            .add_file("BDMV/PLAYLIST/00000.mpls", &common::mpls_blob(600, &[])),
    );
    assert!(!bluray::inspect_iso(&plain).unwrap().is_3d);

    let ssif = write(
        "3d-iso-ssif",
        &UdfBuilder::new()
            .add_file("BDMV/index.bdmv", &index_blob(b"0200", 0x00))
            .add_file("BDMV/STREAM/SSIF/00001.ssif", b"x"),
    );
    assert!(bluray::inspect_iso(&ssif).unwrap().is_3d);

    let index = write(
        "3d-iso-index",
        &UdfBuilder::new().add_file("BDMV/index.bdmv", &index_blob(b"0200", 0x20)),
    );
    assert!(bluray::inspect_iso(&index).unwrap().is_3d);

    let mpls = write(
        "3d-iso-mpls",
        &UdfBuilder::new()
            .add_file("BDMV/index.bdmv", &index_blob(b"0200", 0x00))
            .add_file("BDMV/PLAYLIST/00000.mpls", &mpls_with(&[8])),
    );
    assert!(bluray::inspect_iso(&mpls).unwrap().is_3d);
}
