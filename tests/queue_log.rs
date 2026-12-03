//! The job log must say where data goes *now*: while a disc is read before an
//! encode, nothing lands in the archive yet (the series folder only appears
//! with the first encoded file).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::export::ProgressSink;
use plattenbau_core::process::CancelToken;
use plattenbau_core::queue::{Job, JobExecutor, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{Title, TitleInput};

const STAGED: &str = "C:\\AppData\\work\\job-3\\item-0.mkv";
const TARGET: &str = "C:\\Videos\\Serien\\S\\extras\\Extra 1.mkv";

struct Exec;

impl JobExecutor for Exec {
    fn read_item(
        &self,
        _: &Job,
        _: usize,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<(PathBuf, Vec<String>), String> {
        Ok((PathBuf::from(STAGED), Vec::new()))
    }
    fn encode_item(
        &self,
        _: &Job,
        _: usize,
        _: Option<&Path>,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn finish(&self, _: &Job) -> Vec<String> {
        Vec::new()
    }
}

fn run(profile: bool) -> Job {
    let t = Title::empty(
        81,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 81,
        },
    );
    let job = Job::new(
        3,
        "Disc".into(),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: PathBuf::from(TARGET),
            episode: None,
        }],
        profile.then(Default::default),
        None,
    );
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })));
    run_until_idle(q, &Exec, 1);
    q.lock().unwrap().jobs[0].clone()
}

#[test]
fn einlesen_nennt_den_arbeitsordner_und_das_spaetere_ziel() {
    let j = run(true);
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    let read = j
        .log
        .iter()
        .find(|l| l.starts_with("Einlesen Titel 81"))
        .unwrap_or_else(|| panic!("{:?}", j.log));
    assert!(read.contains("Arbeitsordner"), "{read}");
    assert!(read.contains(TARGET), "{read}");
    assert!(!read.contains(&format!("→ {TARGET}")), "{read}");
    assert!(
        j.log.iter().any(|l| l.contains(STAGED)),
        "der echte Ablageort fehlt: {:?}",
        j.log
    );
    assert!(
        j.log
            .iter()
            .any(|l| l.starts_with("Schreiben Titel 81") && l.contains(TARGET)),
        "{:?}",
        j.log
    );
}

#[test]
fn verlustfrei_von_disc_schreibt_direkt_ins_archiv() {
    let j = run(false);
    assert!(
        j.log
            .iter()
            .any(|l| l == &format!("Schreiben Titel 81 → {TARGET}")),
        "{:?}",
        j.log
    );
    assert!(!j.log.iter().any(|l| l.contains("Arbeitsordner")));
}
