//! Abstraction over external processes (FFmpeg, ffprobe).
//!
//! Everything that starts a program goes through [`ProcessRunner`], so tests can
//! substitute a fake runner and the real one hides Windows specifics (no console
//! window, cancellation).

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use thiserror::Error;

/// Program plus arguments and environment overrides to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Extra environment variables for the child process (e.g. libdvdcss options).
    pub env: Vec<(OsString, OsString)>,
}

impl CommandSpec {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Add one environment variable for the child process.
    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Add several environment variables.
    pub fn envs<I, K, V>(mut self, vars: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<OsString>,
        V: Into<OsString>,
    {
        self.env
            .extend(vars.into_iter().map(|(k, v)| (k.into(), v.into())));
        self
    }

    /// Append another spec's arguments and environment variables.
    pub fn merge(mut self, other: CommandSpec) -> Self {
        self.args.extend(other.args);
        self.env.extend(other.env);
        self
    }

    /// Arguments as lossy strings, convenient for assertions and logs.
    pub fn args_lossy(&self) -> Vec<String> {
        self.args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }
}

/// Result of a finished (or cancelled) process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessOutput {
    /// `None` if the process was killed.
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub cancelled: bool,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        !self.cancelled && self.exit_code == Some(0)
    }
}

#[derive(Debug, Error)]
pub enum ProcessError {
    #[error("Programm „{program}“ konnte nicht gestartet werden: {source}")]
    Start {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Fehler bei der Kommunikation mit „{program}“: {source}")]
    Io {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

/// Cooperative cancellation flag shared between UI and a running process.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Slot for a job that may run only once at a time (e.g. the ISO export).
/// `claim` refuses while a job runs; the claim frees the slot when dropped.
#[derive(Debug, Default)]
pub struct JobSlot(Arc<std::sync::Mutex<Option<CancelToken>>>);

/// Running job of a [`JobSlot`]; frees the slot on drop.
#[derive(Debug)]
pub struct JobClaim {
    slot: Arc<std::sync::Mutex<Option<CancelToken>>>,
    token: CancelToken,
}

impl JobSlot {
    /// Start a job, or `None` while another one runs.
    pub fn claim(&self) -> Option<JobClaim> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return None;
        }
        let token = CancelToken::new();
        *guard = Some(token.clone());
        Some(JobClaim {
            slot: Arc::clone(&self.0),
            token,
        })
    }

    /// Cancel the running job, if any.
    pub fn cancel(&self) {
        if let Some(t) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            t.cancel();
        }
    }
}

impl JobClaim {
    pub fn token(&self) -> &CancelToken {
        &self.token
    }
}

impl Drop for JobClaim {
    fn drop(&mut self) {
        *self.slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Callback receiving each stdout line of a spawned process.
pub type LineSink = Box<dyn FnMut(&str) + Send>;

pub trait ProcessRunner: Send + Sync {
    /// Run to completion and capture all output.
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError>;

    /// Run while streaming stdout line by line; kills the process when `cancel` is set.
    /// Blocks until the process ends. stdout lines are passed to `on_line`, not collected.
    fn spawn(
        &self,
        spec: &CommandSpec,
        on_line: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError>;
}

/// The real runner using `std::process`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRunner;

fn build_command(spec: &CommandSpec) -> Command {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .envs(spec.env.iter().map(|(k, v)| (k.as_os_str(), v.as_os_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn program_name(spec: &CommandSpec) -> String {
    spec.program.display().to_string()
}

impl ProcessRunner for SystemRunner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let out = build_command(spec)
            .output()
            .map_err(|source| ProcessError::Start {
                program: program_name(spec),
                source,
            })?;
        Ok(ProcessOutput {
            exit_code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            cancelled: false,
        })
    }

    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let program = program_name(spec);
        let mut child = build_command(spec)
            .spawn()
            .map_err(|source| ProcessError::Start {
                program: program.clone(),
                source,
            })?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let (tx, rx) = mpsc::channel::<String>();
        let out_thread = stdout.map(|s| {
            thread::spawn(move || {
                for line in BufReader::new(s).lines() {
                    match line {
                        Ok(l) => {
                            if tx.send(l).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            })
        });
        let (err_tx, err_rx) = mpsc::channel::<String>();
        if let Some(mut s) = stderr {
            thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = s.read_to_end(&mut buf);
                let _ = err_tx.send(String::from_utf8_lossy(&buf).into_owned());
            });
        }

        let mut cancelled = false;
        let status = loop {
            while let Ok(line) = rx.try_recv() {
                on_line(&line);
            }
            if !cancelled && cancel.is_cancelled() {
                cancelled = true;
                let _ = child.kill();
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if let Ok(line) = rx.recv_timeout(Duration::from_millis(50)) {
                        on_line(&line);
                    }
                }
                Err(source) => return Err(ProcessError::Io { program, source }),
            }
        };

        // After a kill, grandchildren may still hold the pipes open: never block on them.
        let stderr = if cancelled {
            drop(out_thread);
            err_rx
                .recv_timeout(Duration::from_millis(500))
                .unwrap_or_default()
        } else {
            if let Some(t) = out_thread {
                let _ = t.join();
            }
            while let Ok(line) = rx.try_recv() {
                on_line(&line);
            }
            err_rx.recv().unwrap_or_default()
        };

        Ok(ProcessOutput {
            exit_code: if cancelled { None } else { status.code() },
            stdout: String::new(),
            stderr,
            cancelled,
        })
    }
}
