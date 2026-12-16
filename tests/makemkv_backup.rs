//! MakeMKV full-disc backup: command, progress, summary, cleanup and checks.

mod common;

use std::path::PathBuf;
use std::sync::Mutex;

use plattenbau_core::bluray::makemkv::{
    Makemkv, MakemkvError, RobotEvent, backup, backup_command, backup_progress, backup_summary,
    looks_like_backup, parse_robot, rip_progress,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};

fn tool() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let d = common::scratch_dir(&format!("mkv-backup-tool-{n}"));
    std::fs::create_dir_all(&d).unwrap();
    let exe = d.join("makemkvcon64.exe");
    std::fs::write(&exe, b"x").unwrap();
    exe
}

#[derive(Default)]
struct Fake {
    lines: Vec<&'static str>,
    exit_code: i32,
    cancelled: bool,
    /// Write a `BDMV/index.bdmv` into the destination folder.
    write_structure: bool,
    /// Stop after writing `BDMV/STREAM/00000.m2ts` and before the index.
    write_partial: bool,
    calls: Mutex<Vec<Vec<String>>>,
}

impl ProcessRunner for Fake {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }

    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        self.calls.lock().unwrap().push(a.clone());
        let dest = PathBuf::from(a.last().unwrap());
        if self.write_partial {
            std::fs::create_dir_all(dest.join("BDMV/STREAM")).unwrap();
            std::fs::write(dest.join("BDMV/STREAM/00000.m2ts"), b"partial").unwrap();
        }
        if self.write_structure {
            std::fs::create_dir_all(dest.join("BDMV")).unwrap();
            std::fs::write(dest.join("BDMV/index.bdmv"), b"index").unwrap();
        }
        for line in &self.lines {
            on_line(line);
        }
        Ok(ProcessOutput {
            exit_code: (!self.cancelled).then_some(self.exit_code),
            cancelled: self.cancelled,
            ..Default::default()
        })
    }
}

fn dest(name: &str) -> PathBuf {
    common::scratch_dir(name).join("backup")
}

fn makemkv() -> Makemkv {
    Makemkv { exe: tool() }
}

#[test]
fn backup_command_has_robot_decrypt_and_destination_in_order() {
    let exe = tool();
    let out = PathBuf::from("/tmp/backup-ziel");
    let cmd = backup_command(&exe, 1, &out);
    assert_eq!(cmd.program, exe);
    assert_eq!(
        cmd.args_lossy(),
        vec![
            "--robot".to_string(),
            "--messages=-all,+5027,+5032,+5033,+5034,+5035".to_string(),
            "backup".to_string(),
            "--decrypt".to_string(),
            "disc:1".to_string(),
            out.to_string_lossy().into_owned(),
        ]
    );
}

#[test]
fn backup_and_rip_share_the_progress_parser() {
    for (line, want) in [
        ("PRGV:32768,16384,65536", Some(0.25)),
        ("PRGV:65536,65536,65536", Some(1.0)),
        ("PRGV:0,0,100", Some(0.0)),
        ("PRGV:0,0,0", None),
        ("MSG:5000,0,1,\"Hallo\"", None),
    ] {
        assert_eq!(backup_progress(line), want, "backup: {line}");
        assert_eq!(rip_progress(line), want, "rip: {line}");
    }
}

#[test]
fn backup_summary_sums_title_sizes() {
    let events = parse_robot(
        "TINFO:0,10,0,\"1000\"\n\
         TINFO:0,2,0,\"Film\"\n\
         TINFO:1,10,0,\"2500\"\n",
    );
    assert_eq!(backup_summary(&events), Some(3500));
    assert_eq!(backup_summary(&[]), None);
    assert_eq!(backup_summary(&parse_robot("TINFO:0,2,0,\"Film\"\n")), None);
    assert_eq!(
        backup_summary(&parse_robot("TINFO:0,10,0,\"kaputt\"\n")),
        None
    );
}

#[test]
fn looks_like_backup_accepts_bdmv_and_dvd_structures() {
    let bd = common::scratch_dir("mkv-backup-bd");
    std::fs::create_dir_all(bd.join("BDMV")).unwrap();
    assert!(!looks_like_backup(&bd));
    std::fs::write(bd.join("BDMV/index.bdmv"), b"x").unwrap();
    assert!(looks_like_backup(&bd));

    let dvd = common::scratch_dir("mkv-backup-dvd");
    std::fs::create_dir_all(dvd.join("VIDEO_TS")).unwrap();
    assert!(!looks_like_backup(&dvd));
    std::fs::write(dvd.join("VIDEO_TS/VIDEO_TS.IFO"), b"x").unwrap();
    assert!(looks_like_backup(&dvd));

    let empty = common::scratch_dir("mkv-backup-empty");
    assert!(!looks_like_backup(&empty));
}

#[test]
fn backup_streams_progress_and_returns_robot_events() {
    let f = Fake {
        exit_code: 0,
        write_structure: true,
        lines: vec![
            "PRGV:16384,0,65536",
            "MSG:5000,0,1,\"Sicherung läuft\"",
            "PRGV:65536,65536,65536",
        ],
        ..Default::default()
    };
    let target = dest("mkv-backup-ok");
    let mut progress = Vec::new();
    let events = backup(
        &f,
        &makemkv(),
        1,
        &target,
        |p| progress.push(p),
        CancelToken::new(),
    )
    .unwrap();
    assert_eq!(progress, vec![0.25, 1.0]);
    assert!(events.contains(&RobotEvent::Message("Sicherung läuft".into())));
    assert!(looks_like_backup(&target));
    let calls = f.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][2], "backup");
    assert_eq!(calls[0][3], "--decrypt");
    assert_eq!(calls[0][4], "disc:1");
    assert_eq!(calls[0][5], target.to_string_lossy());
}

