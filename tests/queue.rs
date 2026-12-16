//! Full-disc backup in the queue (Task_48): job flag, validation, execution
//! branch, free-space check before the start, cancellation and "Erneut".

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use plattenbau_core::archive::{
    DiskSpace, ManifestEntry, add_to_manifest, check_iso_space, has_backup_manifest,
    iso_estimate_mb, media_dir_for,
};
use plattenbau_core::bluray::makemkv::{Backend, looks_like_backup, parse_robot};
use plattenbau_core::encode::OutputProfile;
use plattenbau_core::export::ProgressSink;
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{
    BACKUP_DIR_NAME, FfmpegExecutor, Job, JobExecutor, JobItem, JobStatus, Queue, backup_dir_for,
    backup_estimate_mb, check_backup_job, check_backup_space, run_until_idle,
};
use plattenbau_core::source::{Title, TitleInput};

fn tool(root: &Path) -> PathBuf {
    let dir = root.join("bin");
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("makemkvcon64.exe");
    std::fs::write(&exe, b"x").unwrap();
    exe
}

fn backup_job(root: &Path, input: TitleInput, from_drive: bool) -> Job {
    let mut t = Title::empty(1, input);
    t.duration_secs = 3600.0;
    let output = root
        .join("Serien")
        .join("S (2005)")
        .join("Season 01")
        .join("S (2005) - S01E01.mkv");
    let mut j = Job::new(
        1,
        "Disc 1".into(),
        from_drive,
        vec![JobItem {
            title: t,
            range: None,
            output,
            episode: None,
        }],
        Some(OutputProfile::default()),
        None,
    );
    j.backup = true;
    j
}

fn queue(job: Job) -> &'static Mutex<Queue> {
    Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })))
}

fn executor(root: &Path, runner: Box<dyn ProcessRunner>) -> FfmpegExecutor {
    FfmpegExecutor {
        runner,
        ffmpeg: root.join("kein-ffmpeg"),
        encoder: "kein-encoder".into(),
        work_root: root.join("work"),
        http: None,
    }
}

#[derive(Default)]
struct Calls {
    run: Mutex<Vec<(PathBuf, Vec<String>)>>,
    spawn: Mutex<Vec<(PathBuf, Vec<String>)>>,
}

#[derive(Clone, Copy)]
enum Mode {
    Ok,
    Cancel,
}

struct FakeRunner {
    calls: Arc<Calls>,
    mode: Mode,
}

impl FakeRunner {
    fn new(mode: Mode) -> (Self, Arc<Calls>) {
        let calls = Arc::new(Calls::default());
        (
            Self {
                calls: calls.clone(),
                mode,
            },
            calls,
        )
    }
}

impl ProcessRunner for FakeRunner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.calls
            .run
            .lock()
            .unwrap()
            .push((spec.program.clone(), spec.args_lossy()));
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: "TINFO:0,10,0,\"1000000\"\n".into(),
            ..Default::default()
        })
    }

    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls
            .spawn
            .lock()
            .unwrap()
            .push((spec.program.clone(), args.clone()));
        assert_eq!(
            args.get(2).map(String::as_str),
            Some("backup"),
            "kein FFmpeg-Encode statt Backup: {args:?}"
        );
        let dest = PathBuf::from(args.last().unwrap());
        match self.mode {
            Mode::Ok => {
                on_line("PRGV:50,50,100");
                std::fs::create_dir_all(dest.join("BDMV")).unwrap();
                std::fs::write(dest.join("BDMV/index.bdmv"), b"index").unwrap();
                on_line("PRGV:100,100,100");
                Ok(ProcessOutput {
                    exit_code: Some(0),
                    ..Default::default()
                })
            }
            Mode::Cancel => {
                std::fs::create_dir_all(dest.join("BDMV/STREAM")).unwrap();
                std::fs::write(dest.join("BDMV/STREAM/00000.m2ts"), b"teile").unwrap();
                on_line("PRGV:10,10,100");
                cancel.cancel();
                Ok(ProcessOutput {
                    cancelled: true,
                    ..Default::default()
                })
            }
        }
    }
}

