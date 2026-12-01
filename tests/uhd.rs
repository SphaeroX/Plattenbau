//! UHD detection, LibreDrive gating and bus-encryption errors.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::bluray::keydb;
use plattenbau_core::bluray::makemkv::{RobotEvent, parse_robot};
use plattenbau_core::bluray::uhd::{self, HdrFormat, LibreDriveState};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::FlagRules;
use plattenbau_core::source::{
    AnalyzeOptions, BlurayProtectionReason, SourceError, analyze_source_options,
};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");
const ROBOT: &str = "DRV:0,2,999,1,\"HL-DT-ST BD-RE WH16NS40\",\"E:\",\"\"\n\
MSG:5032,0,1,\"LibreDrive possible\"\n\
TINFO:0,2,0,\"Film\"\n\
TINFO:0,9,0,\"1:00:00\"\n";

fn br_folder(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    std::fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    std::fs::create_dir_all(d.join("AACS")).unwrap();
    std::fs::write(
        d.join("BDMV/PLAYLIST/00000.mpls"),
        common::mpls_blob(600, &[0, 300]),
    )
    .unwrap();
    std::fs::write(d.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    d
}

fn mkb(root: &Path, version: u16) {
    let v = version.to_be_bytes();
    std::fs::write(root.join("AACS/MKB_RO.inf"), [0, 0, v[0], v[1]]).unwrap();
}

fn keydb_with(root: &Path, id: &str, unit_keys: bool) -> PathBuf {
    let lit = if unit_keys { "U" } else { "V" };
    let key = format!("0x{}", "ab".repeat(16));
    let line = format!(
        "0x{id} = Title | D | 2024-01-01 | M | {key} | I | {key} | V | {key} | {lit} | 1-{key} ; MKBv68\n"
    );
    let path = root.join("KEYDB.cfg");
    std::fs::write(&path, line).unwrap();
    path
}

/// A fake ffprobe beside libaacs.dll, so the pre-flight check passes.
fn fake_ffprobe() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let d = common::scratch_dir(&format!("uhd-ff-{n}"));
    std::fs::write(d.join("libaacs.dll"), b"x").unwrap();
    d.join("ffprobe.exe")
}

