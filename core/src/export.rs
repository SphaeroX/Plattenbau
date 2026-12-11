//! Lossless export (remux) of one title or a time range of it to Matroska.

use std::path::{Path, PathBuf};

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
    /// The source could not be read any further (scratch, dirt). Never a
    /// truncated "success" (Task_32).
    #[error(
        "{READ_ERROR_PREFIX} bei {} von {} – die Disc ist vermutlich verkratzt oder verschmutzt. Mit „Mit Lücken retten“ in der Warteschlange springt Plattenbau über die Fehlstellen.",
        clock(*reached_secs),
        clock(*total_secs)
    )]
    ReadError { reached_secs: f64, total_secs: f64 },
    /// FFmpeg ended without an error, but far before the end of a DVD title
    /// (libdvdnav left the title's program chain). Never a "success".
    #[error(
        "{INCOMPLETE_PREFIX}: FFmpeg hat bei {} von {} ohne Fehlermeldung aufgehört. Die unvollständige Datei wurde verworfen. {INCOMPLETE_RESCUE_HINT}",
        clock(*reached_secs),
        clock(*total_secs)
    )]
    Incomplete { reached_secs: f64, total_secs: f64 },
    /// The volume FFmpeg writes to ran out of space. Names that folder: it is
    /// not always the archive (the work folder for encodes is elsewhere).
    #[error("Kein Speicherplatz mehr in „{}“ ({}).", dir.display(), volume_of(dir))]
    DiskFull { dir: PathBuf },
    #[error(transparent)]
    Process(#[from] ProcessError),
}

/// Every [`ExportError::ReadError`] message starts with this; the queue uses
/// it to offer the rescue mode.
pub const READ_ERROR_PREFIX: &str = "Lesefehler";

/// Every [`ExportError::Incomplete`] message starts with this; the queue
/// offers the rescue mode for it, too (the missing rest becomes a gap).
pub const INCOMPLETE_PREFIX: &str = "Titel unvollständig gelesen";

/// Last sentence of an [`ExportError::Incomplete`] message: the way out.
pub const INCOMPLETE_RESCUE_HINT: &str = "Mit „Mit Lücken retten“ in der Warteschlange wird der Titel trotzdem archiviert; was fehlt, steht als Lücke im Bericht.";

/// `h:mm:ss` for messages.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// `Laufwerk C:` for messages, or the path's root when it has no drive letter.
pub fn volume_of(path: &Path) -> String {
    match path.components().next() {
        Some(std::path::Component::Prefix(p)) => {
            let s = p.as_os_str().to_string_lossy();
            if s.len() == 2 && s.ends_with(':') {
                format!("Laufwerk {}", s.to_uppercase())
            } else {
                format!("Laufwerk {s}")
            }
        }
        _ => "Laufwerk unbekannt".into(),
    }
}

/// True when FFmpeg's stderr shows that the output volume is full.
pub fn has_disk_full(stderr: &str) -> bool {
    stderr.to_ascii_lowercase().contains("no space left")
}

/// Read-error markers of FFmpeg, libdvdnav and the OS (lower case).
const READ_ERROR_MARKERS: [&str; 7] = [
    "error during demuxing",
    "unable to read next block",
    "error reading from dvd",
    "error reading nav packet",
    "input/output error",
    "i/o error",
    "read error",
];

/// True when FFmpeg's stderr shows that the source stopped being readable.
pub fn has_read_error(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    READ_ERROR_MARKERS.iter().any(|m| lower.contains(m))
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

/// Escape a value for an FFMETADATA file (`=`, `;`, `#`, `\` and line breaks).
fn ffmetadata_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The title's chapters as an FFMETADATA file, relative to `range` when only
/// a part is exported (shifted to its start, clipped to its length). `None`
/// when no chapter is left.
pub fn chapter_metadata(title: &Title, range: Option<(f64, f64)>) -> Option<String> {
    let (from, to) = range.unwrap_or((0.0, f64::INFINITY));
    let mut text = String::from(";FFMETADATA1\n");
    let mut count = 0;
    for c in &title.chapters {
        let start = c.start_secs.max(from);
        let end = c.end_secs.min(to);
        if end <= start {
            continue;
        }
        count += 1;
        let ms = |secs: f64| ((secs - from) * 1000.0).round() as u64;
        text.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\n",
            ms(start),
            ms(end)
        ));
        if let Some(name) = c.title.as_deref().filter(|n| !n.is_empty()) {
            text.push_str(&format!("title={}\n", ffmetadata_escape(name)));
        }
    }
    (count > 0).then_some(text)
}

