//! Lossless export (remux) of one title or a time range of it to Matroska.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use thiserror::Error;

use crate::process::{CancelToken, CommandSpec, ProcessError, ProcessRunner};
use crate::source::{Title, TitleInput};

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("Der Export wurde abgebrochen.")]
    Cancelled,
    #[error("Zielordner ist nicht beschreibbar: {0}")]
    Target(String),
    #[error("FFmpeg meldet einen Fehler: {0}")]
    Ffmpeg(String),
    #[error(
        "FFmpeg hat {minutes} Minute(n) lang keinen Fortschritt gemeldet und wurde beendet. Mögliche Ursachen: Disc verkratzt oder verschmutzt, Laufwerk reagiert nicht, Kopierschutz. Einzelheiten stehen in der Protokolldatei."
    )]
    Stalled { minutes: u64 },
    #[error(transparent)]
    Process(#[from] ProcessError),
}

/// One export: a title (optionally only `range` = (start, end) seconds) into `output`.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportJob {
    pub title: Title,
    pub output: PathBuf,
    pub range: Option<(f64, f64)>,
}

impl ExportJob {
    pub fn duration_secs(&self) -> f64 {
        match self.range {
            Some((s, e)) => (e - s).max(0.0),
            None => self.title.duration_secs,
        }
    }
}

/// Common FFmpeg options: quiet, overwrite, machine-readable progress on stdout.
pub(crate) fn base_args() -> [&'static str; 8] {
    [
        "-hide_banner",
        "-nostdin",
        "-y",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
    ]
}

/// Input arguments including an optional seek range (input-side `-ss` for speed).
pub(crate) fn input_with_range(title: &Title, range: Option<(f64, f64)>) -> CommandSpec {
    let mut c = CommandSpec::new("");
    if matches!(title.input, TitleInput::DvdTitle { .. }) {
        c = crate::dvd::with_dll_path(c);
        if let Some(method) = title.css_method {
            c = c.envs([crate::dvd::env_for(method)]);
        }
    }
    if let Some((start, end)) = range {
        let input = title.input.input_args(true);
        // `-ss` must precede `-i`, i.e. after the demuxer options.
        let i_pos = input.iter().position(|a| a == "-i").unwrap_or(0);
        c = c.args(input[..i_pos].iter().cloned());
        c = c.args(["-ss".to_string(), format!("{start:.3}")]);
        c = c.args(input[i_pos..].iter().cloned());
        c = c.args(["-t".to_string(), format!("{:.3}", (end - start).max(0.0))]);
    } else {
        c = c.args(title.input.input_args(true));
    }
    c
}

/// Lossless copy of video, all audio and subtitles plus chapters into MKV.
pub fn remux_command(
    ffmpeg: &Path,
    title: &Title,
    output: &Path,
    range: Option<(f64, f64)>,
) -> CommandSpec {
    CommandSpec::new(ffmpeg)
        .args(base_args())
        .merge(input_with_range(title, range))
        .args(stream_args(title))
        .args(["-map_chapters", "0", "-c", "copy", "-f", "matroska"])
        .arg(output.as_os_str())
}

/// `-map`/disposition/language arguments for the title's track selection.
pub(crate) fn stream_args(title: &Title) -> Vec<String> {
    let Some(sel) = &title.tracks else {
        return ["-map", "0:v", "-map", "0:a?", "-map", "0:s?"]
            .map(String::from)
            .to_vec();
    };
    let mut a: Vec<String> = vec!["-map".into(), "0:v:0".into()];
    for i in sel.audio.iter().chain(&sel.subtitles) {
        a.extend(["-map".into(), format!("0:{i}")]);
    }
    let lang_of = |i: &u32| {
        title
            .audio
            .iter()
            .find(|t| t.stream_index == *i)
            .map(|t| t.lang.clone())
            .or_else(|| {
                title
                    .subtitles
                    .iter()
                    .find(|t| t.stream_index == *i)
                    .map(|t| t.lang.clone())
            })
    };
    for (n, i) in sel.audio.iter().enumerate() {
        let disp = if Some(*i) == sel.default_audio {
            "default"
        } else {
            "0"
        };
        a.extend([format!("-disposition:a:{n}"), disp.into()]);
        if let Some(l) = lang_of(i) {
            a.extend([format!("-metadata:s:a:{n}"), format!("language={l}")]);
        }
    }
    for (n, i) in sel.subtitles.iter().enumerate() {
        let disp = if sel.forced_subtitles.contains(i) {
            "forced"
        } else {
            "0"
        };
        a.extend([format!("-disposition:s:{n}"), disp.into()]);
        if let Some(l) = lang_of(i) {
            a.extend([format!("-metadata:s:s:{n}"), format!("language={l}")]);
        }
    }
    a
}

/// Progress information derived from `-progress` output.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressUpdate {
    pub out_secs: f64,
    pub percent: f64,
    pub speed: Option<f64>,
    pub eta_secs: Option<f64>,
    pub done: bool,
}

/// Incremental parser for FFmpeg `-progress` key=value blocks.
#[derive(Debug, Clone)]
pub struct ProgressParser {
    total_secs: f64,
    out_secs: f64,
    speed: Option<f64>,
}

