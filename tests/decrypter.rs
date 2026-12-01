//! Background decrypters: process matching, status fields, `disc.inf`.

mod common;

use std::sync::Mutex;

use plattenbau_core::bluray::decrypter::{self, DecrypterKind};
use plattenbau_core::bluray::keydb::KeydbSummary;
use plattenbau_core::bluray::{BlurayCapability, BlurayStatus, inspect};
use plattenbau_core::drives::running_decrypters;
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};

struct Tasklist {
    stdout: String,
    broken: bool,
    calls: Mutex<Vec<String>>,
}

impl Tasklist {
    fn ok(stdout: &str) -> Self {
        Self {
            stdout: stdout.into(),
            broken: false,
            calls: Mutex::new(Vec::new()),
        }
    }

    fn failed() -> Self {
        Self {
            stdout: String::new(),
            broken: true,
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ProcessRunner for Tasklist {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.calls
            .lock()
            .unwrap()
            .push(spec.program.to_string_lossy().into_owned());
        if self.broken {
            return Err(ProcessError::Start {
                program: "tasklist".into(),
                source: std::io::Error::new(std::io::ErrorKind::NotFound, "weg"),
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: self.stdout.clone(),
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
fn matches_known_process_names_case_insensitively() {
    let listed = decrypter::parse_tasklist(
        "\"AnyDVD.exe\",\"1234\",\"Console\",\"1\",\"10.000 K\"\n\
         \"Passkey.exe\",\"2\",\"Console\",\"1\",\"1.000 K\"\n\
         \"passkey_pro.exe\",\"3\",\"Console\",\"1\",\"1.000 K\"\n\
         \"Xreveal.exe\",\"4\",\"Console\",\"1\",\"1.000 K\"\n\
         \"DVDFabPasskey.exe\",\"5\",\"Console\",\"1\",\"1.000 K\"\n",
    );
    let kinds: Vec<DecrypterKind> = listed.iter().map(|d| d.kind).collect();
    assert_eq!(
        kinds,
        vec![
            DecrypterKind::AnyDvd,
            DecrypterKind::Passkey,
            DecrypterKind::Passkey,
            DecrypterKind::Xreveal,
            DecrypterKind::Dvdfab,
        ]
    );
    assert_eq!(listed[0].process, "AnyDVD.exe");
}

#[test]
fn ignores_unrelated_and_near_miss_processes() {
    let listed = decrypter::parse_tasklist(
        "\"explorer.exe\",\"1\",\"Console\",\"1\",\"1 K\"\n\
         \"notpasskey.exe\",\"2\",\"Console\",\"1\",\"1 K\"\n\
         \"ffmpeg.exe\",\"3\",\"Console\",\"1\",\"1 K\"\n",
    );
    assert!(listed.is_empty());
}

#[test]
fn tolerant_against_odd_csv_rows() {
    let listed = decrypter::parse_tasklist(
        "Kein CSV hier\n\
         \n\
         \"anydvd.exe\"\n\
         \"xreveal.exe\",\"2\",\"Console\",\"1\",\"1 K\"\n",
    );
    assert_eq!(listed.len(), 2);
}

#[test]
fn running_asks_tasklist_and_maps_rows() {
    let runner = Tasklist::ok("\"anydvd.exe\",\"1\",\"Console\",\"1\",\"1 K\"\n");
    let found = running_decrypters(&runner);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, DecrypterKind::AnyDvd);
    assert_eq!(*runner.calls.lock().unwrap(), vec!["tasklist"]);
}

#[test]
fn tasklist_failure_yields_empty_list() {
    assert!(running_decrypters(&Tasklist::failed()).is_empty());
    assert!(running_decrypters(&Tasklist::failed()).is_empty());
}

#[test]
fn kind_labels_are_plain_language() {
    assert_eq!(DecrypterKind::AnyDvd.label(), "AnyDVD HD");
    assert_eq!(DecrypterKind::Passkey.label(), "DVDFab Passkey");
    assert_eq!(DecrypterKind::Xreveal.label(), "Xreveal");
    assert_eq!(DecrypterKind::Dvdfab.label(), "DVDFab");
}

fn capability() -> BlurayCapability {
    BlurayCapability {
        libbluray: true,
        aacs_dll: None,
        bdplus_dll: None,
        keydb: KeydbSummary::default(),
        bdplus_vm: false,
        bdplus_tables: 0,
    }
}

#[test]
fn status_lists_decrypters_and_adds_hint() {
    let found = vec![decrypter::Decrypter {
        kind: DecrypterKind::Xreveal,
        process: "Xreveal.exe".into(),
    }];
    let status = BlurayStatus::from_capability(capability()).with_decrypters(found);
    assert_eq!(status.decrypters.len(), 1);
    assert_eq!(status.decrypters[0].kind, DecrypterKind::Xreveal);
    assert!(
        status
            .hints
            .iter()
            .any(|h| h.contains("Hintergrund-Entschlüsseler"))
    );
}

#[test]
fn status_without_decrypters_has_no_hint() {
    let status = BlurayStatus::from_capability(capability()).with_decrypters(Vec::new());
    assert!(status.decrypters.is_empty());
    assert!(
        !status
            .hints
            .iter()
            .any(|h| h.contains("Hintergrund-Entschlüsseler"))
    );
}

#[test]
fn disc_inf_is_only_read_in_the_root() {
    let root = common::scratch_dir("decrypter-disc-inf");
    std::fs::create_dir_all(root.join("BDMV")).unwrap();
    std::fs::write(root.join("disc.inf"), "playlists=1").unwrap();
    assert!(inspect(&root).has_disc_inf);

    let sub = root.join("BDMV");
    std::fs::write(sub.join("disc.inf"), "playlists=1").unwrap();
    let plain = common::scratch_dir("decrypter-disc-inf-sub");
    std::fs::create_dir_all(plain.join("BDMV")).unwrap();
    std::fs::write(plain.join("BDMV/disc.inf"), "playlists=1").unwrap();
    assert!(!inspect(&plain).has_disc_inf);
}
