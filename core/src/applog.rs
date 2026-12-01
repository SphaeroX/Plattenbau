//! Persistent log file: what the app did, which programs it started and what they
//! reported. It answers "why did this fail or hang?" after the fact.
//!
//! Never log API keys (see `Settings`); command lines of FFmpeg/ffprobe contain none.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};

/// Sink for log messages. Implementations must never fail or panic the caller.
pub trait EventLog: Send + Sync {
    fn log(&self, message: &str);
}

/// Size at which the log file is moved aside (one older generation is kept).
pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// Append-only text file with a timestamp per line.
pub struct FileLog {
    path: PathBuf,
    max_bytes: u64,
    lock: Mutex<()>,
}

/// `plattenbau.log` → `plattenbau.log.1` (the previous generation).
pub fn rotated_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".1");
    PathBuf::from(s)
}

impl FileLog {
    pub fn new(path: PathBuf) -> Self {
        Self::with_max_bytes(path, DEFAULT_MAX_BYTES)
    }

    pub fn with_max_bytes(path: PathBuf, max_bytes: u64) -> Self {
        Self {
            path,
            max_bytes,
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn append(&self, text: &str) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let size = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        if size > 0 && size + text.len() as u64 > self.max_bytes {
            let old = rotated_path(&self.path);
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&self.path, old)?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(text.as_bytes())
    }
}

impl EventLog for FileLog {
    fn log(&self, message: &str) {
        let stamp = timestamp();
        let mut text = String::new();
        for line in message.lines() {
            text.push_str(&stamp);
            text.push(' ');
            text.push_str(line);
            text.push('\n');
        }
        // A poisoned lock only means another thread panicked while logging.
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = self.append(&text);
    }
}

/// Seconds since the Unix epoch as `YYYY-MM-DD hh:mm:ss` (UTC).
pub fn format_utc(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant), valid for all dates after 1970.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Local wall-clock time, so the log matches what the user saw on the clock.
#[cfg(windows)]
fn timestamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: plain C struct for which all-zero is a valid value.
    let mut t = unsafe { std::mem::zeroed() };
    // SAFETY: `t` is a valid, writable SYSTEMTIME.
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(not(windows))]
fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_utc(secs)
}

fn quote(arg: &str) -> String {
    if arg.is_empty() || arg.contains(char::is_whitespace) {
        format!("\"{arg}\"")
    } else {
        arg.to_string()
    }
}

/// Command line as one would type it; environment overrides in front (`PATH` shortened).
pub fn render_command(spec: &CommandSpec) -> String {
    let mut parts: Vec<String> = spec
        .env
        .iter()
        .map(|(k, v)| {
            let key = k.to_string_lossy();
            if key.eq_ignore_ascii_case("PATH") {
                format!("{key}=<set>")
            } else {
                format!("{key}={}", quote(&v.to_string_lossy()))
            }
        })
        .collect();
    parts.push(quote(&spec.program.to_string_lossy()));
    parts.extend(spec.args_lossy().iter().map(|a| quote(a)));
    parts.join(" ")
}

/// stderr lines written per process before the rest is only counted.
const MAX_STDERR_LINES: usize = 400;
/// stderr lines of a failed short run (`run`) that go into the log (the last ones).
const MAX_RUN_STDERR_LINES: usize = 40;
const DEFAULT_HEARTBEAT: Duration = Duration::from_secs(60);

static NEXT_PROCESS: AtomicU64 = AtomicU64::new(1);

/// What FFmpeg last told us via `-progress`.
#[derive(Default)]
struct Position {
    out_time: Option<String>,
    speed: Option<String>,
    size: Option<String>,
}

impl Position {
    fn describe(&self) -> String {
        let f = |v: &Option<String>| v.clone().unwrap_or_else(|| "?".into());
        format!(
            "out_time={} speed={} size={}",
            f(&self.out_time),
            f(&self.speed),
            f(&self.size)
        )
    }
}

struct Trace {
    position: Position,
    /// When `out_time` last changed.
    advanced: Instant,
    /// Did `out_time` change since the last heartbeat line?
    moved: bool,
    last_report: Option<Instant>,
    stderr_lines: usize,
}

/// Decorator that writes every started program, its error output, a regular progress
/// heartbeat and its result to an [`EventLog`].
pub struct LoggingRunner<R> {
    inner: R,
    log: Arc<dyn EventLog>,
    heartbeat: Duration,
}

