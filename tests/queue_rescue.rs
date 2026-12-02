//! Task_32/33: a read error makes a job rescuable; the rescue retry switches the
//! job into rescue mode.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::export::{ExportError, ProgressSink};
use plattenbau_core::process::CancelToken;
use plattenbau_core::queue::{Job, JobExecutor, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{Title, TitleInput};

struct Exec {
    error: String,
}

impl JobExecutor for Exec {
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
        Err(self.error.clone())
    }
    fn finish(&self, _: &Job) -> Vec<String> {
        Vec::new()
    }
}

fn job() -> Job {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 100.0;
    Job::new(
        7,
        "Disc".into(),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: PathBuf::from("F:\\x.mkv"),
            episode: None,
        }],
        None,
        None,
    )
}

fn run(error: String) -> Job {
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job()],
        paused: false,
    })));
    run_until_idle(q, &Exec { error }, 1);
    q.lock().unwrap().jobs[0].clone()
}

#[test]
fn lesefehler_macht_job_rettbar() {
    let msg = ExportError::ReadError {
        reached_secs: 40.0,
        total_secs: 100.0,
    }
    .to_string();
    let j = run(msg);
    assert_eq!(j.status, JobStatus::Failed);
    assert!(j.rescuable);
    assert!(!j.rescue);
}

#[test]
fn anderer_fehler_ist_nicht_rettbar() {
    let j = run("Die Zielfestplatte ist voll.".into());
    assert_eq!(j.status, JobStatus::Failed);
    assert!(!j.rescuable);
}

#[test]
fn retry_rescue_schaltet_rettungsmodus_ein() {
    let mut j = job();
    j.status = JobStatus::Failed;
    j.rescuable = true;
    j.error = Some("Lesefehler".into());
    let mut q = Queue {
        jobs: vec![j],
        paused: false,
    };
    assert!(q.retry_rescue(7));
    let j = &q.jobs[0];
    assert!(j.rescue);
    assert_eq!(j.status, JobStatus::Waiting);
    assert!(j.error.is_none());
    assert!(!q.retry_rescue(99));
}

#[test]
fn alte_warteschlange_ohne_felder_laedt() {
    let mut v = serde_json::to_value(job()).unwrap();
    let o = v.as_object_mut().unwrap();
    o.remove("rescue");
    o.remove("rescuable");
    let j: Job = serde_json::from_value(v).unwrap();
    assert!(!j.rescue && !j.rescuable);
}

/// FFmpeg stand-in for a disc with one scratch at 40–41 s.
struct ScratchedDisc;

impl plattenbau_core::process::ProcessRunner for ScratchedDisc {
    fn run(
        &self,
        _: &plattenbau_core::process::CommandSpec,
    ) -> Result<plattenbau_core::process::ProcessOutput, plattenbau_core::process::ProcessError>
    {
        unreachable!()
    }
    fn spawn(
        &self,
        spec: &plattenbau_core::process::CommandSpec,
        mut on_line: plattenbau_core::process::LineSink,
        _: CancelToken,
    ) -> Result<plattenbau_core::process::ProcessOutput, plattenbau_core::process::ProcessError>
    {
        let a = spec.args_lossy();
        std::fs::write(a.last().unwrap(), b"x").unwrap();
        let start: f64 = a
            .iter()
            .position(|x| x == "-ss")
            .map(|i| a[i + 1].parse().unwrap())
            .unwrap_or(0.0);
        let concat = a.iter().any(|x| x == "concat");
        if !concat && start < 40.0 {
            on_line(&format!("out_time_us={}", ((40.0 - start) * 1e6) as u64));
            on_line("progress=continue");
            return Ok(plattenbau_core::process::ProcessOutput {
                exit_code: Some(0),
                stderr: "Error during demuxing: Input/output error".into(),
                ..Default::default()
            });
        }
        on_line("progress=end");
        Ok(plattenbau_core::process::ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn executor(work: &Path) -> plattenbau_core::queue::FfmpegExecutor {
    plattenbau_core::queue::FfmpegExecutor {
        runner: Box::new(ScratchedDisc),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx264".into(),
        work_root: work.to_path_buf(),
        http: None,
    }
}

fn scratched_job(name: &str, rescue: bool, profile: bool) -> (Job, PathBuf) {
    let dir = std::env::temp_dir().join(format!("plattenbau-queue-rescue-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut j = job();
    j.items[0].output = dir.join("Archiv").join("Film.mkv");
    j.rescue = rescue;
    if profile {
        j.profile = Some(Default::default());
    }
    (j, dir)
}

#[test]
fn rettungsmodus_archiviert_trotz_kratzer_und_meldet_luecken() {
    let (j, dir) = scratched_job("remux", true, false);
    let out = j.items[0].output.clone();
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![j],
        paused: false,
    })));
    run_until_idle(q, &executor(&dir.join("work")), 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    assert!(out.is_file());
    assert!(
        j.warnings
            .iter()
            .any(|w| w.contains("Titel 1") && w.contains("1 Lücke") && w.contains("0:00:40")),
        "{:?}",
        j.warnings
    );
}

#[test]
fn rettungsmodus_gilt_auch_fuers_einlesen_vor_dem_kodieren() {
    let (j, dir) = scratched_job("stage", true, true);
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![j],
        paused: false,
    })));
    run_until_idle(q, &executor(&dir.join("work")), 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(
        j.read_next, 1,
        "Einlesen muss trotz Kratzer gelingen: {:?}",
        j.error
    );
    assert!(
        j.warnings.iter().any(|w| w.contains("1 Lücke")),
        "{:?}",
        j.warnings
    );
}

#[test]
fn ohne_rettungsmodus_scheitert_der_job_mit_lesefehler() {
    let (j, dir) = scratched_job("plain", false, false);
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![j],
        paused: false,
    })));
    run_until_idle(q, &executor(&dir.join("work")), 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Failed);
    assert!(j.rescuable);
}
