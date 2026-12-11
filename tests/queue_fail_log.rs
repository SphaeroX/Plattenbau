//! The error a job ends with also ends its log: the check for free space
//! before an encode failed only in the red box, while the log still showed
//! an older error (0.6.7, „Freier Speicherplatz … konnte nicht ermittelt
//! werden“).

use std::path::PathBuf;

use plattenbau_core::queue::{Job, JobItem, JobStatus, Queue};
use plattenbau_core::source::{Title, TitleInput};

fn job() -> Job {
    let mut j = Job::new(
        3,
        "Disc".into(),
        true,
        vec![JobItem {
            title: Title::empty(
                1,
                TitleInput::DvdTitle {
                    path: PathBuf::from("E:\\"),
                    title: 1,
                },
            ),
            range: None,
            output: PathBuf::from("D:\\Serien\\S12E01.mkv"),
            episode: None,
        }],
        Some(Default::default()),
        None,
    );
    j.status = JobStatus::Encoding;
    j.log = vec!["  Fehler: FFmpeg meldet einen Fehler: End of file".into()];
    j
}

#[test]
fn fehler_vor_dem_start_steht_als_letzte_protokollzeile() {
    let mut q = Queue {
        jobs: vec![job()],
        paused: false,
    };
    let msg = "Nicht genug Speicherplatz auf dem Ziel: benötigt ca. 2.0 GB (+ 1 GB Reserve), frei 0.5 GB.";
    assert!(q.fail(3, msg));
    let j = &q.jobs[0];
    assert_eq!(j.status, JobStatus::Failed);
    assert_eq!(j.error.as_deref(), Some(msg));
    assert!(
        j.log.last().is_some_and(|l| l.contains(msg)),
        "{:#?}",
        j.log
    );
}

#[test]
fn unbekannter_auftrag_wird_nicht_angefasst() {
    let mut q = Queue::default();
    assert!(!q.fail(9, "x"));
}
