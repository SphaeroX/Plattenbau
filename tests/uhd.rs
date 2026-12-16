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
    assert_eq!(info.mkb_version, Some(82));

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

fn msg(text: &str) -> Vec<RobotEvent> {
    parse_robot(&format!("MSG:5032,0,1,\"{text}\"\n"))
}

#[test]
fn libredrive_state_comes_from_makemkv_messages() {
    for text in ["Status: Enabled", "status: enabled", "  STATUS: ENABLED  "] {
        assert_eq!(
            uhd::libredrive_state(&msg(text)),
            LibreDriveState::Enabled,
            "{text}"
        );
    }
    assert_eq!(
        uhd::libredrive_state(&msg("Status: Possible, not yet enabled")),
        LibreDriveState::PossibleNotEnabled
    );
    // MSG:5032 "LibreDrive possible" only says it is possible, not enabled.
    assert_eq!(
        uhd::libredrive_state(&msg("LibreDrive possible")),
        LibreDriveState::PossibleNotEnabled
    );
    for text in [
        "Possible (with patched firmware)",
        "Status: Possible (with patched firmware)",
    ] {
        assert_eq!(
            uhd::libredrive_state(&msg(text)),
            LibreDriveState::PossiblePatchedFirmware,
            "{text}"
        );
    }
    for text in [
        "Firmware support: No",
        "Status: Unavailable",
        "LibreDrive not possible",
        "LibreDrive not available",
        "LibreDrive not supported",
    ] {
        assert_eq!(
            uhd::libredrive_state(&msg(text)),
            LibreDriveState::Unavailable,
            "{text}"
        );
    }
    assert_eq!(
        uhd::libredrive_state(&msg("not yet enabled")),
        LibreDriveState::Unknown
    );

    let unknown = parse_robot("MSG:5000,0,1,\"Hallo\"\n");
    assert_eq!(uhd::libredrive_state(&unknown), LibreDriveState::Unknown);
    let sdf_header = parse_robot(
        "MSG:5032,0,1,\"SDF.bin version: 0x00A6\"\n\
         MSG:5032,0,1,\"Drive Tool SDF present\"\n",
    );
    assert_eq!(uhd::libredrive_state(&sdf_header), LibreDriveState::Unknown);
    assert_eq!(
        uhd::libredrive_state(&[] as &[RobotEvent]),
        LibreDriveState::Unknown
    );
}

#[test]
fn libredrive_state_uses_the_first_relevant_line() {
    let pending = parse_robot(
        "MSG:5032,0,1,\"Status: Possible, not yet enabled\"\n\
         MSG:5033,0,1,\"Status: Enabled\"\n",
    );
    assert_eq!(
        uhd::libredrive_state(&pending),
        LibreDriveState::PossibleNotEnabled
    );
    let enabled = parse_robot(
        "MSG:5032,0,1,\"Status: Enabled\"\n\
         MSG:5033,0,1,\"Status: Possible, not yet enabled\"\n",
    );
    assert_eq!(uhd::libredrive_state(&enabled), LibreDriveState::Enabled);
}

#[test]
fn aacs_v82_gets_its_own_hint() {
    assert!(uhd::v82_hint(Some(82)).unwrap().contains("MKBv82"));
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
    assert!(a.uhd.as_ref().unwrap().libredrive == LibreDriveState::PossibleNotEnabled);
    assert!(a.warnings.iter().any(|w| w.contains("UHD")));
}

struct LibreDriveRunner {
    robot: &'static str,
    f_info: &'static str,
    f_exit: i32,
    ffprobe_calls: Mutex<u32>,
    commands: Mutex<Vec<Vec<String>>>,
}