#[test]
fn backup_flag_roundtrips_and_old_queue_json_loads_false() {
    let root = common::scratch_dir("queue-backup-serde");
    let exe = tool(&root);
    let job = backup_job(
        &root,
        TitleInput::MakeMkvTitle {
            exe,
            disc_index: 0,
            title_id: 0,
        },
        true,
    );
    let text = serde_json::to_string(&job).unwrap();
    let back: Job = serde_json::from_str(&text).unwrap();
    assert!(back.backup);

    let mut v = serde_json::to_value(&job).unwrap();
    v.as_object_mut().unwrap().remove("backup");
    let old: Job = serde_json::from_value(v).unwrap();
    assert!(!old.backup, "alte Warteschlangen bleiben ohne Backup");
}

#[test]
fn backup_is_rejected_with_forced_libbluray_and_with_iso() {
    let root = common::scratch_dir("queue-backup-validate");
    let exe = tool(&root);
    let disc = root.join("DISC");
    std::fs::create_dir_all(&disc).unwrap();
    let job = backup_job(
        &root,
        TitleInput::DvdTitle {
            path: disc,
            title: 1,
        },
        true,
    );
    assert!(check_backup_job(&job, Backend::Auto, Some(&exe)).is_ok());
    assert!(check_backup_job(&job, Backend::Makemkv, Some(&exe)).is_ok());
    let err = check_backup_job(&job, Backend::Auto, None).unwrap_err();
    assert!(err.contains("MakeMKV"), "{err}");

    let err = check_backup_job(&job, Backend::Libbluray, Some(&exe)).unwrap_err();
    assert!(err.contains("libbluray"), "{err}");
    let mut q = Queue {
        jobs: vec![job],
        paused: false,
    };
    assert!(q.fail(1, &err));
    assert_eq!(q.jobs[0].status, JobStatus::Failed);
    assert!(
        q.jobs[0]
            .log
            .last()
            .is_some_and(|l| l.contains("libbluray")),
        "{:#?}",
        q.jobs[0].log
    );

    let iso = root.join("film.iso");
    std::fs::write(&iso, b"iso").unwrap();
    let iso_job = backup_job(
        &root,
        TitleInput::BlurayTitle {
            path: iso,
            playlist: 1,
        },
        false,
    );
    let err = check_backup_job(&iso_job, Backend::Auto, Some(&exe)).unwrap_err();
    assert!(err.contains("ISO"), "{err}");
}

#[test]
fn queue_runs_makemkv_backup_instead_of_encoding() {
    let root = common::scratch_dir("queue-backup-run");
    let exe = tool(&root);
    let job = backup_job(
        &root,
        TitleInput::MakeMkvTitle {
            exe: exe.clone(),
            disc_index: 3,
            title_id: 0,
        },
        true,
    );
    assert!(
        !job.needs_staging(),
        "Backup liest nicht in den Arbeitsordner"
    );
    let dir = backup_dir_for(&job).unwrap();
    let q = queue(job);
    let (fake, calls) = FakeRunner::new(Mode::Ok);
    let exec = executor(&root, Box::new(fake));
    run_until_idle(q, &exec, 1);

    let g = q.lock().unwrap();
    let j = &g.jobs[0];
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert_eq!(j.encode_next, j.items.len());
    assert!(
        j.log.iter().any(|l| l.contains("Disc-Backup")),
        "{:?}",
        j.log
    );

    assert!(looks_like_backup(&dir), "BDMV/index.bdmv fehlt");
    assert!(!j.items[0].output.exists(), "kein Titel-Encoding");
    let media = media_dir_for(&j.items[0].output);
    let manifest = std::fs::read_to_string(media.join(".plattenbau/manifest.json")).unwrap();
    assert!(manifest.contains("\"kind\": \"backup\""), "{manifest}");

    let spawn = calls.spawn.lock().unwrap();
    assert_eq!(spawn.len(), 1);
    let (program, args) = &spawn[0];
    assert_eq!(program, &exe);
    assert_eq!(args[2], "backup");
    assert_eq!(args[3], "--decrypt");
    assert_eq!(args[4], "disc:3");
    assert_eq!(Path::new(args.last().unwrap()), dir.as_path());
    assert!(args.last().unwrap().ends_with(BACKUP_DIR_NAME));
    assert!(
        calls.run.lock().unwrap().iter().all(|(p, _)| p == &exe),
        "FFmpeg wurde nicht gestartet"
    );
}

