//! Queue robustness: no run may clobber a newer one, the drive is used by one reader,
//! leftovers are cleaned up and every step leaves a trace in the log.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use plattenbau_core::applog::EventLog;
use plattenbau_core::encode::OutputProfile;
use plattenbau_core::export::ProgressSink;
use plattenbau_core::process::CancelToken;
use plattenbau_core::queue::{
    Action, Job, JobExecutor, JobItem, JobStatus, LoggingExecutor, Queue, QueueStore, claim,
    execute_action, job_work_dir, remove_stale_work_dirs,
};
use plattenbau_core::source::{Title, TitleInput};

fn item(input: TitleInput, output: &str) -> JobItem {
    JobItem {
        title: Title::empty(1, input),
        range: None,
        output: PathBuf::from(output),
        episode: None,
    }
}

fn file_item(n: u32) -> JobItem {
    item(
        TitleInput::File {
            path: PathBuf::from(format!("C:\\quelle\\{n}.mkv")),
        },
        &format!("G:\\Archiv\\{n}.mkv"),
    )
}

fn disc_item(drive: &str) -> JobItem {
    item(
        TitleInput::DvdTitle {
            path: PathBuf::from(drive),
            title: 1,
        },
        "G:\\Archiv\\a.mkv",
    )
}

fn folder_job(id: u64, items: usize) -> Job {
    Job::new(
        id,
        format!("Job {id}"),
        false,
        (1..=items as u32).map(file_item).collect(),
        None,
        None,
    )
}

fn leak(jobs: Vec<Job>) -> &'static Mutex<Queue> {
    Box::leak(Box::new(Mutex::new(Queue {
        jobs,
        paused: false,
    })))
}

fn status(q: &Mutex<Queue>, id: u64) -> JobStatus {
    q.lock()
        .unwrap()
        .jobs
        .iter()
        .find(|j| j.id == id)
        .unwrap()
        .status
}

type Hook = Box<dyn Fn(usize) -> Result<(), String> + Send + Sync>;

/// Executor whose behaviour per item is scripted by the test.
struct Scripted {
    calls: AtomicUsize,
    finished: AtomicUsize,
    on_item: Hook,
}

impl Scripted {
    fn new(on_item: Hook) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            finished: AtomicUsize::new(0),
            on_item,
        }
    }
}

impl JobExecutor for Scripted {
    fn read_item(
        &self,
        _: &Job,
        idx: usize,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<PathBuf, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.on_item)(idx).map(|_| PathBuf::from(format!("work/item-{idx}.mkv")))
    }
    fn encode_item(
        &self,
        _: &Job,
        idx: usize,
        _: Option<&Path>,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.on_item)(idx)
    }
    fn finish(&self, _: &Job) -> Vec<String> {
        self.finished.fetch_add(1, Ordering::SeqCst);
        vec!["Poster fehlt".into()]
    }
}

fn notify() -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(|| {})
}

#[test]
fn cancel_followed_by_retry_is_not_overwritten_by_the_ending_run() {
    let q = leak(vec![folder_job(1, 1)]);
    let token = CancelToken::new();
    let t2 = token.clone();
    // While FFmpeg is being killed, the user already clicked "Abbrechen" and "Erneut".
    let exec = Scripted::new(Box::new(move |_| {
        t2.cancel();
        let mut g = q.lock().unwrap();
        g.job_mut(1).unwrap().status = JobStatus::Cancelled;
        assert!(g.retry(1));
        Err("Der Export wurde abgebrochen.".into())
    }));
    execute_action(q, Action::StartEncode(1), &exec, &token, notify());
    assert_eq!(status(q, 1), JobStatus::Waiting, "the retry must survive");
    assert!(q.lock().unwrap().jobs[0].error.is_none());
}

#[test]
fn plain_cancel_ends_as_cancelled() {
    let q = leak(vec![folder_job(1, 1)]);
    let token = CancelToken::new();
    let t2 = token.clone();
    let exec = Scripted::new(Box::new(move |_| {
        t2.cancel();
        Err("Der Export wurde abgebrochen.".into())
    }));
    execute_action(q, Action::StartEncode(1), &exec, &token, notify());
    assert_eq!(status(q, 1), JobStatus::Cancelled);
}

