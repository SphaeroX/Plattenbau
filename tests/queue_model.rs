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
