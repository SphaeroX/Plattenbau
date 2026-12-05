//! "Nach Abschluss herunterfahren": shut Windows down once the queue is done.
//!
//! The switch lives in memory only: it is off after every start and turns
//! itself off when it fires, so it has to be ticked again each time.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::process::{CommandSpec, ProcessRunner};
use crate::queue::{JobStatus, Queue};

/// Warning time before Windows shuts down; `shutdown /a` stops it meanwhile.
pub const SHUTDOWN_DELAY_SECS: u32 = 60;

#[derive(Debug, Default)]
pub struct ShutdownSwitch(AtomicBool);

impl ShutdownSwitch {
    pub fn set(&self, armed: bool) {
        self.0.store(armed, Ordering::SeqCst);
    }

    pub fn is_armed(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// After a job step ended with `finished`: fire (and turn off) when the
    /// switch is on and nothing is left to do. A cancel never fires – the user
    /// is at the computer.
    pub fn take(&self, q: &Queue, finished: JobStatus) -> bool {
        if finished == JobStatus::Cancelled || !q.is_idle() {
            return false;
        }
        self.0.swap(false, Ordering::SeqCst)
    }
}

fn shutdown_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join("shutdown.exe")
}

pub fn shutdown_spec(delay_secs: u32) -> CommandSpec {
    CommandSpec::new(shutdown_exe()).args([
        "/s".to_string(),
        "/t".to_string(),
        delay_secs.to_string(),
        "/c".to_string(),
        "Plattenbau: Die Warteschlange ist fertig, der Rechner wird heruntergefahren.".to_string(),
    ])
}

pub fn abort_spec() -> CommandSpec {
    CommandSpec::new(shutdown_exe()).arg("/a")
}

fn run(runner: &dyn ProcessRunner, spec: &CommandSpec, what: &str) -> Result<(), String> {
    let out = runner.run(spec).map_err(|e| e.to_string())?;
    if out.success() {
        Ok(())
    } else {
        Err(format!(
            "Windows ließ sich nicht {what}: {}",
            out.stderr.trim()
        ))
    }
}

pub fn schedule_shutdown(runner: &dyn ProcessRunner, delay_secs: u32) -> Result<(), String> {
    run(runner, &shutdown_spec(delay_secs), "herunterfahren")
}

pub fn abort_shutdown(runner: &dyn ProcessRunner) -> Result<(), String> {
    run(runner, &abort_spec(), "vom Herunterfahren abhalten")
}
