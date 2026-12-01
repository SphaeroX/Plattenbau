//! AACS files in the layout real discs use (AACS spec, mirrored by libaacs):
//! the MKB starts with a Type-and-Version record, and every AACS disc, not only
//! UHD, carries `AACS/Content000.cer`.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::bluray::{self, uhd};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{AnalyzeOptions, FlagRules, analyze_source_options};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");
/// MKB type of AACS 1 (BD-ROM) and of AACS 2.0 (UHD), as in libaacs `mkb.h`.
const MKB_AACS1: u32 = 0x0003_1003;
const MKB_AACS2: u32 = 0x4814_1003;

fn bare_folder(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    std::fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    std::fs::create_dir_all(d.join("AACS")).unwrap();
    std::fs::write(
        d.join("BDMV/PLAYLIST/00000.mpls"),
        common::mpls_blob(600, &[0, 300]),
    )
    .unwrap();
    d
}

fn folder(name: &str) -> PathBuf {
    let d = bare_folder(name);
    // 64-byte aligned on purpose: the size says nothing about the generation.
    std::fs::write(d.join("AACS/Unit_Key_RO.inf"), vec![7u8; 128]).unwrap();
    d
}

/// Type-and-Version record: type 0x10, length 12, MKB type, version.
fn real_mkb(root: &Path, mkb_type: u32, version: u32) {
    let mut bytes = vec![0x10, 0x00, 0x00, 0x0C];
    bytes.extend_from_slice(&mkb_type.to_be_bytes());
    bytes.extend_from_slice(&version.to_be_bytes());
    bytes.extend_from_slice(&[0x81, 0x00, 0x00, 0x14]); // next record follows
    std::fs::write(root.join("AACS/MKB_RO.inf"), bytes).unwrap();
}

/// Content certificate: first byte is the certificate type (0x00 = AACS 1).
fn content_cert(root: &Path, cert_type: u8) {
    let mut bytes = vec![cert_type, 0x00];
    bytes.extend_from_slice(&[0u8; 30]);
    std::fs::write(root.join("AACS/Content000.cer"), bytes).unwrap();
}

fn disc_id(root: &Path) -> String {
    bluray::disc_id(root)
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn mkb_version_comes_from_the_type_and_version_record() {
    let d = folder("real-mkb-version");
    real_mkb(&d, MKB_AACS1, 68);
    assert_eq!(bluray::inspect(&d).mkb_version, Some(68));
}

#[test]
fn a_normal_bluray_is_not_mistaken_for_uhd() {
    let d = folder("real-bd");
    real_mkb(&d, MKB_AACS1, 77);
    content_cert(&d, 0x00);
    assert!(
        !uhd::is_uhd(&d),
        "AACS 1 disc with MKB v77 and a content cert"
    );
    assert!(uhd::inspect_with(&d, None).is_none());
}

#[test]
fn a_content_cert_of_aacs1_alone_is_no_uhd_marker() {
    let d = bare_folder("real-bd-cert-only");
    std::fs::write(d.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    content_cert(&d, 0x00);
    assert!(!uhd::is_uhd(&d));
}

#[test]
fn uhd_is_recognised_by_the_aacs2_mkb_type_and_certificate() {
    let by_mkb = folder("real-uhd-mkb");
    real_mkb(&by_mkb, MKB_AACS2, 70);
    assert!(uhd::is_uhd(&by_mkb));
    assert_eq!(
        uhd::inspect_with(&by_mkb, None).unwrap().aacs_version,
        Some(70)
    );

    let by_cert = bare_folder("real-uhd-cert");
    std::fs::write(by_cert.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    content_cert(&by_cert, 0x10);
    assert!(uhd::is_uhd(&by_cert));
}

#[test]
fn unit_keys_are_found_in_the_default_keydb_location() {
    let d = folder("real-uhd-default-keydb");
    real_mkb(&d, MKB_AACS2, 70);
    let id = disc_id(&d);
    let appdata = common::scratch_dir("real-uhd-appdata");
    std::fs::create_dir_all(appdata.join("aacs")).unwrap();
    let key = format!("0x{}", "ab".repeat(16));
    std::fs::write(
        appdata.join("aacs/KEYDB.cfg"),
        format!("0x{id} = Titel | V | {key} | U | 1-{key} ; MKBv70\n"),
    )
    .unwrap();

    let info = uhd::inspect_resolved(&d, None, Some(&appdata), None).unwrap();
    assert!(info.unit_keys_known, "KEYDB unter %APPDATA%\\aacs zählt");
    assert!(!info.bus_encryption_risk);
}

struct Ffprobe;

impl ProcessRunner for Ffprobe {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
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

#[test]
fn a_normal_aacs_bluray_with_a_key_is_analysed_not_refused() {
    let d = folder("real-bd-analyse");
    real_mkb(&d, MKB_AACS1, 68);
    content_cert(&d, 0x00);
    let key = format!("0x{}", "ab".repeat(16));
    let keydb = d.join("KEYDB.cfg");
    std::fs::write(
        &keydb,
        format!("0x{} = Film | V | {key} ; MKBv68\n", disc_id(&d)),
    )
    .unwrap();
    let bin = common::scratch_dir("real-bd-bin");
    std::fs::write(bin.join("libaacs.dll"), b"x").unwrap();

    let a = analyze_source_options(
        &Ffprobe,
        &bin.join("ffprobe.exe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &AnalyzeOptions {
            keydb: Some(keydb),
            ..Default::default()
        },
    )
    .expect("normale Blu-ray darf nicht als Bus-verschlüsselt abgelehnt werden");
    assert!(a.uhd.is_none());
    assert_eq!(a.mkb_version, Some(68));
    assert_eq!(a.titles.len(), 1);
}
