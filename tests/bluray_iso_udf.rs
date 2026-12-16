//! Blu-ray ISO images carrying a UDF tree: protection metadata reaches the
//! analysis (Task_42).

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::udf::UdfBuilder;
use plattenbau_core::bluray::aacs::{DiscKeyState, prepare_for_id};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{BlurayProtectionReason, SourceError, analyze_source};
use sha1::{Digest, Sha1};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");
const LISTING: &str = "\
[bluray @ 000002820b918740] 2 usable playlists:
[bluray @ 000002820b918740] playlist 00001.mpls (0:05:00)
[bluray @ 000002820b918740] playlist 00800.mpls (1:23:45)
[bluray @ 000002820b918740] selected 00800.mpls
";

struct Image {
    listing: ProcessOutput,
    probe: ProcessOutput,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Image {
    fn new(listing_stderr: &str) -> Self {
        Self {
            listing: ProcessOutput {
                exit_code: Some(1),
                stderr: listing_stderr.into(),
                ..Default::default()
            },
            probe: ProcessOutput {
                exit_code: Some(0),
                stdout: MKV_JSON.into(),
                ..Default::default()
            },
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ProcessRunner for Image {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(args.clone());
        if args.iter().any(|a| a == "-playlist") {
            Ok(self.probe.clone())
        } else {
            Ok(self.listing.clone())
        }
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

fn analyze(
    runner: &dyn ProcessRunner,
    path: &Path,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    analyze_source(
        runner,
        Path::new("ffprobe"),
        path,
        &mut |_, _| {},
        &CancelToken::new(),
    )
}

fn mkb(version: u16, kind: u32) -> Vec<u8> {
    let mut v = vec![0x10, 0x00, 0x00, 0x0C];
    v.extend_from_slice(&kind.to_be_bytes());
    v.extend_from_slice(&(version as u32).to_be_bytes());
    v
}

fn unit_key(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 11 + 5) as u8).collect()
}

fn sha1_hex(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn write(name: &str, b: &UdfBuilder) -> PathBuf {
    b.write(&common::scratch_dir(name), "disc.iso")
}

#[test]
fn udf_metadata_reaches_the_analysis() {
    let unit = unit_key(512);
    let b = UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0200")
        .add_file("AACS/Unit_Key_RO.inf", &unit)
        .add_file("AACS/MKB_RO.inf", &mkb(82, 0x0004_1003))
        .add_file("BDSVM/00000.svm", b"BDSVM_CC........")
        .add_file("disc.inf", b"[disc]\nplaylists=00800\n");
    let iso = write("iso-udf-meta", &b);
    let runner = Image::new(LISTING);
    let a = analyze(&runner, &iso).expect("image analyzes");

    assert_eq!(a.disc_id.as_deref(), Some(sha1_hex(&unit).as_str()));
    assert_eq!(a.mkb_version, Some(82));
    assert!(a.needs_key, "without a key database the key is missing");
    assert!(
        a.warnings
            .iter()
            .any(|w| w.contains("AACS-verschlüsselte Blu-ray erkannt")),
        "{:?}",
        a.warnings
    );
    assert!(
        a.warnings.iter().any(|w| w.contains("BD+ erkannt")),
        "{:?}",
        a.warnings
    );
    assert!(
        !a.warnings.iter().any(|w| w.contains("erst beim Öffnen")),
        "{:?}",
        a.warnings
    );
    assert_eq!(
        a.titles.len(),
        2,
        "titles still come from the FFmpeg listing"
    );
}

#[test]
fn plain_marker_blobs_keep_the_honest_warning() {
    let iso = common::write_iso_blob("iso-no-udf", &[b"BDMV"]);
    let a = analyze(&Image::new(LISTING), &iso).expect("still lists titles");
    assert!(a.disc_id.is_none() && a.mkb_version.is_none());
    assert!(
        a.warnings
            .iter()
            .any(|w| w.contains("Schutzmerkmale nicht lesbar")),
        "{:?}",
        a.warnings
    );
}

#[test]
fn a_uhd_image_without_libredrive_or_unit_key_is_refused() {
    let unit = unit_key(128);
    let b = UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0300")
        .add_file("AACS/Unit_Key_RO.inf", &unit)
        .add_file("AACS/MKB_RO.inf", &mkb(82, 0x4814_1003))
        .add_file("AACS/Content000.cer", &[0x10, 0x00]);
    let iso = write("iso-udf-uhd", &b);
    let err = analyze(&Image::new(LISTING), &iso).unwrap_err();
    match err {
        SourceError::BlurayProtected { disc_id, reason } => {
            assert_eq!(disc_id.as_deref(), Some(sha1_hex(&unit).as_str()));
            assert_eq!(reason, BlurayProtectionReason::BusEncryption);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn prepare_for_id_checks_key_and_zero_key_file() {
    let dir = common::scratch_dir("iso-prep");
    std::fs::create_dir_all(&dir).unwrap();
    let ff = dir.join("ffmpeg");
    std::fs::write(dir.join("libaacs.dll"), b"x").unwrap();
    let unit = unit_key(256);
    let id = sha1_hex(&unit);
    let keydb = dir.join("KEYDB.cfg");
    std::fs::write(
        &keydb,
        format!("0x{id} = Testdisc | V | 0x{}\n", "ab".repeat(16)),
    )
    .unwrap();

    let hit = prepare_for_id(Some(id.clone()), false, &ff, Some(&keydb), None, None);
    assert_eq!(hit.state, DiscKeyState::KeyPresent { unit_keys: false });
    assert_eq!(hit.disc_id.as_deref(), Some(id.as_str()));

    let zero = prepare_for_id(Some(id.clone()), true, &ff, Some(&keydb), None, None);
    assert_eq!(zero.state, DiscKeyState::Unencrypted);

    let none = prepare_for_id(None, false, &ff, Some(&keydb), None, None);
    assert_eq!(none.state, DiscKeyState::Unencrypted);
    assert!(none.disc_id.is_none());

    let no_keydb = prepare_for_id(Some(id), false, &ff, None, None, None);
    assert_eq!(no_keydb.state, DiscKeyState::NoKeydb);
}