#[test]
fn a_run_stops_as_soon_as_its_job_no_longer_belongs_to_it() {
    let q = leak(vec![folder_job(1, 3)]);
    // After the first item somebody else put the job back to "waiting".
    let exec = Scripted::new(Box::new(move |_| {
        q.lock().unwrap().job_mut(1).unwrap().status = JobStatus::Waiting;
        Ok(())
    }));
    execute_action(
        q,
        Action::StartEncode(1),
        &exec,
        &CancelToken::new(),
        notify(),
    );
    assert_eq!(exec.calls.load(Ordering::SeqCst), 1, "no further items");
    assert_eq!(exec.finished.load(Ordering::SeqCst), 0, "no finishing step");
    assert_eq!(status(q, 1), JobStatus::Waiting);
    assert_eq!(
        q.lock().unwrap().jobs[0].encode_next,
        1,
        "finished work counts"
    );
}

#[test]
fn claiming_marks_jobs_as_running_and_leaves_busy_ones_alone() {
    let mut q = Queue {
        jobs: vec![folder_job(1, 1), folder_job(2, 1)],
        paused: false,
    };
    q.jobs[1].item_percent = 40.0;
    // Job 1: its previous run is still winding down.
    let actions = claim(&mut q, 2, &|id| id == 1);
    assert_eq!(actions, vec![Action::StartEncode(2)]);
    assert_eq!(q.jobs[0].status, JobStatus::Waiting);
    assert_eq!(q.jobs[1].status, JobStatus::Encoding);
    assert_eq!(q.jobs[1].item_percent, 0.0);
    // Nothing is started twice.
    assert_eq!(claim(&mut q, 2, &|id| id == 1), vec![]);
    assert_eq!(claim(&mut q, 2, &|_| false), vec![Action::StartEncode(1)]);
    assert_eq!(claim(&mut q, 2, &|_| false), vec![]);
}

#[test]
fn a_claimed_job_is_executed_without_being_released_first() {
    let q = leak(vec![folder_job(1, 2)]);
    let actions = claim(&mut q.lock().unwrap(), 1, &|_| false);
    assert_eq!(status(q, 1), JobStatus::Encoding);
    let exec = Scripted::new(Box::new(|_| Ok(())));
    execute_action(q, actions[0], &exec, &CancelToken::new(), notify());
    assert_eq!(status(q, 1), JobStatus::Done);
    assert_eq!(exec.calls.load(Ordering::SeqCst), 2);
    assert_eq!(exec.finished.load(Ordering::SeqCst), 1);
}

#[test]
fn the_queue_knows_which_source_it_is_reading() {
    let disc = |id, profile: Option<OutputProfile>, status| {
        let mut j = Job::new(
            id,
            "Disc".into(),
            true,
            vec![disc_item("E:\\")],
            profile,
            None,
        );
        j.status = status;
        j
    };
    let q = |job: Job| Queue {
        jobs: vec![job],
        paused: false,
    };
    let profile = Some(OutputProfile::default());

    let reading = q(disc(1, profile.clone(), JobStatus::Reading));
    assert!(reading.reads_from(Path::new("E:\\")));
    assert!(
        reading.reads_from(Path::new("e:")),
        "spelling does not matter"
    );
    assert!(!reading.reads_from(Path::new("F:\\")));

    // Lossless disc jobs read the disc while they "encode".
    assert!(q(disc(1, None, JobStatus::Encoding)).reads_from(Path::new("E:\\")));
    // Compressed disc jobs encode from the work folder: the drive is free again.
    assert!(!q(disc(1, profile.clone(), JobStatus::Encoding)).reads_from(Path::new("E:\\")));
    for idle in [
        JobStatus::Waiting,
        JobStatus::Staged,
        JobStatus::Done,
        JobStatus::Failed,
        JobStatus::Cancelled,
    ] {
        assert!(!q(disc(1, profile.clone(), idle)).reads_from(Path::new("E:\\")));
    }

    // Video files on a data disc: the files live below the drive root.
    let mut files = Job::new(
        2,
        "Daten-Disc".into(),
        true,
        vec![item(
            TitleInput::File {
                path: PathBuf::from("E:\\Filme\\a.mkv"),
            },
            "G:\\a.mkv",
        )],
        None,
        None,
    );
    files.status = JobStatus::Encoding;
    assert!(q(files.clone()).reads_from(Path::new("E:\\")));
    assert!(!q(files).reads_from(Path::new("E:\\Fil")));
}