#[test]
fn cancellation_removes_only_the_own_backup_folder() {
    let root = common::scratch_dir("queue-backup-cancel");
    let exe = tool(&root);
    let job = backup_job(
        &root,
        TitleInput::MakeMkvTitle {
            exe,
            disc_index: 0,
            title_id: 0,
        },
        true,
    );
    let media = media_dir_for(&job.items[0].output);
    std::fs::create_dir_all(&media).unwrap();
    std::fs::write(media.join("vorhanden.txt"), b"bleibt").unwrap();
    let dir = backup_dir_for(&job).unwrap();
    let q = queue(job);
    let (fake, _) = FakeRunner::new(Mode::Cancel);
    let exec = executor(&root, Box::new(fake));
    run_until_idle(q, &exec, 1);

    let g = q.lock().unwrap();
    let j = &g.jobs[0];
    assert_eq!(j.status, JobStatus::Cancelled, "{:?}", j.error);
    assert!(!dir.exists(), "eigener Backup-Ordner muss weg");
    assert!(media.is_dir(), "vorhandener Ordner bleibt");
    assert_eq!(
        std::fs::read(media.join("vorhanden.txt")).unwrap(),
        b"bleibt"
    );
    assert!(
        !media.join(".plattenbau").exists(),
        "Manifest-Rest bleibt nicht"
    );
}

#[test]
fn existing_nonempty_backup_folder_is_never_deleted() {
    let root = common::scratch_dir("queue-backup-existing");
    let exe = tool(&root);
    let job = backup_job(
        &root,
        TitleInput::MakeMkvTitle {
            exe,
            disc_index: 0,
            title_id: 0,
        },
        true,
    );
    let dir = backup_dir_for(&job).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("wichtig.txt"), b"alt").unwrap();
    let q = queue(job);
    let (fake, calls) = FakeRunner::new(Mode::Cancel);
    let exec = executor(&root, Box::new(fake));
    run_until_idle(q, &exec, 1);

    let g = q.lock().unwrap();
    let j = &g.jobs[0];
    assert_eq!(j.status, JobStatus::Failed);
    let err = j.error.clone().unwrap_or_default();
    assert!(err.contains("nicht leer"), "{err}");
    assert_eq!(std::fs::read(dir.join("wichtig.txt")).unwrap(), b"alt");
    assert!(calls.spawn.lock().unwrap().is_empty());
}

struct FakeDisk(u64);
impl DiskSpace for FakeDisk {
    fn free_bytes(&self, _: &Path) -> Option<u64> {
        Some(self.0)
    }
}