impl<R: ProcessRunner> LoggingRunner<R> {
    pub fn new(inner: R, log: Arc<dyn EventLog>) -> Self {
        Self {
            inner,
            log,
            heartbeat: DEFAULT_HEARTBEAT,
        }
    }

    /// Interval of the progress lines (default: one per minute).
    pub fn with_heartbeat(mut self, heartbeat: Duration) -> Self {
        self.heartbeat = heartbeat;
        self
    }
}

impl<R: ProcessRunner> ProcessRunner for LoggingRunner<R> {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let started = Instant::now();
        let result = self.inner.run(spec);
        let ms = started.elapsed().as_millis();
        let cmd = render_command(spec);
        match &result {
            Ok(out) if out.success() => self.log.log(&format!("run ok ({ms} ms): {cmd}")),
            Ok(out) => {
                let code = out
                    .exit_code
                    .map_or_else(|| "none".to_string(), |c| c.to_string());
                self.log
                    .log(&format!("run failed code={code} ({ms} ms): {cmd}"));
                let lines: Vec<&str> = out
                    .stderr
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .collect();
                let skip = lines.len().saturating_sub(MAX_RUN_STDERR_LINES);
                for line in &lines[skip..] {
                    self.log.log(&format!("  stderr: {line}"));
                }
            }
            Err(e) => self.log.log(&format!("run error: {e}: {cmd}")),
        }
        result
    }

    fn spawn(
        &self,
        spec: &CommandSpec,
        on_line: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        self.spawn_logged(spec, on_line, Box::new(|_| {}), cancel)
    }

    fn spawn_logged(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        mut on_stderr: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let id = format!("[p{}]", NEXT_PROCESS.fetch_add(1, Ordering::Relaxed));
        self.log
            .log(&format!("{id} start: {}", render_command(spec)));
        let started = Instant::now();
        let trace = Arc::new(Mutex::new(Trace {
            position: Position::default(),
            advanced: started,
            moved: false,
            last_report: None,
            stderr_lines: 0,
        }));

        let out_sink: LineSink = {
            let (trace, log, id, heartbeat) =
                (trace.clone(), self.log.clone(), id.clone(), self.heartbeat);
            Box::new(move |line| {
                if let (Ok(mut t), Some((key, value))) = (trace.lock(), line.trim().split_once('='))
                {
                    let value = value.trim();
                    match key {
                        "out_time" => {
                            if t.position.out_time.as_deref() != Some(value) {
                                t.advanced = Instant::now();
                                t.moved = true;
                            }
                            t.position.out_time = Some(value.to_string());
                        }
                        "speed" => t.position.speed = Some(value.to_string()),
                        "total_size" => t.position.size = Some(value.to_string()),
                        "progress" if t.last_report.is_none_or(|r| r.elapsed() >= heartbeat) => {
                            let first = t.last_report.is_none();
                            t.last_report = Some(Instant::now());
                            let stuck = if first || t.moved {
                                String::new()
                            } else {
                                format!(" (no progress for {} s)", t.advanced.elapsed().as_secs())
                            };
                            t.moved = false;
                            log.log(&format!("{id} progress: {}{stuck}", t.position.describe()));
                        }
                        _ => {}
                    }
                }
                on_line(line);
            })
        };
        let err_sink: LineSink = {
            let (trace, log, id) = (trace.clone(), self.log.clone(), id.clone());
            Box::new(move |line| {
                if let Ok(mut t) = trace.lock() {
                    t.stderr_lines += 1;
                    if t.stderr_lines <= MAX_STDERR_LINES && !line.trim().is_empty() {
                        log.log(&format!("{id} stderr: {line}"));
                    }
                }
                on_stderr(line);
            })
        };

        let result = self.inner.spawn_logged(spec, out_sink, err_sink, cancel);

        let secs = started.elapsed().as_secs();
        let (position, stderr_lines) = trace
            .lock()
            .map(|t| (t.position.describe(), t.stderr_lines))
            .unwrap_or_default();
        if stderr_lines > MAX_STDERR_LINES {
            self.log.log(&format!(
                "{id} {} further stderr lines not logged",
                stderr_lines - MAX_STDERR_LINES
            ));
        }
        match &result {
            Ok(out) => {
                let code = out
                    .exit_code
                    .map_or_else(|| "none".to_string(), |c| c.to_string());
                self.log.log(&format!(
                    "{id} exit: code={code} cancelled={} after {secs} s, last {position}",
                    out.cancelled
                ));
            }
            Err(e) => self.log.log(&format!("{id} error: {e}")),
        }
        result
    }
}
