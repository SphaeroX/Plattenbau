mod common;

use std::path::PathBuf;

use plattenbau_core::queue::{
    Action, Event, Job, JobItem, JobStatus, Queue, QueueStore, schedule, transition,
};
use plattenbau_core::source::{Title, TitleInput};

fn job(id: u64, from_drive: bool, encode: bool) -> Job {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 100.0;
    Job::new(
        id,
        format!("Job {id}"),
        from_drive,
        vec![JobItem {
            title: t,
            range: None,
            output: PathBuf::from(format!("out{id}.mkv")),
            episode: None,
        }],
        encode.then(plattenbau_core::encode::OutputProfile::default),
        None,
    )
}

#[test]
fn valid_and_invalid_transitions() {
    use JobStatus::*;
    assert_eq!(transition(Waiting, Event::StartRead).unwrap(), Reading);
    assert_eq!(transition(Reading, Event::ReadDone).unwrap(), Staged);
    assert_eq!(transition(Staged, Event::StartEncode).unwrap(), Encoding);
    assert_eq!(transition(Waiting, Event::StartEncode).unwrap(), Encoding);
    assert_eq!(transition(Encoding, Event::EncodeDone).unwrap(), Done);
    assert_eq!(transition(Encoding, Event::Fail).unwrap(), Failed);
    assert_eq!(transition(Reading, Event::Cancel).unwrap(), Cancelled);
    assert_eq!(transition(Failed, Event::Retry).unwrap(), Waiting);
    assert!(transition(Done, Event::StartRead).is_err());
    assert!(transition(Waiting, Event::EncodeDone).is_err());
    assert!(transition(Cancelled, Event::StartEncode).is_err());
}

#[test]
fn drive_jobs_with_a_profile_are_read_first_folder_jobs_encode_directly() {
    assert!(job(1, true, true).needs_staging());
    assert!(
        !job(2, true, false).needs_staging(),
        "remux from disc goes straight to the archive"
    );
    assert!(!job(3, false, true).needs_staging());
}

#[test]
fn reading_the_next_disc_runs_parallel_to_encoding() {
    let mut q = Queue {
        jobs: vec![job(1, true, true), job(2, true, true)],
        ..Default::default()
    };
    let a = schedule(&q, 1);
    assert_eq!(a, vec![Action::StartRead(1)], "one drive reader at a time");
    q.jobs[0].status = JobStatus::Staged;
    let a = schedule(&q, 1);
    assert!(a.contains(&Action::StartEncode(1)));
    assert!(a.contains(&Action::StartRead(2)));
    q.jobs[0].status = JobStatus::Encoding;
    q.jobs[1].status = JobStatus::Staged;
    assert!(schedule(&q, 1).is_empty(), "max one encode");
    assert_eq!(schedule(&q, 2), vec![Action::StartEncode(2)]);
}

#[test]
fn order_pause_and_folder_jobs() {
    let mut q = Queue {
        jobs: vec![job(1, false, true), job(2, false, false)],
        ..Default::default()
    };
    assert_eq!(schedule(&q, 1), vec![Action::StartEncode(1)]);
    q.move_job(2, -1);
    assert_eq!(q.jobs[0].id, 2);
    assert_eq!(schedule(&q, 1), vec![Action::StartEncode(2)]);
    q.paused = true;
    assert!(schedule(&q, 1).is_empty());
}

#[test]
fn overall_progress_and_counts() {
    let mut q = Queue {
        jobs: vec![job(1, false, false), job(2, false, false)],
        ..Default::default()
    };
    q.jobs[0].status = JobStatus::Done;
    q.jobs[1].status = JobStatus::Encoding;
    q.jobs[1].item_percent = 50.0;
    assert!((q.overall_percent() - 75.0).abs() < 0.01);
    assert_eq!(q.next_id(), 3);
}

#[test]
fn queue_survives_a_restart_and_interrupted_jobs_resume() {
    let dir = common::scratch_dir("queue-store");
    let store = QueueStore::new(dir.join("queue.json"));
    let mut q = Queue {
        jobs: vec![
            job(1, true, true),
            job(2, false, true),
            job(3, false, false),
        ],
        ..Default::default()
    };
    q.jobs[0].status = JobStatus::Reading;
    q.jobs[1].status = JobStatus::Encoding;
    q.jobs[2].status = JobStatus::Done;
    store.save(&q).unwrap();

    let loaded = store.load().unwrap();
    assert_eq!(loaded.jobs.len(), 3);
    assert_eq!(
        loaded.jobs[0].status,
        JobStatus::Waiting,
        "interrupted read restarts"
    );
    assert_eq!(
        loaded.jobs[1].status,
        JobStatus::Waiting,
        "interrupted encode restarts"
    );
    assert_eq!(loaded.jobs[2].status, JobStatus::Done);
    assert_eq!(loaded.jobs[0].items[0].output, PathBuf::from("out1.mkv"));
}