struct SpaceExec(String);
impl JobExecutor for SpaceExec {
    fn read_item(
        &self,
        _: &Job,
        _: usize,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<(PathBuf, Vec<String>), String> {
        unreachable!()
    }
    fn encode_item(
        &self,
        _: &Job,
        _: usize,
        _: Option<&Path>,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<Vec<String>, String> {
        unreachable!("Backup darf nicht kodieren")
    }
    fn backup_disc(
        &self,
        _: &Job,
        _: ProgressSink,
        _: &CancelToken,
    ) -> Result<Vec<String>, String> {
        Err(self.0.clone())
    }
    fn finish(&self, _: &Job) -> Vec<String> {
        Vec::new()
    }
}

#[test]
fn too_little_space_is_refused_before_the_start_and_keeps_the_job_red() {
    let root = common::scratch_dir("queue-backup-space");
    let exe = tool(&root);
    let job = backup_job(
        &root,
        TitleInput::MakeMkvTitle {
            exe,
            disc_index: 0,
            title_id: 0,
        },
        true,
    );
    let events = parse_robot("TINFO:0,10,0,\"20000000000\"\n");
    let err = check_backup_space(&FakeDisk(2_000_000_000), &job, Some(&events)).unwrap_err();
    assert!(err.contains("Nicht genug Speicherplatz"), "{err}");
    assert!(err.contains("GB"), "{err}");
    let needed = backup_estimate_mb(&job, Some(&events));
    assert!(needed > 20_000.0, "20 GB plus Sicherheit: {needed}");

    let fallback = backup_estimate_mb(&job, None);
    let main = plattenbau_core::encode::estimate_size_mb(&job.items[0].title, None) * 2.2;
    assert!((fallback - main).abs() < 0.01, "{fallback} != {main}");

    let q = queue(job);
    let exec = SpaceExec(err.clone());
    run_until_idle(q, &exec, 1);
    let g = q.lock().unwrap();
    let j = &g.jobs[0];
    assert_eq!(j.status, JobStatus::Failed);
    assert_eq!(j.error.as_deref(), Some(err.as_str()));
    assert!(
        j.log.last().is_some_and(|l| l.contains(&err)),
        "{:?}",
        j.log
    );
}

#[test]
fn iso_space_check_estimates_the_source_plus_five_percent() {
    let root = common::scratch_dir("iso-space");
    let src = root.join("quelle");
    std::fs::create_dir_all(src.join("BDMV/STREAM")).unwrap();
    std::fs::write(src.join("BDMV/index.bdmv"), vec![0u8; 1_000_000]).unwrap();
    std::fs::write(src.join("BDMV/STREAM/00000.m2ts"), vec![0u8; 500_000]).unwrap();
    let target = root.join("disc.iso");

    let needed = iso_estimate_mb(&src);
    assert!((1.57..1.59).contains(&needed), "1,5 MB + 5 %: {needed}");

    assert!(check_iso_space(&FakeDisk(2_000_000_000), &src, &target).is_ok());

    let err = check_iso_space(&FakeDisk(1_000_000_000), &src, &target).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("Nicht genug Speicherplatz"), "{msg}");
    assert!(msg.contains("GB"), "{msg}");
    assert!(msg.contains("frei 1.0 GB"), "klare Zahl im Text: {msg}");
}

#[test]
fn retry_cleans_an_incomplete_backup_only_when_known_in_the_manifest() {
    let root = common::scratch_dir("queue-backup-retry");
    let exe = tool(&root);
    let make_job = || {
        let mut j = backup_job(
            &root,
            TitleInput::MakeMkvTitle {
                exe: exe.clone(),
                disc_index: 0,
                title_id: 0,
            },
            true,
        );
        j.status = JobStatus::Failed;
        j.error = Some("abgebrochen".into());
        j
    };
    let j = make_job();
    let dir = backup_dir_for(&j).unwrap();
    std::fs::create_dir_all(dir.join("BDMV")).unwrap();
    std::fs::write(dir.join("BDMV/teil"), b"halb").unwrap();

    // Not recorded as a backup: the folder is foreign data and stays.
    let mut q = Queue {
        jobs: vec![make_job()],
        paused: false,
    };
    assert!(q.retry(1));
    assert_eq!(q.jobs[0].status, JobStatus::Waiting);
    assert!(dir.join("BDMV/teil").is_file(), "unbekannter Ordner bleibt");

    // Known as an unfinished backup (start marker): "Erneut" removes it.
    add_to_manifest(&dir, ManifestEntry::backup_marker(&dir, "Disc 1")).unwrap();
    assert!(has_backup_manifest(&dir));
    let mut q = Queue {
        jobs: vec![make_job()],
        paused: false,
    };
    assert!(q.retry(1));
    assert_eq!(q.jobs[0].status, JobStatus::Waiting);
    assert!(
        !dir.exists(),
        "bekanntes unvollständiges Backup wird geräumt"
    );
    assert!(!has_backup_manifest(&dir));
}

/// Ein fertiges Backup (vollständiger Manifest-Eintrag, z. B. von Disc 1 derselben
/// Serie) darf "Erneut" eines anderen, gescheiterten Backup-Auftrags nie löschen.
#[test]
fn retry_never_deletes_a_finished_backup() {
    let root = common::scratch_dir("queue-backup-retry-finished");
    let exe = tool(&root);
    let mut j = backup_job(
        &root,
        TitleInput::MakeMkvTitle {
            exe: exe.clone(),
            disc_index: 0,
            title_id: 0,
        },
        true,
    );
    j.status = JobStatus::Failed;
    j.error = Some("Zielordner nicht leer".into());
    let dir = backup_dir_for(&j).unwrap();
    std::fs::create_dir_all(dir.join("BDMV")).unwrap();
    std::fs::write(dir.join("BDMV/index.bdmv"), b"fertig").unwrap();
    add_to_manifest(
        &dir,
        ManifestEntry::describe_backup(&dir, "Disc 1").unwrap(),
    )
    .unwrap();
    let mut q = Queue {
        jobs: vec![j],
        paused: false,
    };
    assert!(q.retry(1));
    assert!(
        dir.join("BDMV/index.bdmv").is_file(),
        "fertiges Backup bleibt"
    );
    assert!(has_backup_manifest(&dir), "Manifest-Eintrag bleibt");
}