#[test]
fn backup_failure_uses_the_last_robot_message_and_removes_its_own_folder() {
    let f = Fake {
        exit_code: 1,
        write_partial: true,
        lines: vec![
            "MSG:1005,0,1,\"MakeMKV v1.17.7 started\"",
            "MSG:5021,260,1,\"Evaluation period has expired.\"",
        ],
        ..Default::default()
    };
    let target = dest("mkv-backup-fail");
    let err = backup(&f, &makemkv(), 2, &target, |_| {}, CancelToken::new()).unwrap_err();
    assert!(matches!(err, MakemkvError::Failed(_)), "{err:?}");
    assert!(err.to_string().contains("Evaluation period has expired."));
    assert!(!target.exists());
}

#[test]
fn exit_zero_without_a_structure_is_incomplete_and_cleaned_up() {
    let f = Fake {
        exit_code: 0,
        write_partial: true,
        lines: vec!["PRGV:65536,65536,65536"],
        ..Default::default()
    };
    let target = dest("mkv-backup-incomplete");
    let err = backup(&f, &makemkv(), 1, &target, |_| {}, CancelToken::new()).unwrap_err();
    assert!(matches!(err, MakemkvError::Incomplete), "{err:?}");
    assert!(err.to_string().contains("unvollständig"), "{err}");
    assert!(!target.exists());
}

#[test]
fn cancellation_kills_and_removes_only_the_new_folder() {
    let f = Fake {
        exit_code: 0,
        write_partial: true,
        cancelled: true,
        ..Default::default()
    };
    let target = dest("mkv-backup-cancel");
    let err = backup(&f, &makemkv(), 1, &target, |_| {}, CancelToken::new()).unwrap_err();
    assert!(matches!(err, MakemkvError::Cancelled), "{err:?}");
    assert!(!target.exists());
}

#[test]
fn existing_folders_are_never_deleted() {
    let f = Fake {
        exit_code: 1,
        write_partial: true,
        lines: vec!["MSG:5021,260,1,\"Fehler\""],
        ..Default::default()
    };
    let root = common::scratch_dir("mkv-backup-existing");
    let empty = root.join("leer");
    std::fs::create_dir_all(&empty).unwrap();
    let err = backup(&f, &makemkv(), 1, &empty, |_| {}, CancelToken::new()).unwrap_err();
    assert!(matches!(err, MakemkvError::Failed(_)));
    assert!(empty.is_dir(), "existing empty folder stays");
    assert_eq!(
        std::fs::read_dir(&empty).unwrap().count(),
        0,
        "incomplete output is removed"
    );

    let full = root.join("belegt");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("wichtig.txt"), b"bleibt").unwrap();
    let err = backup(&f, &makemkv(), 1, &full, |_| {}, CancelToken::new()).unwrap_err();
    assert!(err.to_string().contains("nicht leer"), "{err}");
    assert_eq!(std::fs::read(full.join("wichtig.txt")).unwrap(), b"bleibt");
}

#[test]
fn existing_folder_is_not_deleted_on_cancel() {
    let tok = CancelToken::new();
    tok.cancel();
    let f = Fake {
        cancelled: true,
        ..Default::default()
    };
    let root = common::scratch_dir("mkv-backup-existing-cancel");
    let target = root.join("vorhanden");
    std::fs::create_dir_all(&target).unwrap();
    let err = backup(&f, &makemkv(), 1, &target, |_| {}, tok).unwrap_err();
    assert!(matches!(err, MakemkvError::Cancelled), "{err:?}");
    assert!(target.is_dir());
}

#[test]
fn backup_destination_must_be_a_path_not_a_file() {
    let f = Fake::default();
    let root = common::scratch_dir("mkv-backup-file");
    let path = root.join("datei");
    std::fs::write(&path, b"x").unwrap();
    let err = backup(&f, &makemkv(), 1, &path, |_| {}, CancelToken::new()).unwrap_err();
    assert!(matches!(err, MakemkvError::Failed(_)), "{err:?}");
    assert!(path.is_file());
    assert!(f.calls.lock().unwrap().is_empty());
}

/// Das Disc-Backup liest immer ein Laufwerk. Eine Quelle, die keinem
/// gemeldeten Laufwerk entspricht (Ordner auf der Festplatte), darf nicht
/// stillschweigend die Disc im ersten Laufwerk sichern.
#[test]
fn backup_drive_is_only_the_one_of_the_source() {
    use plattenbau_core::bluray::makemkv::{backup_drive_for, parse_robot};
    let events = parse_robot(
        "DRV:0,2,999,1,\"HL-DT-ST BD-RE WH16NS40\",\"E:\",\"\"\n\
DRV:1,2,999,1,\"Virtual Drive\",\"F:\",\"\"\n",
    );
    assert_eq!(
        backup_drive_for(&events, std::path::Path::new("F:\\")),
        Ok(1)
    );
    assert_eq!(backup_drive_for(&events, std::path::Path::new("e:")), Ok(0));
    let err = backup_drive_for(&events, std::path::Path::new("D:\\Rips\\Film")).unwrap_err();
    assert!(err.contains("Laufwerk"), "{err}");
    assert!(backup_drive_for(&events, std::path::Path::new("Rips/Film")).is_err());
}
