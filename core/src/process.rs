//! Abstraction over external processes (FFmpeg, ffprobe).
//!
//! Everything that starts a program goes through [`ProcessRunner`], so tests can
//! substitute a fake runner and the real one hides Windows specifics (no console
//! window, cancellation, children that die together with the app).

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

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
    /// True if both handles belong to the same token (clones of each other).
    pub fn same_as(&self, other: &CancelToken) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Callback receiving each stdout (or stderr) line of a spawned process.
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

    /// Like [`ProcessRunner::spawn`], and every stderr line is also passed to `on_stderr`.
    /// The real runner does that while the process runs (a hanging process still shows
    /// what it complained about); this default delivers the lines after it ended.
    fn spawn_logged(
        &self,
        spec: &CommandSpec,
        on_line: LineSink,
        mut on_stderr: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let out = self.spawn(spec, on_line, cancel)?;
        for line in out.stderr.lines() {
            on_stderr(line);
        }
        Ok(out)
    }
}

/// Longest line handed to a [`LineSink`]; longer ones are cut into pieces.
const MAX_LINE_BYTES: usize = 8192;
/// How much of a spawned process' stderr is kept in [`ProcessOutput::stderr`] (the end).
pub const STDERR_TAIL_BYTES: usize = 64 * 1024;

/// Split a byte stream into lines and pass them to `f` until it returns `false`.
/// Invalid UTF-8 is replaced instead of ending the stream: a reader that stops reading
/// lets the pipe fill up, and the child process then blocks forever.
pub fn for_each_line_lossy(mut reader: impl Read, mut f: impl FnMut(String) -> bool) {
    let mut buf = [0u8; 8192];
    let mut line: Vec<u8> = Vec::new();
    let mut emit = |line: &mut Vec<u8>| {
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        let text = String::from_utf8_lossy(line).into_owned();
        line.clear();
        f(text)
    };
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for &b in &buf[..n] {
            if b == b'\n' {
                if !emit(&mut line) {
                    return;
                }
            } else {
                if line.len() >= MAX_LINE_BYTES && !emit(&mut line) {
                    return;
                }
                line.push(b);
            }
        }
    }
    if !line.is_empty() {
        emit(&mut line);
    }
}

/// The last lines of a stream, limited to [`STDERR_TAIL_BYTES`].
#[derive(Default)]
struct Tail {
    lines: VecDeque<String>,
    bytes: usize,
}

impl Tail {
    fn push(&mut self, line: String) {
        self.bytes += line.len() + 1;
        self.lines.push_back(line);
        while self.bytes > STDERR_TAIL_BYTES {
            match self.lines.pop_front() {
                Some(old) => self.bytes -= old.len() + 1,
                None => break,
            }
        }
    }

    fn into_text(self) -> String {
        let mut text = String::with_capacity(self.bytes);
        for line in self.lines {
            text.push_str(&line);
            text.push('\n');
        }
        text
    }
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

/// Windows: child processes must not outlive the app. Without this an FFmpeg started by
/// the queue keeps reading the disc after the window was closed – invisible, and it
/// fights the next run for the drive.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    /// Job object whose processes are killed when its last handle closes, i.e. when this
    /// process ends for whatever reason. The handle is deliberately never closed.
    struct KillOnExit(HANDLE);
    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for KillOnExit {}
    // SAFETY: see above; the kernel synchronizes access.
    unsafe impl Sync for KillOnExit {}

    fn job() -> Option<HANDLE> {
        static JOB: OnceLock<Option<KillOnExit>> = OnceLock::new();
        JOB.get_or_init(|| {
            // SAFETY: both arguments may be null (default security, unnamed job).
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            // SAFETY: plain C struct for which all-zero is a valid value.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `info` is a valid struct of the announced size for this info class.
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            (ok != 0).then_some(KillOnExit(handle))
        })
        .as_ref()
        .map(|j| j.0)
    }