fn disc_id(root: &Path) -> String {
    plattenbau_core::bluray::disc_id(root)
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn detects_uhd_by_mkb_content_cert_and_aligned_unit_keys() {
    let a = br_folder("uhd-mkb");
    mkb(&a, 0x52);
    assert!(uhd::is_uhd(&a));

    let b = br_folder("uhd-cert");
    std::fs::write(b.join("AACS/Content000.cer"), b"c").unwrap();
    assert!(uhd::is_uhd(&b));

    let c = br_folder("uhd-unit");
    std::fs::write(c.join("AACS/Unit_Key_RO.inf"), vec![1u8; 128]).unwrap();
    assert!(uhd::is_uhd(&c));
}

#[test]
fn no_false_alarm_for_dvd_and_normal_bluray() {
    let dvd = common::scratch_dir("uhd-dvd");
    std::fs::create_dir_all(dvd.join("VIDEO_TS")).unwrap();
    assert!(!uhd::is_uhd(&dvd));

    let bd = br_folder("uhd-bd");
    mkb(&bd, 0x20);
    std::fs::write(bd.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    assert!(!uhd::is_uhd(&bd), "4-byte unit key file");

    let no_bdmv = common::scratch_dir("uhd-nobdmv");
    std::fs::create_dir_all(no_bdmv.join("AACS")).unwrap();
    mkb(&no_bdmv, 0x52);
    assert!(!uhd::is_uhd(&no_bdmv));
}

#[test]
fn reads_aacs_version_and_hdr_information() {
    let root = br_folder("uhd-info");
    mkb(&root, 0x52);
    let info = uhd::inspect_with(&root, None).unwrap();
    assert_eq!(info.aacs_version, Some(82));

    assert_eq!(uhd::hdr_of("smpte2084", ""), Some(HdrFormat::Hdr10));
    assert_eq!(uhd::hdr_of("arib-std-b67", ""), Some(HdrFormat::Hlg));
    assert_eq!(
        uhd::hdr_of("smpte2084", "DOVI configuration record"),
        Some(HdrFormat::DolbyVision)
    );
    assert_eq!(
        uhd::hdr_of("smpte2084", "HDR Dynamic Metadata SMPTE2094-40"),
        Some(HdrFormat::Hdr10Plus)
    );
    assert_eq!(uhd::hdr_of("bt709", ""), None);
}

#[test]
fn unit_keys_and_libredrive_lower_the_bus_encryption_risk() {
    let root = br_folder("uhd-risk");
    mkb(&root, 0x52);
    let id = disc_id(&root);
    let keys = keydb_with(&root, &id, true);
    assert!(keydb::lookup(&keys, &id).unwrap().has_unit_keys);

    let with_keys = uhd::inspect_with(&root, Some(&keys)).unwrap();
    assert!(with_keys.unit_keys_known);
    assert!(!with_keys.bus_encryption_risk);

    let without = uhd::inspect_with(&root, None).unwrap();
    assert!(!without.unit_keys_known);
    assert!(without.bus_encryption_risk);
}

#[test]
fn libredrive_state_comes_from_makemkv_messages() {
    let yes = parse_robot("MSG:5032,0,1,\"LibreDrive possible\"\n");
    assert_eq!(uhd::libredrive_state(&yes), LibreDriveState::Available);
    let no = parse_robot("MSG:5032,0,1,\"LibreDrive not possible\"\n");
    assert_eq!(uhd::libredrive_state(&no), LibreDriveState::Unavailable);
    let unknown = parse_robot("MSG:5000,0,1,\"Hallo\"\n");
    assert_eq!(uhd::libredrive_state(&unknown), LibreDriveState::Unknown);
    assert_eq!(
        uhd::libredrive_state(&[] as &[RobotEvent]),
        LibreDriveState::Unknown
    );
}

#[test]
fn aacs_v82_gets_its_own_hint() {
    assert!(uhd::v82_hint(Some(82)).unwrap().contains("AACS v82"));
    assert!(uhd::v82_hint(Some(0x52)).is_some());
    assert!(uhd::v82_hint(Some(68)).is_none());
}

struct Ffprobe {
    ok: bool,
    calls: Mutex<u32>,
}

impl ProcessRunner for Ffprobe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        if spec.program.to_string_lossy().contains("ffprobe") {
            *self.calls.lock().unwrap() += 1;
            if self.ok {
                return Ok(ProcessOutput {
                    exit_code: Some(0),
                    stdout: MKV_JSON.into(),
                    ..Default::default()
                });
            }
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "libaacs: no valid AACS key found".into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: ROBOT.into(),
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

fn analyze(
    runner: &dyn ProcessRunner,
    root: &Path,
    options: AnalyzeOptions,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    analyze_source_options(
        runner,
        &fake_ffprobe(),
        root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
}

#[test]
fn auto_prefers_makemkv_for_uhd_with_libredrive() {
    let root = br_folder("uhd-auto");
    mkb(&root, 0x52);
    let exe = common::scratch_dir("uhd-bin");
    std::fs::create_dir_all(&exe).unwrap();
    let exe = exe.join("makemkvcon64.exe");
    std::fs::write(&exe, b"x").unwrap();

    let runner = Ffprobe {
        ok: true,
        calls: Mutex::new(0),
    };
    let a = analyze(
        &runner,
        &root,
        AnalyzeOptions {
            makemkv_exe: Some(exe),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(*runner.calls.lock().unwrap(), 0, "no ffprobe");
    assert!(a.uhd.as_ref().unwrap().libredrive == LibreDriveState::Available);
    assert!(a.warnings.iter().any(|w| w.contains("UHD")));
}

#[test]
fn uhd_without_makemkv_and_without_unit_keys_is_rejected() {
    let root = br_folder("uhd-blocked");
    mkb(&root, 0x52);
    let runner = Ffprobe {
        ok: true,
        calls: Mutex::new(0),
    };
    let err = analyze(&runner, &root, AnalyzeOptions::default()).unwrap_err();
    assert!(matches!(
        err,
        SourceError::BlurayProtected {
            reason: BlurayProtectionReason::BusEncryption,
            ..
        }
    ));
    assert_eq!(*runner.calls.lock().unwrap(), 0);
}

#[test]
fn uhd_with_unit_keys_uses_the_free_path() {
    let root = br_folder("uhd-keys");
    mkb(&root, 0x52);
    let keys = keydb_with(&root, &disc_id(&root), true);
    let runner = Ffprobe {
        ok: true,
        calls: Mutex::new(0),
    };
    let a = analyze(
        &runner,
        &root,
        AnalyzeOptions {
            keydb: Some(keys),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(*runner.calls.lock().unwrap(), 1);
    assert!(a.uhd.as_ref().unwrap().unit_keys_known);
    assert!(!a.uhd.as_ref().unwrap().bus_encryption_risk);
}
