//! MakeMKV as an optional backend: discovery, robot parser, mapping, analysis.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::bluray::makemkv::{
    Backend, LicenseState, Makemkv, RobotEvent, drive_index, find, license_state, parse_duration,
    parse_robot, parse_size, titles, version,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::FlagRules;
use plattenbau_core::source::{AnalyzeOptions, SourceError, TitleInput, analyze_source_options};

const ROBOT: &str = "DRV:0,2,999,1,\"HL-DT-ST BD-RE WH16NS40\",\"E:\",\"\"\n\
DRV:1,2,999,1,\"Virtual Drive\",\"F:\",\"\"\n\
TINFO:0,2,0,\"Film, Teil 1; Special\"\n\
TINFO:0,8,0,\"12\"\n\
TINFO:0,9,0,\"1:23:45\"\n\
TINFO:0,10,0,\"1234567890\"\n\
TINFO:0,16,0,\"00800.mpls\"\n\
TINFO:1,2,0,\"Bonus \u{00e4}\u{00f6}\u{00fc}\"\n\
TINFO:1,9,0,\"0:05:00\"\n\
PRGC:5011,0,\"Speichern\"\n\
PRGV:5,0,100\n\
MSG:5000,0,1,\"Hinweis, mit Komma\"\n\
kaputte Zeile ohne Doppelpunkt\n";

fn mkv(dir: &Path) -> Makemkv {
    std::fs::create_dir_all(dir).unwrap();
    let exe = dir.join("makemkvcon64.exe");
    std::fs::write(&exe, b"x").unwrap();
    Makemkv { exe }
}

#[test]
fn finds_makemkvcon_in_known_folders_and_path() {
    let d = common::scratch_dir("mkv-find");
    let a = d.join("ProgramFiles/MakeMKV");
    let b = d.join("ProgramFilesX86/MakeMKV");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(b.join("makemkvcon.exe"), b"x").unwrap();
    let found = find(&[a.clone(), b.clone()], None).unwrap();
    assert_eq!(found.exe, b.join("makemkvcon.exe"), "second folder");
    std::fs::write(a.join("makemkvcon64.exe"), b"x").unwrap();
    let found = find(&[a.clone(), b], None).unwrap();
    assert_eq!(found.exe, a.join("makemkvcon64.exe"), "64 bit first");

    let p = d.join("PATH");
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("makemkvcon.exe"), b"x").unwrap();
    let found = find(&[], Some(p.as_os_str())).unwrap();
    assert_eq!(found.exe, p.join("makemkvcon.exe"));

    let none = d.join("leer");
    std::fs::create_dir_all(&none).unwrap();
    assert!(find(&[none], None).is_none());
}

struct VersionRunner(&'static str);

impl ProcessRunner for VersionRunner {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: "MakeMKV v1.17.7 win(x64-release)".into(),
            stderr: self.0.into(),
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
fn reads_version_and_license_state() {
    let d = common::scratch_dir("mkv-version");
    let m = mkv(&d);
    let r = VersionRunner("");
    assert_eq!(version(&r, &m).as_deref(), Some("1.17.7"));
    assert_eq!(license_state(&r, &m), LicenseState::Registered);

    let cases = [
        (
            "Evaluation version, 30 day(s) out of 30 remaining",
            LicenseState::Trial,
        ),
        ("trial period has expired", LicenseState::Expired),
        ("something else", LicenseState::Unknown),
    ];
    for (text, want) in cases {
        assert_eq!(license_state(&VersionRunner(text), &m), want, "{text}");
    }
}

#[test]
fn parses_robot_output_with_quotes_commas_and_semicolons() {
    let events = parse_robot(ROBOT);
    assert_eq!(
        events[0],
        RobotEvent::Drive {
            index: 0,
            letter: "E:".into(),
            name: "HL-DT-ST BD-RE WH16NS40".into()
        }
    );
    assert_eq!(
        events[2],
        RobotEvent::TitleInfo {
            title: 0,
            code: 2,
            value: "Film, Teil 1; Special".into()
        }
    );
    assert_eq!(
        events[4],
        RobotEvent::TitleInfo {
            title: 0,
            code: 9,
            value: "1:23:45".into()
        }
    );
    assert!(events.contains(&RobotEvent::Progress {
        current: 5,
        total: 100
    }));
    assert!(events.contains(&RobotEvent::Message("Hinweis, mit Komma".into())));
    assert_eq!(events.len(), 11, "broken line is skipped");
}

#[test]
fn parses_duration_and_size() {
    assert_eq!(parse_duration("1:23:45"), Some(5025.0));
    assert_eq!(parse_duration("0:05:00"), Some(300.0));
    assert_eq!(parse_duration("12"), None);
    assert_eq!(parse_size("1234567890"), Some(1234567890));
    assert_eq!(parse_size("abc"), None);
}

#[test]
fn maps_drive_letters_to_disc_indexes() {
    let events = parse_robot(ROBOT);
    assert_eq!(drive_index(&events, "E:"), Some(0));
    assert_eq!(drive_index(&events, "e:"), Some(0), "case-insensitive");
    assert_eq!(drive_index(&events, "F:"), Some(1));
    assert_eq!(drive_index(&events, "G:"), None);
}

#[test]
fn maps_titles_with_name_duration_chapters_and_size() {
    let d = common::scratch_dir("mkv-titles");
    let exe = mkv(&d).exe;
    let events = parse_robot(ROBOT);
    let t = titles(&events, 0, &exe);
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].number, 1);
    assert_eq!(t[0].duration_secs, 5025.0);
    assert_eq!(t[0].chapters.len(), 12);
    assert_eq!(t[0].chapters[0].start_secs, 0.0);
    assert!((t[0].chapters[11].end_secs - 5025.0).abs() < 0.01);
    assert_eq!(t[0].makemkv.as_ref().unwrap().size_bytes, 1234567890);
    assert_eq!(
        t[0].makemkv.as_ref().unwrap().source.as_deref(),
        Some("00800.mpls")
    );
    assert_eq!(
        t[0].makemkv.as_ref().unwrap().name.as_deref(),
        Some("Film, Teil 1; Special")
    );
    assert!(matches!(
        t[0].input,
        TitleInput::MakeMkvTitle {
            disc_index: 0,
            title_id: 0,
            ..
        }
    ));
    assert_eq!(t[1].duration_secs, 300.0);
    assert_eq!(t[1].number, 2);

    let unnamed = parse_robot("TINFO:0,9,0,\"0:01:00\"\n");
    let t = titles(&unnamed, 0, &exe);
    assert_eq!(
        t[0].makemkv.as_ref().unwrap().name.as_deref(),
        Some("Titel 1")
    );
}