impl ProcessRunner for LibreDriveRunner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        if spec.program.to_string_lossy().contains("ffprobe") {
            *self.ffprobe_calls.lock().unwrap() += 1;
            return Ok(ProcessOutput {
                exit_code: Some(0),
                stdout: MKV_JSON.into(),
                ..Default::default()
            });
        }
        let args = spec.args_lossy();
        self.commands.lock().unwrap().push(args.clone());
        if args.first().map(String::as_str) == Some("f") {
            return Ok(ProcessOutput {
                exit_code: Some(self.f_exit),
                stdout: self.f_info.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: self.robot.into(),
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

fn makemkv_exe(name: &str) -> PathBuf {
    let dir = common::scratch_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("makemkvcon64.exe");
    std::fs::write(&exe, b"x").unwrap();
    exe
}

#[test]
fn libredrive_events_ask_sdf_info_and_ignore_its_errors() {
    let root = br_folder("uhd-sdf");
    mkb(&root, 0x52);
    let runner = LibreDriveRunner {
        robot: ROBOT,
        f_info: "SDF.bin version: 0x00A6\nDrive Tool SDF present\nStatus: Enabled\n",
        f_exit: 0,
        ffprobe_calls: Mutex::new(0),
        commands: Mutex::new(Vec::new()),
    };
    let a = analyze(
        &runner,
        &root,
        AnalyzeOptions {
            makemkv_exe: Some(makemkv_exe("uhd-sdf-bin")),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(a.uhd.as_ref().unwrap().libredrive, LibreDriveState::Enabled);
    let f_cmd = runner
        .commands
        .lock()
        .unwrap()
        .iter()
        .find(|a| a.first().map(String::as_str) == Some("f"))
        .cloned()
        .expect("f --info command");
    assert_eq!(f_cmd, vec!["f", "-d", "E:", "--info"]);

    let failing = LibreDriveRunner {
        robot: ROBOT,
        f_info: "Status: Enabled\n",
        f_exit: 1,
        ffprobe_calls: Mutex::new(0),
        commands: Mutex::new(Vec::new()),
    };
    let a = analyze(
        &failing,
        &root,
        AnalyzeOptions {
            makemkv_exe: Some(makemkv_exe("uhd-sdf-fail")),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        a.uhd.as_ref().unwrap().libredrive,
        LibreDriveState::PossibleNotEnabled
    );
}

#[test]
fn auto_prefers_makemkv_only_when_libredrive_is_enabled() {
    let root = br_folder("uhd-auto-enabled");
    mkb(&root, 0x52);
    std::fs::write(root.join("AACS/Content000.cer"), [0x10, 0x00]).unwrap();
    let enabled = LibreDriveRunner {
        robot: ROBOT,
        f_info: "Status: Enabled\n",
        f_exit: 0,
        ffprobe_calls: Mutex::new(0),
        commands: Mutex::new(Vec::new()),
    };
    let a = analyze(
        &enabled,
        &root,
        AnalyzeOptions {
            makemkv_exe: Some(makemkv_exe("uhd-auto-enabled-bin")),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(a.uhd.as_ref().unwrap().libredrive, LibreDriveState::Enabled);
    assert_eq!(*enabled.ffprobe_calls.lock().unwrap(), 0, "no ffprobe");

    let pending = LibreDriveRunner {
        robot: ROBOT,
        f_info: "Status: Possible, not yet enabled\n",
        f_exit: 0,
        ffprobe_calls: Mutex::new(0),
        commands: Mutex::new(Vec::new()),
    };
    let err = analyze(
        &pending,
        &root,
        AnalyzeOptions {
            makemkv_exe: Some(makemkv_exe("uhd-auto-pending-bin")),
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
    assert_eq!(*pending.ffprobe_calls.lock().unwrap(), 0, "no ffprobe");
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

/// Fremde MakeMKV-Meldungen ("… not supported") sagen nichts über LibreDrive.
#[test]
fn unrelated_not_supported_messages_do_not_set_libredrive_unavailable() {
    use plattenbau_core::bluray::makemkv::RobotEvent;
    use plattenbau_core::bluray::uhd::{LibreDriveState, libredrive_state};
    let msg = |s: &str| RobotEvent::Message(s.to_string());
    assert_eq!(
        libredrive_state(&[
            msg("Using direct disc access mode"),
            msg("The requested operation is not supported by this drive"),
            msg("Status: Possible, not yet enabled"),
        ]),
        LibreDriveState::PossibleNotEnabled
    );
    assert_eq!(
        libredrive_state(&[msg("Optional feature unavailable")]),
        LibreDriveState::Unknown
    );
    assert_eq!(
        libredrive_state(&[msg("LibreDrive mode is not available")]),
        LibreDriveState::Unavailable
    );
    assert_eq!(
        libredrive_state(&[msg("Firmware support: no")]),
        LibreDriveState::Unavailable
    );
}