/// Where the chapters of an export wait for FFmpeg: `<output>.chapters.part`.
/// It ends in `.part`, so a crash leaves nothing that looks like a result.
fn chapter_file(output: &Path) -> PathBuf {
    let mut s = output.as_os_str().to_owned();
    s.push(".chapters");
    crate::archive::part_path(Path::new(&s))
}

/// The chapter file a command for this title reads, if it needs one.
///
/// FFmpeg reads a disc through `bluray:` as a bare transport stream without
/// chapters; they are known from the playlist only. Every other source brings
/// its own chapters.
pub(crate) fn chapter_input(
    title: &Title,
    range: Option<(f64, f64)>,
    output: &Path,
) -> Option<PathBuf> {
    (matches!(title.input, TitleInput::BlurayTitle { .. })
        && chapter_metadata(title, range).is_some())
    .then(|| chapter_file(output))
}

/// `-map_chapters` source: the metadata input when there is one, else the title.
pub(crate) fn chapter_source(chapters: Option<&Path>) -> &'static str {
    if chapters.is_some() { "1" } else { "0" }
}

/// Write the chapter file the command for `job` reads, run `f`, remove it.
pub(crate) fn with_chapter_file<T>(
    job: &ExportJob,
    f: impl FnOnce() -> Result<T, ExportError>,
) -> Result<T, ExportError> {
    let Some(path) = chapter_input(&job.title, job.range, &job.output) else {
        return f();
    };
    let text = chapter_metadata(&job.title, job.range).unwrap_or_default();
    std::fs::write(&path, text)
        .map_err(|e| ExportError::Target(format!("{}: {e}", path.display())))?;
    let result = f();
    let _ = std::fs::remove_file(&path);
    result
}

/// Input arguments including an optional seek range (input-side `-ss` for speed).
/// `chapters` adds the metadata input right behind the title, i.e. before the
/// duration limit: `-t` only limits the output when it follows the last input.
pub(crate) fn input_with_range(
    title: &Title,
    range: Option<(f64, f64)>,
    ffmpeg: &Path,
    chapters: Option<&Path>,
) -> CommandSpec {
    let mut c = CommandSpec::new("");
    if matches!(title.input, TitleInput::DvdTitle { .. }) {
        c = crate::dvd::with_dll_path(c);
        if let Some(method) = title.css_method {
            c = c.envs([crate::dvd::env_for(method)]);
        }
    }
    if matches!(title.input, TitleInput::BlurayTitle { .. }) {
        c = crate::bluray::aacs::with_support(c, ffmpeg);
    }
    if title.structural_risk {
        c = c.args(crate::dvd::FAULT_TOLERANT_ARGS);
    }
    if let Some((start, end)) = range {
        let input = title.input.input_args(true);
        // `-ss` must precede `-i`, i.e. after the demuxer options.
        let i_pos = input.iter().position(|a| a == "-i").unwrap_or(0);
        c = c.args(input[..i_pos].iter().cloned());
        c = c.args(["-ss".to_string(), format!("{start:.3}")]);
        c = c.args(input[i_pos..].iter().cloned());
        c = chapter_input_args(c, chapters);
        c = c.args(["-t".to_string(), format!("{:.3}", (end - start).max(0.0))]);
    } else {
        c = c.args(title.input.input_args(true));
        c = chapter_input_args(c, chapters);
    }
    c
}

fn chapter_input_args(c: CommandSpec, chapters: Option<&Path>) -> CommandSpec {
    match chapters {
        Some(file) => c.args(["-f", "ffmetadata", "-i"]).arg(file.as_os_str()),
        None => c,
    }
}

