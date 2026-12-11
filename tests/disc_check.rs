//! Before a step reads from the drive, the disc in it must be the one the
//! job was queued from (its volume label). Otherwise title N of another disc
//! would land in the archive under the episode names of the first one.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use plattenbau_core::drives::{DriveError, DriveInfo, DriveProvider, disc_label};
use plattenbau_core::export::ProgressSink;
use plattenbau_core::process::CancelToken;
use plattenbau_core::queue::{Job, JobExecutor, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{Title, TitleInput};

const QUEUED: &str = "TWO_AND_A_HALF_MEN_S12_DISC_1";

struct Drives(Vec<DriveInfo>);

impl DriveProvider for Drives {
    fn list(&self) -> Vec<DriveInfo> {
        self.0.clone()
    }
    fn eject(&self, _: &str) -> Result<(), DriveError> {
        Ok(())
    }
}

fn drive(label: Option<&str>, has_media: bool) -> Drives {
    Drives(vec![DriveInfo {
        letter: "E:".into(),
        path: PathBuf::from("E:\\"),
        label: label.map(str::to_string),
        has_media,
    }])
}

struct Exec {
    drives: Drives,
    reads: AtomicUsize,
    encodes: AtomicUsize,
}

impl JobExecutor for Exec {
    fn read_item(
        &self,
        _: &Job,
        _: usize,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<(PathBuf, Vec<String>), String> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok((PathBuf::from("C:\\work\\item-0.mkv"), Vec::new()))
    }
    fn encode_item(
        &self,
        _: &Job,
        _: usize,
        _: Option<&Path>,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<Vec<String>, String> {
        self.encodes.fetch_add(1, Ordering::SeqCst);
        Ok(Vec::new())
    }
    fn finish(&self, _: &Job) -> Vec<String> {
        Vec::new()
    }
    fn drives(&self) -> &dyn DriveProvider {
        &self.drives
    }
}

fn job(profile: bool, label: Option<&str>) -> Job {
    let t = Title::empty(
        11,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 11,
        },
    );
    let mut j = Job::new(
        3,
        "Two and a Half Men – Staffel 12, Disc 1".into(),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: PathBuf::from("D:\\Serien\\S12E02.mkv"),
            episode: None,
        }],
        profile.then(Default::default),
        None,
    );
    j.disc_label = label.map(str::to_string);
    j
}

fn run(job: Job, drives: Drives) -> (Job, usize, usize) {
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })));
    let exec = Exec {
        drives,
        reads: AtomicUsize::new(0),
        encodes: AtomicUsize::new(0),
    };
    run_until_idle(q, &exec, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    (
        j,
        exec.reads.load(Ordering::SeqCst),
        exec.encodes.load(Ordering::SeqCst),
    )
}

#[test]
fn richtige_disc_wird_gelesen() {
    let (j, reads, encodes) = run(job(true, Some(QUEUED)), drive(Some(QUEUED), true));
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert_eq!((reads, encodes), (1, 1));
}

#[test]
fn andere_disc_liest_nichts_und_nennt_beide_namen() {
    let (j, reads, _) = run(job(true, Some(QUEUED)), drive(Some("FRIENDS_S1_D2"), true));
    assert_eq!(j.status, JobStatus::Failed);
    assert_eq!(reads, 0);
    let err = j.error.unwrap_or_default();
    assert!(
        err.contains(QUEUED) && err.contains("FRIENDS_S1_D2"),
        "{err}"
    );
    assert!(err.contains("Erneut"), "{err}");
    assert!(
        j.log.last().is_some_and(|l| l.contains(&err)),
        "{:#?}",
        j.log
    );
    assert!(
        j.log.iter().all(|l| !l.starts_with("Einlesen")),
        "{:#?}",
        j.log
    );
}

#[test]
fn ohne_disc_liest_nichts() {
    let (j, reads, _) = run(job(true, Some(QUEUED)), drive(None, false));
    assert_eq!(j.status, JobStatus::Failed);
    assert_eq!(reads, 0);
    let err = j.error.unwrap_or_default();
    assert!(err.contains("keine Disc") && err.contains(QUEUED), "{err}");
    assert!(err.contains("Erneut"), "{err}");
}

#[test]
fn verlustfrei_direkt_von_der_disc_wird_ebenso_geprueft() {
    let (j, _, encodes) = run(job(false, Some(QUEUED)), drive(Some("ANDERE"), true));
    assert_eq!(j.status, JobStatus::Failed);
    assert_eq!(encodes, 0);
}

#[test]
fn kodieren_aus_der_zwischendatei_braucht_die_disc_nicht() {
    let mut j = job(true, Some(QUEUED));
    j.staged = vec![Some(PathBuf::from("C:\\work\\item-0.mkv"))];
    j.read_next = 1;
    j.status = JobStatus::Staged;
    let (j, reads, encodes) = run(j, drive(None, false));
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert_eq!((reads, encodes), (0, 1));
}

#[test]
fn alte_auftraege_ohne_label_werden_nicht_geprueft() {
    let (j, reads, _) = run(job(true, None), drive(Some("ANDERE"), true));
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert_eq!(reads, 1);
}

#[test]
fn unbekanntes_label_wird_nicht_geprueft() {
    let (j, reads, _) = run(job(true, Some(QUEUED)), drive(None, true));
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert_eq!(reads, 1);
    let (j, reads, _) = run(job(true, Some(QUEUED)), Drives(Vec::new()));
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert_eq!(reads, 1);
}

#[test]
fn label_beim_einreihen() {
    let d = drive(Some(QUEUED), true);
    assert_eq!(disc_label(&d, Path::new("E:\\")).as_deref(), Some(QUEUED));
    assert_eq!(disc_label(&d, Path::new("e:")).as_deref(), Some(QUEUED));
    assert_eq!(disc_label(&d, Path::new("F:\\")), None);
    assert_eq!(disc_label(&drive(None, true), Path::new("E:\\")), None);
}

#[test]
fn auftrag_vom_laufwerk_merkt_sich_das_label() {
    let mut j = job(true, None);
    j.remember_disc(&drive(Some(QUEUED), true));
    assert_eq!(j.disc_label.as_deref(), Some(QUEUED));

    // Not from the drive (folder, image): nothing to remember.
    let mut j = job(true, None);
    j.from_drive = false;
    j.remember_disc(&drive(Some(QUEUED), true));
    assert_eq!(j.disc_label, None);
}