#[test]
fn builds_info_and_export_commands() {
    let d = common::scratch_dir("mkv-cmd");
    let exe = mkv(&d).exe;
    let info = plattenbau_core::bluray::makemkv::info_command(&exe, 3);
    assert_eq!(info.program, exe);
    let a = info.args_lossy();
    assert!(a.contains(&"--robot".to_string()));
    assert!(a.contains(&"info".to_string()));
    assert!(a.contains(&"disc:3".to_string()));

    let out = d.join("out.mkv");
    let mkv_cmd = plattenbau_core::bluray::makemkv::mkv_command(&exe, 3, 7, &out);
    let a = mkv_cmd.args_lossy();
    assert!(a.contains(&"mkv".to_string()));
    assert!(a.contains(&"disc:3".to_string()));
    assert!(a.contains(&"7".to_string()));
    assert_eq!(
        a.last().map(String::as_str),
        Some(out.to_string_lossy().as_ref())
    );
}

/// Fake that fails ffprobe with a missing key and answers MakeMKV with ROBOT.
struct AutoRunner {
    probe_calls: Mutex<u32>,
}

impl ProcessRunner for AutoRunner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        if spec.program.to_string_lossy().contains("ffprobe") {
            *self.probe_calls.lock().unwrap() += 1;
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "libaacs: no valid AACS key found for this disc".into(),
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

fn bluray_folder(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    let root = d.join("DISC");
    std::fs::create_dir_all(root.join("BDMV/PLAYLIST")).unwrap();
    std::fs::create_dir_all(root.join("AACS")).unwrap();
    std::fs::write(root.join("AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    std::fs::write(
        root.join("BDMV/PLAYLIST/00000.mpls"),
        common::mpls_blob(450, &[0, 120, 240, 360]),
    )
    .unwrap();
    root
}

#[test]
fn auto_uses_makemkv_when_the_key_is_missing() {
    let root = bluray_folder("mkv-auto");
    let exe = mkv(&common::scratch_dir("mkv-auto-bin")).exe;
    let runner = AutoRunner {
        probe_calls: Mutex::new(0),
    };
    let options = AnalyzeOptions {
        backend: Backend::Auto,
        makemkv_exe: Some(exe),
        ..Default::default()
    };
    let a = analyze_source_options(
        &runner,
        Path::new("ffprobe"),
        &root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap();
    assert_eq!(a.titles.len(), 2);
    assert!(matches!(a.titles[0].input, TitleInput::MakeMkvTitle { .. }));
    assert!(
        a.warnings.iter().any(|w| w.contains("MakeMKV")),
        "{:?}",
        a.warnings
    );
    assert!(!a.needs_key);
}

#[test]
fn backend_makemkv_skips_probing_entirely() {
    let root = bluray_folder("mkv-forced");
    let exe = mkv(&common::scratch_dir("mkv-forced-bin")).exe;
    let runner = AutoRunner {
        probe_calls: Mutex::new(0),
    };
    let options = AnalyzeOptions {
        backend: Backend::Makemkv,
        makemkv_exe: Some(exe),
        ..Default::default()
    };
    let a = analyze_source_options(
        &runner,
        Path::new("ffprobe"),
        &root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap();
    assert_eq!(a.titles.len(), 2);
    assert_eq!(*runner.probe_calls.lock().unwrap(), 0);
}

#[test]
fn forced_backend_without_binary_falls_back_with_a_warning() {
    let root = bluray_folder("mkv-missing");
    struct Failing;
    impl ProcessRunner for Failing {
        fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
            Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "libaacs: no valid AACS key".into(),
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
    let options = AnalyzeOptions {
        backend: Backend::Makemkv,
        makemkv_exe: None,
        ..Default::default()
    };
    let err = analyze_source_options(
        &Failing,
        Path::new("ffprobe"),
        &root,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap_err();
    assert!(matches!(err, SourceError::BlurayProtected { .. }));
}

#[test]
fn disc_index_needs_a_letter() {
    assert_eq!(drive_index(&[], "E:"), None);
}