#[test]
fn store_only_writes_when_something_lasting_changed() {
    let dir = common::scratch_dir("queue-save-changed");
    let path = dir.join("queue.json");
    let store = QueueStore::new(path.clone());
    let mut q = Queue {
        jobs: vec![folder_job(1, 2)],
        paused: false,
    };
    assert!(store.save_if_changed(&q).unwrap(), "first save writes");
    let written = std::fs::metadata(&path).unwrap().modified().unwrap();
    assert!(!store.save_if_changed(&q).unwrap());

    // Progress ticks arrive twice a second for hours: they must not hit the disk.
    q.jobs[0].item_percent = 37.5;
    q.jobs[0].eta_secs = Some(1234.0);
    assert!(!store.save_if_changed(&q).unwrap());
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        written
    );

    q.jobs[0].status = JobStatus::Encoding;
    q.jobs[0].encode_next = 1;
    assert!(store.save_if_changed(&q).unwrap());
    let loaded = QueueStore::new(path).load().unwrap();
    assert_eq!(loaded.jobs[0].encode_next, 1);
    assert_eq!(
        loaded.jobs[0].status,
        JobStatus::Waiting,
        "resumes after a restart"
    );
}

#[test]
fn unreadable_queue_file_is_kept_for_inspection() {
    let dir = common::scratch_dir("queue-broken");
    let path = dir.join("queue.json");
    std::fs::write(&path, "{ kaputt").unwrap();
    let store = QueueStore::new(path.clone());
    assert!(store.load().is_err());
    let copy = store.backup_broken().expect("copy of the broken file");
    assert_ne!(copy, path);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "{ kaputt");
    // A later save of the fresh queue must not destroy the evidence.
    store.save(&Queue::default()).unwrap();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "{ kaputt");
    // Nothing to back up when there is no file.
    assert!(
        QueueStore::new(dir.join("fehlt.json"))
            .backup_broken()
            .is_none()
    );
}

#[test]
fn work_folders_of_vanished_jobs_are_removed() {
    let root = common::scratch_dir("queue-workdirs");
    assert_eq!(job_work_dir(&root, 3), root.join("job-3"));
    for id in [1, 2, 7] {
        let d = job_work_dir(&root, id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("item-0.mkv"), b"x").unwrap();
    }
    // Things that are not ours stay untouched.
    std::fs::create_dir_all(root.join("job-x")).unwrap();
    std::fs::create_dir_all(root.join("Urlaub")).unwrap();
    std::fs::write(root.join("job-9"), b"eine Datei, kein Ordner").unwrap();

    assert_eq!(remove_stale_work_dirs(&root, &[1]), 2);
    assert!(root.join("job-1/item-0.mkv").is_file());
    assert!(!root.join("job-2").exists());
    assert!(!root.join("job-7").exists());
    assert!(root.join("job-x").is_dir());
    assert!(root.join("Urlaub").is_dir());
    assert!(root.join("job-9").is_file());
    // A missing work folder is not an error.
    assert_eq!(remove_stale_work_dirs(&root.join("gibt-es-nicht"), &[]), 0);
}

#[derive(Default)]
struct MemoryLog(Mutex<Vec<String>>);

impl EventLog for MemoryLog {
    fn log(&self, message: &str) {
        self.0.lock().unwrap().push(message.to_string());
    }
}

#[test]
fn every_step_of_a_job_is_written_to_the_log() {
    let log = Arc::new(MemoryLog::default());
    let q = leak(vec![folder_job(4, 2)]);
    let exec = LoggingExecutor {
        inner: Scripted::new(Box::new(|idx| {
            if idx == 1 {
                Err("FFmpeg meldet einen Fehler: Input/output error".into())
            } else {
                Ok(())
            }
        })),
        log: log.clone(),
    };
    execute_action(
        q,
        Action::StartEncode(4),
        &exec,
        &CancelToken::new(),
        notify(),
    );
    assert_eq!(status(q, 4), JobStatus::Failed);

    let lines = log.0.lock().unwrap().clone();
    let text = lines.join("\n");
    assert!(lines.iter().all(|l| l.starts_with("job 4 ")), "{text}");
    assert!(text.contains("\"Job 4\""), "{text}");
    assert!(text.contains("write item 1/2"), "{text}");
    assert!(text.contains("G:\\Archiv\\1.mkv"), "{text}");
    assert!(text.contains("item 1/2 ok"), "{text}");
    assert!(text.contains("item 2/2 FAILED"), "{text}");
    assert!(text.contains("Input/output error"), "{text}");
}