    /// Tie `child` to the lifetime of this process. Returns false if Windows refuses.
    pub fn attach(child: &Child) -> bool {
        let Some(job) = job() else { return false };
        // SAFETY: both handles are valid for the duration of the call.
        unsafe { AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) != 0 }
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::System::JobObjects::IsProcessInJob;

        use super::*;

        #[test]
        fn spawned_children_belong_to_the_kill_on_exit_job() {
            let mut child = std::process::Command::new("cmd")
                .args(["/C", "ping -n 20 127.0.0.1 >NUL"])
                .spawn()
                .unwrap();
            assert!(attach(&child));
            let mut inside = 0;
            // SAFETY: valid handles and a valid output pointer.
            let ok = unsafe {
                IsProcessInJob(child.as_raw_handle() as HANDLE, job().unwrap(), &mut inside)
            };
            let _ = child.kill();
            let _ = child.wait();
            assert!(ok != 0 && inside != 0);
        }
    }
}

fn spawn_child(spec: &CommandSpec) -> Result<Child, ProcessError> {
    let child = build_command(spec)
        .spawn()
        .map_err(|source| ProcessError::Start {
            program: program_name(spec),
            source,
        })?;
    #[cfg(windows)]
    job::attach(&child);
    Ok(child)
}

enum Piped {
    Out(String),
    Err(String),
}

impl SystemRunner {
    fn spawn_streaming(
        spec: &CommandSpec,
        mut on_line: LineSink,
        mut on_stderr: Option<LineSink>,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let program = program_name(spec);
        let mut child = spawn_child(spec)?;

        // Both pipes are drained by their own thread so the child never blocks on a full
        // pipe; the lines meet in one channel and are handled on this thread.
        let (tx, rx) = mpsc::channel::<Piped>();
        let mut readers = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            let tx = tx.clone();
            readers.push(thread::spawn(move || {
                for_each_line_lossy(stdout, |l| tx.send(Piped::Out(l)).is_ok());
            }));
        }
        if let Some(stderr) = child.stderr.take() {
            let tx = tx.clone();
            readers.push(thread::spawn(move || {
                for_each_line_lossy(stderr, |l| tx.send(Piped::Err(l)).is_ok());
            }));
        }
        drop(tx);

        let mut tail = Tail::default();
        let mut handle = |msg: Piped| match msg {
            Piped::Out(line) => on_line(&line),
            Piped::Err(line) => {
                if let Some(sink) = on_stderr.as_mut() {
                    sink(&line);
                }
                tail.push(line);
            }
        };

        let mut cancelled = false;
        let status = loop {
            while let Ok(msg) = rx.try_recv() {
                handle(msg);
            }
            if !cancelled && cancel.is_cancelled() {
                cancelled = true;
                let _ = child.kill();
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if let Ok(msg) = rx.recv_timeout(Duration::from_millis(50)) {
                        handle(msg);
                    }
                }
                Err(source) => return Err(ProcessError::Io { program, source }),
            }
        };

        if cancelled {
            // After a kill, grandchildren may still hold the pipes open: never block on them.
            drop(readers);
            let deadline = Instant::now() + Duration::from_millis(500);
            while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(msg) => handle(msg),
                    Err(_) => break,
                }
            }
        } else {
            for reader in readers {
                let _ = reader.join();
            }
            while let Ok(msg) = rx.try_recv() {
                handle(msg);
            }
        }

        Ok(ProcessOutput {
            exit_code: if cancelled { None } else { status.code() },
            stdout: String::new(),
            stderr: tail.into_text(),
            cancelled,
        })
    }
}

impl ProcessRunner for SystemRunner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let out = spawn_child(spec)?
            .wait_with_output()
            .map_err(|source| ProcessError::Io {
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
        on_line: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        Self::spawn_streaming(spec, on_line, None, cancel)
    }

    fn spawn_logged(
        &self,
        spec: &CommandSpec,
        on_line: LineSink,
        on_stderr: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        Self::spawn_streaming(spec, on_line, Some(on_stderr), cancel)
    }
}