impl ProgressParser {
    pub fn new(total_secs: f64) -> Self {
        Self {
            total_secs,
            out_secs: 0.0,
            speed: None,
        }
    }

    /// Feed one line; returns an update at the end of each block (`progress=`).
    pub fn feed(&mut self, line: &str) -> Option<ProgressUpdate> {
        let (key, value) = line.trim().split_once('=')?;
        let value = value.trim();
        match key {
            "out_time_us" | "out_time_ms" => {
                // Both are microseconds in current FFmpeg versions.
                if let Ok(us) = value.parse::<f64>() {
                    self.out_secs = (us / 1_000_000.0).max(0.0);
                }
                None
            }
            "speed" => {
                self.speed = value
                    .trim_end_matches('x')
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|s| *s > 0.0);
                None
            }
            "progress" => {
                let done = value == "end";
                let percent = if done {
                    100.0
                } else if self.total_secs > 0.0 {
                    (self.out_secs / self.total_secs * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                let remaining = (self.total_secs - self.out_secs).max(0.0);
                let eta_secs = match (done, self.speed) {
                    (true, _) => Some(0.0),
                    (false, Some(s)) if self.out_secs > 0.0 => Some(remaining / s),
                    _ => None,
                };
                Some(ProgressUpdate {
                    out_secs: self.out_secs,
                    percent,
                    speed: self.speed,
                    eta_secs,
                    done,
                })
            }
            _ => None,
        }
    }
}

/// Short, user-friendly German summary of FFmpeg's stderr.
pub fn summarize_ffmpeg_error(stderr: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("no space left") {
        return "Die Zielfestplatte ist voll.".into();
    }
    if lower.contains("permission denied") {
        return "Der Zielordner ist nicht beschreibbar (keine Berechtigung).".into();
    }
    stderr
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("unbekannter Fehler")
        .to_string()
}

/// Replace characters Windows forbids in file names.
pub fn sanitize_component(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Provisional name until episode naming exists: `<source>_titleNN.mkv`.
pub fn default_file_name(source_name: &str, title_number: u32) -> String {
    format!(
        "{}_title{:02}.mkv",
        sanitize_component(source_name),
        title_number
    )
}

/// Callback receiving progress updates.
pub type ProgressSink = Box<dyn FnMut(ProgressUpdate) + Send>;

/// How long FFmpeg may report no progress before it is stopped. Generous on purpose:
/// the key search on protected discs and re-reads of bad sectors take their time.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// How patient the watchdog is with an FFmpeg that reports no progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    /// Longest time without progress.
    pub stall: Duration,
    /// Added to `stall` until the first output appears.
    pub start_grace: Duration,
}

impl Patience {
    /// Default limits for an export of `range` (start, end in seconds) of a title. A part
    /// that begins later gets its start position as allowance: an FFmpeg that cannot seek
    /// on a disc reads everything before it first, in the worst case at playback speed.
    pub fn for_range(range: Option<(f64, f64)>) -> Self {
        // At most a day: also keeps nonsense values from overflowing the duration.
        let start = range.map_or(0.0, |(s, _)| s.clamp(0.0, 86_400.0));
        Self {
            stall: STALL_TIMEOUT,
            start_grace: Duration::from_secs_f64(start),
        }
    }
}

/// Watches a running FFmpeg: forwards the user's cancel and cancels on its own when the
/// output position has not moved for too long.
struct StallGuard {
    /// Token handed to the process (user cancel or stall).
    token: CancelToken,
    /// Milliseconds without progress; reset by the progress callback.
    idle_ms: Arc<AtomicU64>,
    /// Set by the progress callback once the output position has moved.
    started: Arc<AtomicBool>,
    stalled: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl StallGuard {
    const TICK: Duration = Duration::from_millis(50);
    /// A longer gap between two ticks means the computer was asleep, not FFmpeg.
    const SUSPEND_GAP: Duration = Duration::from_secs(10);

    fn start(user: CancelToken, patience: Option<Patience>) -> Self {
        let token = CancelToken::new();
        let idle_ms = Arc::new(AtomicU64::new(0));
        let started = Arc::new(AtomicBool::new(false));
        let stalled = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let thread = {
            let (token, idle_ms, started, stalled, done) = (
                token.clone(),
                idle_ms.clone(),
                started.clone(),
                stalled.clone(),
                done.clone(),
            );
            thread::spawn(move || {
                let mut last = Instant::now();
                while !done.load(Ordering::SeqCst) {
                    thread::sleep(Self::TICK);
                    let now = Instant::now();
                    let step = now.duration_since(last);
                    last = now;
                    if user.is_cancelled() {
                        token.cancel();
                        return;
                    }
                    let Some(patience) = patience else { continue };
                    let limit = if started.load(Ordering::SeqCst) {
                        patience.stall
                    } else {
                        patience.stall + patience.start_grace
                    };
                    if step > Self::SUSPEND_GAP {
                        idle_ms.store(0, Ordering::SeqCst);
                        continue;
                    }
                    let step_ms = step.as_millis() as u64;
                    let idle = idle_ms.fetch_add(step_ms, Ordering::SeqCst) + step_ms;
                    if u128::from(idle) >= limit.as_millis() {
                        stalled.store(true, Ordering::SeqCst);
                        token.cancel();
                        return;
                    }
                }
            })
        };
        Self {
            token,
            idle_ms,
            started,
            stalled,
            done,
            thread: Some(thread),
        }
    }

    /// Stop watching; true if the process was cancelled because it stalled.
    fn finish(mut self) -> bool {
        self.done.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.stalled.load(Ordering::SeqCst)
    }
}

impl Drop for StallGuard {
    /// Lets the watcher thread end even if the run unwinds without `finish`.
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
    }
}

/// Run a prepared FFmpeg command with progress. FFmpeg writes to `<output>.part`, which is
/// renamed to `output` only on success and deleted on failure/cancel (Task_14).
pub(crate) fn run_ffmpeg_with_progress(
    runner: &dyn ProcessRunner,
    cmd: &CommandSpec,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    run_command_with_progress(
        runner,
        cmd,
        &job.output,
        job.duration_secs(),
        on_progress,
        cancel,
        Some(Patience::for_range(job.range)),
    )
}

/// Like the exports above for an arbitrary FFmpeg command whose last argument is `output`.
/// With `patience`, an FFmpeg that reports no progress for longer than allowed is stopped
/// and [`ExportError::Stalled`] is returned (`None` = wait forever).
pub fn run_command_with_progress(
    runner: &dyn ProcessRunner,
    cmd: &CommandSpec,
    output: &Path,
    total_secs: f64,
    mut on_progress: ProgressSink,
    cancel: CancelToken,
    patience: Option<Patience>,
) -> Result<(), ExportError> {
    match output.parent() {
        Some(dir) if !dir.as_os_str().is_empty() && !dir.is_dir() => {
            return Err(ExportError::Target(dir.display().to_string()));
        }
        _ => {}
    }
    let part = crate::archive::part_path(output);
    let mut cmd = cmd.clone();
    match cmd.args.last_mut() {
        Some(last) if Path::new(last.as_os_str()) == output => *last = part.as_os_str().to_owned(),
        _ => cmd.args.push(part.as_os_str().to_owned()),
    }
    let mut parser = ProgressParser::new(total_secs);
    let guard = StallGuard::start(cancel.clone(), patience);
    let (idle_ms, started) = (guard.idle_ms.clone(), guard.started.clone());
    let mut reached = 0.0_f64;
    let result = runner.spawn(
        &cmd,
        Box::new(move |line| {
            if let Some(u) = parser.feed(line) {
                if u.done || u.out_secs > reached {
                    reached = u.out_secs;
                    started.store(true, Ordering::SeqCst);
                    idle_ms.store(0, Ordering::SeqCst);
                }
                on_progress(u);
            }
        }),
        guard.token.clone(),
    );
    let stalled = guard.finish();
    let cleanup = || {
        let _ = std::fs::remove_file(&part);
    };
    let out = match result {
        Ok(o) => o,
        Err(e) => {
            cleanup();
            return Err(e.into());
        }
    };
    if out.cancelled {
        // FFmpeg may still hold the file for a moment after the kill.
        for _ in 0..20 {
            cleanup();
            if !part.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        return Err(match patience {
            Some(p) if stalled && !cancel.is_cancelled() => ExportError::Stalled {
                minutes: p.stall.as_secs().div_ceil(60).max(1),
            },
            _ => ExportError::Cancelled,
        });
    }
    if !out.success() {
        cleanup();
        return Err(ExportError::Ffmpeg(summarize_ffmpeg_error(&out.stderr)));
    }
    if !part.is_file() {
        return Err(ExportError::Ffmpeg(
            "FFmpeg hat keine Datei erzeugt.".into(),
        ));
    }
    if output.exists() {
        // Collision strategy "overwrite" was chosen before the job started.
        let _ = std::fs::remove_file(output);
    }
    std::fs::rename(&part, output)
        .map_err(|e| ExportError::Target(format!("{}: {e}", output.display())))
}

/// Lossless export of one job.
pub fn run_export(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    let cmd = remux_command(ffmpeg, &job.title, &job.output, job.range);
    run_ffmpeg_with_progress(runner, &cmd, job, on_progress, cancel)
}

/// Lossless copy of *all* streams in their original order (`-map 0`) – used to read a
/// disc into the work folder; stream indices stay valid for the later encode.
pub fn stage_command(
    ffmpeg: &Path,
    title: &Title,
    output: &Path,
    range: Option<(f64, f64)>,
) -> CommandSpec {
    CommandSpec::new(ffmpeg)
        .args(base_args())
        .merge(input_with_range(title, range))
        .args([
            "-map",
            "0",
            "-map_chapters",
            "0",
            "-c",
            "copy",
            "-f",
            "matroska",
        ])
        .arg(output.as_os_str())
}

/// Run [`stage_command`] with progress.
pub fn run_stage(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    let cmd = stage_command(ffmpeg, &job.title, &job.output, job.range);
    run_ffmpeg_with_progress(runner, &cmd, job, on_progress, cancel)
}