#[test]
fn missing_store_is_an_empty_queue() {
    let dir = common::scratch_dir("queue-store-empty");
    let q = QueueStore::new(dir.join("queue.json")).load().unwrap();
    assert!(q.jobs.is_empty());
}

#[test]
fn remove_and_retry() {
    let mut q = Queue {
        jobs: vec![job(1, false, false), job(2, false, false)],
        ..Default::default()
    };
    q.jobs[1].status = JobStatus::Failed;
    q.jobs[1].error = Some("kaputt".into());
    assert!(q.retry(2));
    assert_eq!(q.jobs[1].status, JobStatus::Waiting);
    assert!(q.jobs[1].error.is_none());
    assert!(q.remove(1));
    assert_eq!(q.jobs.len(), 1);
    assert!(!q.remove(99));
}

// --- Task_39: tidy up finished jobs ---

#[test]
fn remove_finished_entfernt_nur_fertige() {
    use JobStatus::*;
    let statuses = [Done, Waiting, Encoding, Failed, Cancelled, Done, Staged];
    let mut q = Queue {
        jobs: statuses
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut j = job(i as u64 + 1, false, false);
                j.status = *s;
                j
            })
            .collect(),
        ..Default::default()
    };
    let removed: Vec<u64> = q.remove_finished().iter().map(|j| j.id).collect();
    assert_eq!(
        removed,
        vec![1, 6],
        "Fehler und Abgebrochene bleiben für „Erneut“"
    );
    let left: Vec<(u64, JobStatus)> = q.jobs.iter().map(|j| (j.id, j.status)).collect();
    assert_eq!(
        left,
        vec![
            (2, Waiting),
            (3, Encoding),
            (4, Failed),
            (5, Cancelled),
            (7, Staged)
        ],
        "Reihenfolge der übrigen bleibt"
    );
    assert!(q.remove_finished().is_empty());
}

#[test]
fn remove_finished_laesst_archivdateien_liegen() {
    let dir = common::scratch_dir("queue-remove-finished");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let archived = dir.join("Serie (2003) - S01E01.mkv");
    std::fs::write(&archived, b"archiv").unwrap();
    let mut j = job(1, false, false);
    j.items[0].output = archived.clone();
    j.status = JobStatus::Done;
    let mut q = Queue {
        jobs: vec![j],
        ..Default::default()
    };
    let removed = q.remove_finished();
    for r in &removed {
        plattenbau_core::queue::remove_job_work(r);
    }
    assert_eq!(removed.len(), 1);
    assert_eq!(std::fs::read(&archived).unwrap(), b"archiv");
}

#[test]
fn overall_progress_ignores_jobs_finished_before_a_restart() {
    let dir = common::scratch_dir("queue-store-batch");
    let store = QueueStore::new(dir.join("queue.json"));
    let mut q = Queue {
        jobs: vec![
            job(1, false, false),
            job(2, false, false),
            job(3, false, false),
        ],
        ..Default::default()
    };
    q.jobs[0].status = JobStatus::Done;
    q.jobs[1].status = JobStatus::Done;
    store.save(&q).unwrap();

    let mut loaded = store.load().unwrap();
    assert!(
        loaded.overall_percent().abs() < 0.01,
        "only the waiting job counts, got {}",
        loaded.overall_percent()
    );
    loaded.jobs[2].status = JobStatus::Encoding;
    loaded.jobs[2].item_percent = 50.0;
    assert!((loaded.overall_percent() - 50.0).abs() < 0.01);
}

#[test]
fn a_new_job_on_an_idle_queue_starts_a_new_round() {
    let mut q = Queue::default();
    q.add(job(1, false, false));
    q.jobs[0].status = JobStatus::Done;
    assert!((q.overall_percent() - 100.0).abs() < 0.01);

    // Idle again: the next job starts from zero instead of 50 %.
    q.add(job(2, false, false));
    assert!(q.overall_percent().abs() < 0.01);

    // Added while job 2 still runs: job 2 keeps counting once it is done.
    q.jobs[1].status = JobStatus::Encoding;
    q.add(job(3, false, false));
    q.jobs[1].status = JobStatus::Done;
    assert!((q.overall_percent() - 50.0).abs() < 0.01);
}

#[test]
fn queue_without_finished_jobs_of_this_round_counts_open_ones() {
    let mut q = Queue::default();
    q.add(job(1, false, false));
    q.jobs[0].status = JobStatus::Failed;
    // A failed job from an earlier round that is retried counts again.
    q.add(job(2, false, false));
    q.jobs[1].status = JobStatus::Done;
    assert!((q.overall_percent() - 100.0).abs() < 0.01);
    assert!(q.retry(1));
    assert!((q.overall_percent() - 50.0).abs() < 0.01);
}