/// Lossless copy of video, all audio and subtitles plus chapters into MKV.
pub fn remux_command(
    ffmpeg: &Path,
    title: &Title,
    output: &Path,
    range: Option<(f64, f64)>,
) -> CommandSpec {
    let chapters = chapter_input(title, range, output);
    CommandSpec::new(ffmpeg)
        .args(base_args())
        .merge(input_with_range(title, range, ffmpeg, chapters.as_deref()))
        .args(stream_args(title))
        .args([
            "-map_chapters",
            chapter_source(chapters.as_deref()),
            "-c",
            "copy",
            "-f",
            "matroska",
        ])
        .arg(output.as_os_str())
}

/// `-map`/disposition/language arguments for the title's track selection.
pub(crate) fn stream_args(title: &Title) -> Vec<String> {
    let rescued = rescued_ids(title);
    let all;
    let sel = match (&title.tracks, rescued) {
        (Some(sel), _) => sel,
        (None, None) => {
            return ["-map", "0:v", "-map", "0:a?", "-map", "0:s?"]
                .map(String::from)
                .to_vec();
        }
        // A rescued VOB knows no languages: name every track explicitly.
        (None, Some(_)) => {
            all = crate::tracks::TrackSelection {
                audio: title.audio.iter().map(|t| t.stream_index).collect(),
                subtitles: title.subtitles.iter().map(|t| t.stream_index).collect(),
                ..Default::default()
            };
            &all
        }
    };
    let mut a: Vec<String> = vec!["-map".into(), "0:v:0".into()];
    for i in sel.audio.iter().chain(&sel.subtitles) {
        a.extend(["-map".into(), stream_spec(rescued, *i)]);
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

/// Index → MPEG stream id table of a rescued VOB (Task_34).
fn rescued_ids(title: &Title) -> Option<&[(u32, u32)]> {
    match &title.input {
        TitleInput::RescuedVob { ids, .. } => Some(ids),
        _ => None,
    }
}

/// `-map` target for analysis stream `index`: by stream id in a rescued VOB
/// (optional, the stream may be missing), else by index.
fn stream_spec(ids: Option<&[(u32, u32)]>, index: u32) -> String {
    match ids.and_then(|ids| ids.iter().find(|(i, _)| *i == index)) {
        Some((_, id)) => format!("0:i:{id:#x}?"),
        None => format!("0:{index}"),
    }
}

/// `-map` arguments for staging: everything, in the order of the analysis.
fn stage_maps(title: &Title) -> Vec<String> {
    let Some(ids) = rescued_ids(title) else {
        return vec!["-map".into(), "0".into()];
    };
    let mut sorted = ids.to_vec();
    sorted.sort_by_key(|(i, _)| *i);
    sorted
        .iter()
        .flat_map(|(i, _)| ["-map".to_string(), stream_spec(Some(ids), *i)])
        .collect()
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

/// Run a prepared FFmpeg command with progress. FFmpeg writes to `<output>.part`, which is
/// renamed to `output` only on success and deleted on failure/cancel (Task_14).
pub(crate) fn run_ffmpeg_with_progress(
    runner: &dyn ProcessRunner,
    cmd: &CommandSpec,
    output: &Path,
    total_secs: f64,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    run_ffmpeg(
        runner,
        cmd,
        output,
        total_secs,
        on_progress,
        cancel,
        false,
        false,
    )
}

/// Like [`run_ffmpeg_with_progress`] for a read straight from a DVD title:
/// FFmpeg may end there with exit code 0 long before the title's end, so the
/// time it reached is checked against `total_secs` ([`is_incomplete`]).
pub(crate) fn run_ffmpeg_whole_title(
    runner: &dyn ProcessRunner,
    cmd: &CommandSpec,
    output: &Path,
    total_secs: f64,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    run_ffmpeg(
        runner,
        cmd,
        output,
        total_secs,
        on_progress,
        cancel,
        false,
        true,
    )
}

/// Signature of [`run_ffmpeg_with_progress`] and its checked variant.
pub(crate) type FfmpegRun = fn(
    &dyn ProcessRunner,
    &CommandSpec,
    &Path,
    f64,
    ProgressSink,
    CancelToken,
) -> Result<(), ExportError>;

/// How to run FFmpeg on `title`. FFmpeg's `dvdvideo` demuxer ends a title
/// with exit code 0 and nothing on stderr whenever libdvdnav leaves the
/// title's program chain (cell or PGC change, `DVDNAV_STOP`;
/// libavformat/dvdvideodec.c returns `AVERROR_EOF`): DVD titles are checked
/// for their length.
pub(crate) fn runner_for(title: &Title) -> FfmpegRun {
    if may_end_silently(title) {
        run_ffmpeg_whole_title
    } else {
        run_ffmpeg_with_progress
    }
}

/// The read stopped well before the expected end: more than 10 % of the
/// title (at least 2 s) is missing. The IFO length and FFmpeg's last
/// timestamp differ by fractions of a second (padding cells, last frame).
pub fn is_incomplete(reached_secs: f64, total_secs: f64) -> bool {
    total_secs > 0.0 && reached_secs + (total_secs * 0.1).max(2.0) < total_secs
}

/// Like [`run_ffmpeg_with_progress`], but after a read error the part read so
/// far becomes `output` (rescue export, Task_33). The error is still returned.
/// `whole_title`: a silent early end is `Incomplete` the same way (DVD).
pub(crate) fn run_ffmpeg_keep_partial(
    runner: &dyn ProcessRunner,
    cmd: &CommandSpec,
    output: &Path,
    total_secs: f64,
    on_progress: ProgressSink,
    cancel: CancelToken,
    whole_title: bool,
) -> Result<(), ExportError> {
    run_ffmpeg(
        runner,
        cmd,
        output,
        total_secs,
        on_progress,
        cancel,
        true,
        whole_title,
    )
}

/// `dvdvideo` may end a DVD title silently long before its end.
pub(crate) fn may_end_silently(title: &Title) -> bool {
    matches!(title.input, TitleInput::DvdTitle { .. })
}

#[allow(clippy::too_many_arguments)]
fn run_ffmpeg(
    runner: &dyn ProcessRunner,
    cmd: &CommandSpec,
    output: &Path,
    total_secs: f64,
    mut on_progress: ProgressSink,
    cancel: CancelToken,
    keep_partial: bool,
    whole_title: bool,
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
    let reached = std::sync::Arc::new(std::sync::Mutex::new(0.0_f64));
    let reached_sink = reached.clone();
    // At least one `-progress` block arrived: `reached` is FFmpeg's word.
    let reported = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reported_sink = reported.clone();
    let result = runner.spawn(
        &cmd,
        Box::new(move |line| {
            if let Some(u) = parser.feed(line) {
                if let Ok(mut r) = reached_sink.lock() {
                    *r = r.max(u.out_secs);
                }
                reported_sink.store(true, std::sync::atomic::Ordering::SeqCst);
                on_progress(u);
            }
        }),
        cancel,
    );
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
        return Err(ExportError::Cancelled);
    }
    if has_read_error(&out.stderr) {
        // FFmpeg ends with exit code 0 after a demuxing error: the file would be
        // cut off at the scratch. Never pass that off as a finished title.
        if keep_partial && part.is_file() {
            let _ = std::fs::remove_file(output);
            if std::fs::rename(&part, output).is_err() {
                cleanup();
            }
        } else {
            cleanup();
        }
        return Err(ExportError::ReadError {
            reached_secs: reached.lock().map(|r| *r).unwrap_or(0.0),
            total_secs,
        });
    }
    if !out.success() {
        cleanup();
        if has_disk_full(&out.stderr) {
            return Err(ExportError::DiskFull {
                dir: output.parent().unwrap_or(Path::new("")).to_path_buf(),
            });
        }
        return Err(ExportError::Ffmpeg(summarize_ffmpeg_error(&out.stderr)));
    }
    if !part.is_file() {
        return Err(ExportError::Ffmpeg(
            "FFmpeg hat keine Datei erzeugt.".into(),
        ));
    }
    let reached_secs = reached.lock().map(|r| *r).unwrap_or(0.0);
    if whole_title
        && reported.load(std::sync::atomic::Ordering::SeqCst)
        && is_incomplete(reached_secs, total_secs)
    {
        // Rescue: what was read is a piece, the rest becomes a gap.
        if keep_partial {
            let _ = std::fs::remove_file(output);
            if std::fs::rename(&part, output).is_err() {
                cleanup();
            }
        } else {
            cleanup();
        }
        return Err(ExportError::Incomplete {
            reached_secs,
            total_secs,
        });
    }
    if output.exists() {
        // Collision strategy "overwrite" was chosen before the job started.
        let _ = std::fs::remove_file(output);
    }
    std::fs::rename(&part, output)
        .map_err(|e| ExportError::Target(format!("{}: {e}", output.display())))
}

/// Share one progress sink between two sequential stages.
pub(crate) fn shared_sink(sink: std::sync::Arc<std::sync::Mutex<ProgressSink>>) -> ProgressSink {
    Box::new(move |u| {
        if let Ok(mut s) = sink.lock() {
            s(u);
        }
    })
}

/// Remove a work folder or a stale part file; the tool may hold it for a moment.
pub(crate) fn remove_part(part: &Path) {
    for _ in 0..20 {
        if part.is_dir() {
            let _ = std::fs::remove_dir_all(part);
        } else {
            let _ = std::fs::remove_file(part);
        }
        if !part.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// The title MakeMKV wrote into its destination folder (it names the file itself).
fn ripped_file(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("mkv"))
        })
        .max_by_key(|p| p.metadata().map(|m| m.len()).unwrap_or(0))
}

/// Rip one title through MakeMKV into `target`, rename on success.
///
/// `makemkvcon mkv` takes a destination folder, not a file: the work folder is
/// `<target>.part`, and the single title written there becomes `target`.
fn rip_with_makemkv(
    runner: &dyn ProcessRunner,
    job: &ExportJob,
    target: &Path,
    mut on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    let TitleInput::MakeMkvTitle {
        exe,
        disc_index,
        title_id,
    } = &job.title.input
    else {
        return Ok(());
    };
    if let Some(dir) = target.parent()
        && !dir.as_os_str().is_empty()
        && !dir.is_dir()
    {
        return Err(ExportError::Target(dir.display().to_string()));
    }
    let part = crate::archive::part_path(target);
    remove_part(&part);
    std::fs::create_dir_all(&part)
        .map_err(|e| ExportError::Target(format!("{}: {e}", part.display())))?;
    let cmd = crate::bluray::makemkv::mkv_command(exe, *disc_index, *title_id, &part);
    let total = job.duration_secs().max(1.0);
    // In robot mode errors arrive as `MSG` lines on stdout, not on stderr.
    let last_message = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let message_sink = last_message.clone();
    let result = runner.spawn(
        &cmd,
        Box::new(move |line| {
            if let Some(share) = crate::bluray::makemkv::rip_progress(line) {
                on_progress(ProgressUpdate {
                    out_secs: total * share,
                    percent: share * 100.0,
                    speed: None,
                    eta_secs: None,
                    done: share >= 1.0,
                });
                return;
            }
            for event in crate::bluray::makemkv::parse_robot(line) {
                if let crate::bluray::makemkv::RobotEvent::Message(text) = event
                    && let Ok(mut slot) = message_sink.lock()
                {
                    *slot = Some(text);
                }
            }
        }),
        cancel,
    );
    let out = match result {
        Ok(o) => o,
        Err(e) => {
            remove_part(&part);
            return Err(e.into());
        }
    };
    if out.cancelled {
        remove_part(&part);
        return Err(ExportError::Cancelled);
    }
    if !out.success() {
        remove_part(&part);
        let msg = out
            .stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
            .or_else(|| last_message.lock().ok().and_then(|m| m.clone()))
            .unwrap_or_else(|| "MakeMKV ist fehlgeschlagen.".into());
        return Err(ExportError::Ffmpeg(msg));
    }
    let Some(ripped) = ripped_file(&part) else {
        remove_part(&part);
        return Err(ExportError::Ffmpeg(
            "MakeMKV hat keine Datei erzeugt.".into(),
        ));
    };
    if target.exists() {
        let _ = std::fs::remove_file(target);
    }
    let renamed = std::fs::rename(&ripped, target)
        .map_err(|e| ExportError::Target(format!("{}: {e}", target.display())));
    remove_part(&part);
    renamed
}

/// Where the uncut rip waits for FFmpeg. It ends in `.part`, so a crash
/// leaves nothing that looks like a finished title.
fn raw_rip_path(output: &Path) -> PathBuf {
    let mut s = output.as_os_str().to_owned();
    s.push(".rip");
    crate::archive::part_path(Path::new(&s))
}

/// Builds the FFmpeg call for one title: binary, title, output, range.
pub type TitleCommand = fn(&Path, &Title, &Path, Option<(f64, f64)>) -> CommandSpec;

/// Export a MakeMKV title: rip it, and cut it with FFmpeg when only a range
/// is wanted. `command` builds that FFmpeg call (remux or staging).
fn export_makemkv(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
    command: TitleCommand,
) -> Result<(), ExportError> {
    let sink = std::sync::Arc::new(std::sync::Mutex::new(on_progress));
    if job.range.is_none() {
        return rip_with_makemkv(runner, job, &job.output, shared_sink(sink), cancel);
    }
    // The uncut rip never gets the final name: a failed or cancelled cut
    // would leave a whole title where only a part of it was asked for.
    let raw = raw_rip_path(&job.output);
    rip_with_makemkv(runner, job, &raw, shared_sink(sink.clone()), cancel.clone())?;
    let mut title = job.title.clone();
    title.input = TitleInput::File { path: raw.clone() };
    let cmd = command(ffmpeg, &title, &job.output, job.range);
    let result = run_ffmpeg_with_progress(
        runner,
        &cmd,
        &job.output,
        job.duration_secs(),
        shared_sink(sink),
        cancel,
    );
    remove_part(&raw);
    result
}

/// Lossless export of one job.
pub fn run_export(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    if matches!(job.title.input, TitleInput::MakeMkvTitle { .. }) {
        return export_makemkv(runner, ffmpeg, job, on_progress, cancel, remux_command);
    }
    let cmd = remux_command(ffmpeg, &job.title, &job.output, job.range);
    let run = runner_for(&job.title);
    with_chapter_file(job, || {
        run(
            runner,
            &cmd,
            &job.output,
            job.duration_secs(),
            on_progress,
            cancel,
        )
    })
}

/// Run `command` for `job` and check the result against the title length,
/// whatever the input is (the sector copy of a DVD title that `dvdvideo`
/// ended too early is a plain VOB, but must be just as complete).
pub fn run_whole_title(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
    command: TitleCommand,
) -> Result<(), ExportError> {
    let cmd = command(ffmpeg, &job.title, &job.output, job.range);
    with_chapter_file(job, || {
        run_ffmpeg_whole_title(
            runner,
            &cmd,
            &job.output,
            job.duration_secs(),
            on_progress,
            cancel,
        )
    })
}

/// Lossless copy of *all* streams in their original order (`-map 0`) – used to read a
/// disc into the work folder; stream indices stay valid for the later encode.
pub fn stage_command(
    ffmpeg: &Path,
    title: &Title,
    output: &Path,
    range: Option<(f64, f64)>,
) -> CommandSpec {
    let chapters = chapter_input(title, range, output);
    CommandSpec::new(ffmpeg)
        .args(base_args())
        .merge(input_with_range(title, range, ffmpeg, chapters.as_deref()))
        .args(stage_maps(title))
        .args([
            "-map_chapters",
            chapter_source(chapters.as_deref()),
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
    if matches!(job.title.input, TitleInput::MakeMkvTitle { .. }) {
        return export_makemkv(runner, ffmpeg, job, on_progress, cancel, stage_command);
    }
    let cmd = stage_command(ffmpeg, &job.title, &job.output, job.range);
    let run = runner_for(&job.title);
    with_chapter_file(job, || {
        run(
            runner,
            &cmd,
            &job.output,
            job.duration_secs(),
            on_progress,
            cancel,
        )
    })
}
