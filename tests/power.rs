//! "Nach Abschluss herunterfahren": when it fires and which command it runs.

use std::path::PathBuf;
use std::sync::Mutex;

use plattenbau_core::power::{
    SHUTDOWN_DELAY_SECS, ShutdownSwitch, abort_shutdown, abort_spec, schedule_shutdown,
    shutdown_spec,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{Job, JobItem, JobStatus, Queue};
use plattenbau_core::source::{Title, TitleInput};

fn job(id: u64, status: JobStatus) -> Job {
    let t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    let mut j = Job::new(
        id,
        format!("Job {id}"),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: PathBuf::from("out.mkv"),
            episode: None,
        }],
        None,
        None,
    );
    j.status = status;
    j
}

fn queue(jobs: Vec<Job>) -> Queue {
    Queue {
        jobs,
        ..Default::default()
    }
}

#[test]
fn the_switch_starts_off() {
    assert!(!ShutdownSwitch::default().is_armed());
}

#[test]
fn fires_once_when_the_last_job_is_done_and_then_resets_itself() {
    let s = ShutdownSwitch::default();
    s.set(true);
    let q = queue(vec![job(1, JobStatus::Done), job(2, JobStatus::Done)]);
    assert!(s.take(&q, JobStatus::Done));
    assert!(!s.is_armed(), "must be ticked again for the next time");
    assert!(!s.take(&q, JobStatus::Done));
}

#[test]
fn a_failed_last_job_also_ends_the_queue() {
    let s = ShutdownSwitch::default();
    s.set(true);
    let q = queue(vec![job(1, JobStatus::Failed)]);
    assert!(s.take(&q, JobStatus::Failed));
}

#[test]
fn does_not_fire_while_work_is_left() {
    let s = ShutdownSwitch::default();
    s.set(true);
    for open in [
        JobStatus::Waiting,
        JobStatus::Reading,
        JobStatus::Staged,
        JobStatus::Encoding,
    ] {
        let q = queue(vec![job(1, JobStatus::Done), job(2, open)]);
        assert!(!s.take(&q, JobStatus::Done), "{open:?}");
    }
    assert!(s.is_armed());
}

#[test]
fn cancelling_does_not_shut_down_the_user_is_at_the_computer() {
    let s = ShutdownSwitch::default();
    s.set(true);
    let q = queue(vec![job(1, JobStatus::Cancelled)]);
    assert!(!s.take(&q, JobStatus::Cancelled));
    assert!(s.is_armed());
}

#[test]
fn not_armed_never_fires() {
    let s = ShutdownSwitch::default();
    assert!(!s.take(&queue(vec![job(1, JobStatus::Done)]), JobStatus::Done));
}

#[test]
fn the_queue_knows_when_it_is_idle() {
    assert!(queue(vec![]).is_idle());
    assert!(queue(vec![job(1, JobStatus::Done), job(2, JobStatus::Cancelled)]).is_idle());
    assert!(!queue(vec![job(1, JobStatus::Staged)]).is_idle());
}

#[test]
fn shutdown_command_gives_a_delay_and_a_message() {
    let spec = shutdown_spec(SHUTDOWN_DELAY_SECS);
    assert!(
        spec.program
            .to_string_lossy()
            .to_lowercase()
            .ends_with("shutdown.exe")
    );
    let a = spec.args_lossy();
    assert_eq!(&a[..3], ["/s", "/t", "60"]);
    assert_eq!(a[3], "/c");
    assert!(a[4].contains("Plattenbau"));
    assert_eq!(abort_spec().args_lossy(), ["/a"]);
}

#[derive(Default)]
struct Recorder {
    calls: Mutex<Vec<Vec<String>>>,
    exit: i32,
}

impl ProcessRunner for Recorder {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.calls.lock().unwrap().push(spec.args_lossy());
        Ok(ProcessOutput {
            exit_code: Some(self.exit),
            stderr: "Zugriff verweigert".into(),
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
fn schedule_and_abort_run_the_command() {
    let r = Recorder::default();
    schedule_shutdown(&r, 60).unwrap();
    abort_shutdown(&r).unwrap();
    let calls = r.calls.lock().unwrap();
    assert_eq!(calls[0][..3], ["/s", "/t", "60"]);
    assert_eq!(calls[1], ["/a"]);
}

#[test]
fn a_refused_shutdown_is_reported() {
    let r = Recorder {
        exit: 5,
        ..Default::default()
    };
    let e = schedule_shutdown(&r, 60).unwrap_err();
    assert!(e.contains("herunterfahren"), "{e}");
}