#[test]
fn finishing_and_reading_are_logged_as_well() {
    let log = Arc::new(MemoryLog::default());
    let mut job = Job::new(
        5,
        "Disc 5".into(),
        true,
        vec![disc_item("E:\\")],
        Some(OutputProfile::default()),
        None,
    );
    job.items[0].range = Some((0.0, 1320.0));
    let q = leak(vec![job]);
    let exec = LoggingExecutor {
        inner: Scripted::new(Box::new(|_| Ok(()))),
        log: log.clone(),
    };
    execute_action(
        q,
        Action::StartRead(5),
        &exec,
        &CancelToken::new(),
        notify(),
    );
    assert_eq!(status(q, 5), JobStatus::Staged);
    execute_action(
        q,
        Action::StartEncode(5),
        &exec,
        &CancelToken::new(),
        notify(),
    );
    assert_eq!(status(q, 5), JobStatus::Done);

    let text = log.0.lock().unwrap().join("\n");
    assert!(text.contains("read item 1/1 title 1"), "{text}");
    assert!(text.contains("range 0-1320 s"), "{text}");
    assert!(text.contains("work/item-0.mkv"), "{text}");
    assert!(text.contains("finished"), "{text}");
    assert!(text.contains("warning: Poster fehlt"), "{text}");
}

#[test]
fn jobs_know_their_source() {
    let job = Job::new(1, "Disc".into(), true, vec![disc_item("E:\\")], None, None);
    assert!(job.uses_source(Path::new("E:\\")));
    assert!(job.uses_source(Path::new("e:/")));
    assert!(!job.uses_source(Path::new("D:\\")));
    assert!(!folder_job(2, 1).uses_source(Path::new("E:\\")));
    assert!(folder_job(2, 1).uses_source(Path::new("C:\\quelle")));
}

#[test]
fn a_panic_while_holding_the_queue_does_not_freeze_the_other_jobs() {
    let q = leak(vec![folder_job(1, 1)]);
    let _ = std::thread::spawn(move || {
        let _guard = q.lock().unwrap();
        panic!("simulierter Absturz in einem Job-Thread");
    })
    .join();
    assert!(q.is_poisoned());
    let exec = Scripted::new(Box::new(|_| Ok(())));
    execute_action(
        q,
        Action::StartEncode(1),
        &exec,
        &CancelToken::new(),
        notify(),
    );
    assert_eq!(
        plattenbau_core::queue::lock(q).jobs[0].status,
        JobStatus::Done
    );
}

#[test]
fn space_estimates_count_only_open_items_and_only_their_part_of_the_title() {
    use plattenbau_core::encode::estimate_size_mb;

    // One 100-minute title that holds four episodes.
    let mut title = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    title.duration_secs = 6000.0;
    let profile = OutputProfile::default();
    let items: Vec<JobItem> = (0..4)
        .map(|i| JobItem {
            title: title.clone(),
            range: Some((i as f64 * 1500.0, (i + 1) as f64 * 1500.0)),
            output: PathBuf::from(format!("G:\\Archiv\\{i}.mkv")),
            episode: None,
        })
        .collect();
    let mut job = Job::new(1, "Disc".into(), true, items, Some(profile.clone()), None);

    let encoded = estimate_size_mb(&title, Some(&profile));
    let lossless = estimate_size_mb(&title, None);
    // Four quarters are one title, not four titles.
    assert!((job.remaining_output_mb() - encoded).abs() < 0.01);
    assert!((job.remaining_staging_mb() - lossless).abs() < 0.01);

    job.read_next = 3;
    job.encode_next = 2;
    assert!((job.remaining_output_mb() - encoded / 2.0).abs() < 0.01);
    assert!((job.remaining_staging_mb() - lossless / 4.0).abs() < 0.01);

    job.read_next = 4;
    job.encode_next = 9; // beyond the end must not panic
    assert_eq!(job.remaining_staging_mb(), 0.0);
    assert_eq!(job.remaining_output_mb(), 0.0);

    // Whole titles count fully; lossless jobs need no work folder at all.
    let whole = Job::new(
        2,
        "Ordner".into(),
        false,
        vec![JobItem {
            title: title.clone(),
            range: None,
            output: PathBuf::from("G:\\a.mkv"),
            episode: None,
        }],
        None,
        None,
    );
    assert!((whole.remaining_output_mb() - lossless).abs() < 0.01);
    assert_eq!(whole.remaining_staging_mb(), 0.0);
}
