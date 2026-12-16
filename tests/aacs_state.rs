//! AACS state honesty: MKB type vs. MKB version, Bus Encryption flag, RDK cache (Task_46).

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::bluray::setup::rdk_cached;
use plattenbau_core::bluray::uhd::{self, LibreDriveState, UhdInfo};
use plattenbau_core::bluray::{self, AacsGeneration, AacsVersion};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::FlagRules;
use plattenbau_core::source::{
    AnalyzeOptions, BlurayProtectionReason, SourceError, analyze_source_options,
};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");

fn mkb_record(kind: u32, version: u32) -> Vec<u8> {
    // Type-and-Version record: [0x10, 0x00, 0x00, 0x0C] | type | version.
    let mut v = vec![0x10, 0x00, 0x00, 0x0C];
    v.extend_from_slice(&kind.to_be_bytes());
    v.extend_from_slice(&version.to_be_bytes());
    v
}

fn folder(name: &str, kind: u32, version: u16, cert: Option<[u8; 2]>) -> PathBuf {
    let d = common::scratch_dir(name);
    std::fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    std::fs::create_dir_all(d.join("AACS")).unwrap();
    std::fs::write(
        d.join("BDMV/PLAYLIST/00000.mpls"),
        common::mpls_blob(600, &[0, 300]),
    )
    .unwrap();
    std::fs::write(d.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    std::fs::write(d.join("AACS/MKB_RO.inf"), mkb_record(kind, version as u32)).unwrap();
    if let Some(c) = cert {
        std::fs::write(d.join("AACS/Content000.cer"), c).unwrap();
    }
    d
}

fn bare_mkb(root: &Path, version: u16) {
    let v = version.to_be_bytes();
    std::fs::write(root.join("AACS/MKB_RO.inf"), [0, 0, v[0], v[1]]).unwrap();
}

fn disc_id(root: &Path) -> String {
    bluray::disc_id(root)
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn keydb_with(root: &Path, id: &str) -> PathBuf {
    let key = format!("0x{}", "ab".repeat(16));
    let line = format!(
        "0x{id} = Title | D | 2024-01-01 | M | {key} | I | {key} | V | {key} | U | 1-{key} ; MKBv68\n"
    );
    let path = root.join("KEYDB.cfg");
    std::fs::write(&path, line).unwrap();
    path
}

#[test]
fn the_mkb_type_names_the_aacs_generation() {
    let d = folder("aacs-type-1", 0x0004_1003, 68, None);
    assert_eq!(bluray::inspect(&d).aacs_version, Some(AacsVersion::Aacs1));
    let d = folder("aacs-type-20", 0x4814_1003, 70, None);
    assert_eq!(bluray::inspect(&d).aacs_version, Some(AacsVersion::Aacs20));
    let d = folder("aacs-type-21", 0x4815_1003, 75, None);
    assert_eq!(bluray::inspect(&d).aacs_version, Some(AacsVersion::Aacs21));
    let d = folder("aacs-type-bare", 0x0004_1003, 68, None);
    bare_mkb(&d, 0x52);
    let info = bluray::inspect(&d);
    assert_eq!(info.aacs_version, Some(AacsVersion::Unknown));
    assert_eq!(info.mkb_version, Some(82));
    assert_eq!(info.aacs_version, Some(AacsVersion::Unknown));
    // The bare version file must not be mistaken for an AACS 1 MKB type.
    assert_eq!(bluray::mkb_header(&d).unwrap().generation, None);
}

#[test]
fn content_certificate_carries_the_bus_encryption_flag() {
    let d = folder("aacs-bee", 0x4814_1003, 70, Some([0x10, 0x80]));
    let info = bluray::inspect(&d);
    assert_eq!(info.bus_encryption_enabled, Some(true));
    let d = folder("aacs-nobee", 0x0004_1003, 68, Some([0x00, 0x00]));
    assert_eq!(bluray::inspect(&d).bus_encryption_enabled, Some(false));
    let d = folder("aacs-nocert", 0x0004_1003, 68, None);
    assert_eq!(bluray::inspect(&d).bus_encryption_enabled, None);
    let cc = bluray::content_cert_bytes(&[0x10, 0x80]);
    assert_eq!(cc.generation, Some(AacsGeneration::Aacs2));
    assert_eq!(cc.bus_encryption_enabled, Some(true));
    // A one-byte certificate still names the generation but no flag.
    let cc = bluray::content_cert_bytes(&[0x00]);
    assert_eq!(cc.generation, Some(AacsGeneration::Aacs1));
    assert_eq!(cc.bus_encryption_enabled, None);
}

#[test]
fn unit_keys_never_lift_bus_encryption() {
    let unknown = LibreDriveState::Unknown;
    let enabled = LibreDriveState::Enabled;
    // BEE on, unit keys known, no LibreDrive: risk stays (unit keys do not
    // defeat Bus Encryption).
    assert!(uhd::bus_risk(Some(true), unknown, true, false, None));
    assert!(!uhd::bus_risk(Some(true), enabled, true, false, None));
    assert!(!uhd::bus_risk(Some(false), unknown, false, false, None));
    assert!(!uhd::bus_risk(Some(true), unknown, false, true, None));
    assert!(!uhd::bus_risk(None, unknown, true, false, None));
    assert!(uhd::bus_risk(None, unknown, false, false, None));
    assert!(!uhd::bus_risk(
        Some(true),
        unknown,
        false,
        false,
        Some(false)
    ));
    assert!(uhd::bus_risk(Some(true), unknown, false, false, Some(true)));

    let root = folder("aacs-bee-uhd", 0x4814_1003, 0x52, Some([0x10, 0x80]));
    let id = disc_id(&root);
    let keys = keydb_with(&root, &id);
    let info = uhd_info(&root, Some(&keys));
    assert!(info.unit_keys_known);
    assert_eq!(info.bus_encryption_enabled, Some(true));
    assert!(info.bus_encryption_risk, "unit keys do not defeat BEE");
    assert!(!info.read_data_key_cached);
    assert_eq!(info.bus_encryption_capable, None);
}

fn uhd_info(root: &Path, keys: Option<&Path>) -> UhdInfo {
    uhd::inspect_with(root, keys).unwrap()
}

#[test]
fn read_data_key_cache_is_recognised() {
    let dir = common::scratch_dir("aacs-rdk");
    let hash = "AB".repeat(20).to_lowercase();
    let id = "0123456789abcdef0123456789abcdef01234567";
    assert!(!rdk_cached(&dir, &hash, id));
    let path = dir.join("aacs/rdk").join(&hash).join(id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, [0u8; 15]).unwrap();
    assert!(!rdk_cached(&dir, &hash, id), "15 bytes is not a key");
    std::fs::write(&path, [0u8; 16]).unwrap();
    assert!(rdk_cached(&dir, &hash, id));
    assert!(!rdk_cached(&dir, "zz", id));
    assert!(!rdk_cached(&dir, &hash, "nope"));
}

struct Ffprobe {
    calls: Mutex<u32>,
}

impl ProcessRunner for Ffprobe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        if spec.program.to_string_lossy().contains("ffprobe") {
            *self.calls.lock().unwrap() += 1;
            return Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: MKV_JSON.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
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

fn fake_ffprobe() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let d = common::scratch_dir(&format!("aacs-ff-{}", N.fetch_add(1, Ordering::SeqCst)));
    std::fs::write(d.join("libaacs.dll"), b"x").unwrap();
    std::fs::write(d.join("libbdplus.dll"), b"x").unwrap();
    d.join("ffprobe.exe")
}

#[test]
fn mkbv82_hint_also_reaches_the_analysis() {
    assert!(uhd::v82_hint(Some(0x52)).unwrap().contains("MKBv82"));
    assert!(!uhd::v82_hint(Some(0x52)).unwrap().contains("AACS v82"));

    let root = folder("aacs-v82", 0x0004_1003, 0x52, None);
    let keys = keydb_with(&root, &disc_id(&root));
    let runner = Ffprobe {
        calls: Mutex::new(0),
    };
    let a = analyze_source_options(
        &runner,
        &fake_ffprobe(),
        &root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &AnalyzeOptions {
            keydb: Some(keys),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        a.warnings.iter().any(|w| w.contains("MKBv82")),
        "{:?}",
        a.warnings
    );
}

#[test]
fn uhd_with_bus_encryption_is_rejected_even_with_unit_keys() {
    let root = folder("aacs-bee-blocked", 0x4814_1003, 0x52, Some([0x10, 0x80]));
    let keys = keydb_with(&root, &disc_id(&root));
    let runner = Ffprobe {
        calls: Mutex::new(0),
    };
    let err = analyze_source_options(
        &runner,
        &fake_ffprobe(),
        &root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &AnalyzeOptions {
            keydb: Some(keys),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(matches!(
        err,
        SourceError::BlurayProtected {
            reason: BlurayProtectionReason::BusEncryption,
            ..
        }
    ));
}
