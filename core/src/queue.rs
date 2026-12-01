//! Job queue: model, state machine, scheduler, persistence and execution.
//!
//! Disc jobs with a compression profile are read losslessly (all streams, `-map 0`)
//! into a work folder first, so the disc is free for the next one while encoding runs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::applog::EventLog;
use crate::encode::OutputProfile;
use crate::export::{ExportJob, ProgressSink};
use crate::metadata::{Movie, Season, Series};
use crate::process::CancelToken;
use crate::source::{Title, TitleInput};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobStatus {
    Waiting,
    Reading,
    /// Read into the work folder, waiting for an encode slot.
    Staged,
    Encoding,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    StartRead,
    ReadDone,
    StartEncode,
    EncodeDone,
    Fail,
    Cancel,
    Retry,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("Ungültiger Statuswechsel: {from:?} + {event:?}")]
pub struct InvalidTransition {
    pub from: JobStatus,
    pub event: Event,
}

pub fn transition(from: JobStatus, event: Event) -> Result<JobStatus, InvalidTransition> {
    use Event::*;
    use JobStatus::*;
    let to = match (from, event) {
        (Waiting, StartRead) => Reading,
        (Reading, ReadDone) => Staged,
        (Waiting | Staged, StartEncode) => Encoding,
        (Encoding, EncodeDone) => Done,
        (Reading | Encoding, Fail) => Failed,
        (Waiting | Reading | Staged | Encoding, Cancel) => Cancelled,
        (Failed | Cancelled, Retry) => Waiting,
        _ => return Err(InvalidTransition { from, event }),
    };
    Ok(to)
}

/// What an item contains (for NFO files after the job).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemEpisode {
    pub season: u32,
    /// Empty = movie.
    pub episodes: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobItem {
    pub title: Title,
    pub range: Option<(f64, f64)>,
    pub output: PathBuf,
    pub episode: Option<ItemEpisode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobMetadata {
    pub series: Option<Series>,
    pub season: Option<Season>,
    pub movie: Option<Movie>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub label: String,
    pub from_drive: bool,
    pub items: Vec<JobItem>,
    /// `None` = lossless remux.
    pub profile: Option<OutputProfile>,
    pub metadata: Option<JobMetadata>,
    pub status: JobStatus,
    /// Next item to read / encode (completed items stay done after a restart).
    pub read_next: usize,
    pub encode_next: usize,
    pub staged: Vec<Option<PathBuf>>,
    pub item_percent: f64,
    pub eta_secs: Option<f64>,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    /// Human-readable job log (Task_14).
    #[serde(default)]
    pub log: Vec<String>,
}

impl Job {
    pub fn new(
        id: u64,
        label: String,
        from_drive: bool,
        items: Vec<JobItem>,
        profile: Option<OutputProfile>,
        metadata: Option<JobMetadata>,
    ) -> Self {
        let n = items.len();
        Self {
            id,
            label,
            from_drive,
            items,
            profile,
            metadata,
            status: JobStatus::Waiting,
            read_next: 0,
            encode_next: 0,
            staged: vec![None; n],
            item_percent: 0.0,
            eta_secs: None,
            error: None,
            warnings: Vec::new(),
            log: Vec::new(),
        }
    }

    /// Disc + compression → read to the work folder first.
    pub fn needs_staging(&self) -> bool {
        self.from_drive && self.profile.is_some()
    }

    /// Lossless disc jobs read straight from the drive while "encoding".
    fn encodes_from_drive(&self) -> bool {
        self.from_drive && self.profile.is_none()
    }

    /// Estimated size in MB of `items` with `profile`; an item that is only a part of
    /// its title (several episodes in one title) counts with that share.
    fn estimate_mb(items: &[JobItem], profile: Option<&OutputProfile>) -> f64 {
        items
            .iter()
            .map(|i| {
                let full = crate::encode::estimate_size_mb(&i.title, profile);
                match i.range {
                    Some((s, e)) => full * (e - s).max(0.0) / i.title.duration_secs.max(1.0),
                    None => full,
                }
            })
            .sum()
    }

    /// Space the archive files still to be written will need on the target drive.
    pub fn remaining_output_mb(&self) -> f64 {
        let open = &self.items[self.encode_next.min(self.items.len())..];
        Self::estimate_mb(open, self.profile.as_ref())
    }

    /// Space the titles still to be read will need in the work folder (lossless copies);
    /// zero for jobs that are not staged.
    pub fn remaining_staging_mb(&self) -> f64 {
        if !self.needs_staging() {
            return 0.0;
        }
        let open = &self.items[self.read_next.min(self.items.len())..];
        Self::estimate_mb(open, None)
    }

    /// Does this job take its video from `source` (a drive root, folder or file)?
    pub fn uses_source(&self, source: &Path) -> bool {
        let key = |p: &Path| {
            p.to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_lowercase()
        };
        let wanted = key(source);
        let below = format!("{wanted}/");
        self.items.iter().any(|i| {
            let (TitleInput::DvdTitle { path, .. } | TitleInput::File { path }) = &i.title.input;
            let path = key(path);
            path == wanted || path.starts_with(&below)
        })
    }

    pub fn percent(&self) -> f64 {
        let n = self.items.len().max(1) as f64;
        let cur = self.item_percent / 100.0;
        match self.status {
            JobStatus::Done => 100.0,
            JobStatus::Waiting | JobStatus::Failed | JobStatus::Cancelled => {
                if self.needs_staging() {
                    self.read_next as f64 / n * 50.0
                } else {
                    self.encode_next as f64 / n * 100.0
                }
            }
            JobStatus::Reading => (self.read_next as f64 + cur) / n * 50.0,
            JobStatus::Staged => 50.0,
            JobStatus::Encoding => {
                let p = (self.encode_next as f64 + cur) / n;
                if self.needs_staging() {
                    50.0 + p * 50.0
                } else {
                    p * 100.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
pub enum Action {
    StartRead(u64),
    StartEncode(u64),
}

impl Action {
    pub fn job_id(self) -> u64 {
        match self {
            Action::StartRead(id) | Action::StartEncode(id) => id,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub jobs: Vec<Job>,
    pub paused: bool,
}

impl Queue {
    pub fn next_id(&self) -> u64 {
        self.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1
    }

    pub fn job_mut(&mut self, id: u64) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// Move a job up (negative) or down (positive) in the order.
    pub fn move_job(&mut self, id: u64, delta: i64) {
        if let Some(i) = self.jobs.iter().position(|j| j.id == id) {
            let to = (i as i64 + delta).clamp(0, self.jobs.len() as i64 - 1) as usize;
            let job = self.jobs.remove(i);
            self.jobs.insert(to, job);
        }
    }

    /// Remove a job that is not running.
    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.jobs.len();
        self.jobs
            .retain(|j| j.id != id || matches!(j.status, JobStatus::Reading | JobStatus::Encoding));
        self.jobs.len() != before
    }

    pub fn retry(&mut self, id: u64) -> bool {
        match self.job_mut(id) {
            Some(j) => match transition(j.status, Event::Retry) {
                Ok(s) => {
                    j.status = s;
                    j.error = None;
                    true
                }
                Err(_) => false,
            },
            None => false,
        }
    }

    /// Is a running job reading from `source` (a drive root or folder) right now?
    /// A second reader on the same disc makes the drive seek back and forth until
    /// both crawl, so analysis and quick export have to wait.
    pub fn reads_from(&self, source: &Path) -> bool {
        self.jobs.iter().any(|j| {
            (j.status == JobStatus::Reading
                || (j.status == JobStatus::Encoding && j.encodes_from_drive()))
                && j.uses_source(source)
        })
    }

    pub fn overall_percent(&self) -> f64 {
        if self.jobs.is_empty() {
            return 0.0;
        }
        self.jobs.iter().map(Job::percent).sum::<f64>() / self.jobs.len() as f64
    }
}

/// Decide what to start: one reader (the drive), up to `max_encodes` encoders.
pub fn schedule(q: &Queue, max_encodes: usize) -> Vec<Action> {
    if q.paused {
        return Vec::new();
    }
    let mut actions = Vec::new();
    let drive_busy = q.jobs.iter().any(|j| {
        j.status == JobStatus::Reading
            || (j.status == JobStatus::Encoding && j.encodes_from_drive())
    });
    let mut drive_free = !drive_busy;
    let mut running = q
        .jobs
        .iter()
        .filter(|j| j.status == JobStatus::Encoding)
        .count();
    for j in &q.jobs {
        match j.status {
            JobStatus::Waiting if j.needs_staging() && drive_free => {
                actions.push(Action::StartRead(j.id));
                drive_free = false;
            }
            JobStatus::Waiting if j.encodes_from_drive() => {
                if drive_free && running < max_encodes {
                    actions.push(Action::StartEncode(j.id));
                    drive_free = false;
                    running += 1;
                }
            }
            JobStatus::Staged | JobStatus::Waiting
                if (!j.needs_staging() || j.status == JobStatus::Staged)
                    && running < max_encodes =>
            {
                actions.push(Action::StartEncode(j.id));
                running += 1;
            }
            _ => {}
        }
    }
    actions
}

/// [`schedule`] and mark the chosen jobs as running right away, so the next call does not
/// start them a second time. Jobs for which `busy` is true are left alone: their previous
/// run has not ended yet (e.g. "cancel" immediately followed by "retry").
pub fn claim(q: &mut Queue, max_encodes: usize, busy: &dyn Fn(u64) -> bool) -> Vec<Action> {
    let mut actions = schedule(q, max_encodes);
    actions.retain(|a| !busy(a.job_id()));
    for a in &actions {
        let event = match a {
            Action::StartRead(_) => Event::StartRead,
            Action::StartEncode(_) => Event::StartEncode,
        };
        if let Some(j) = q.job_mut(a.job_id())
            && let Ok(s) = transition(j.status, event)
        {
            j.status = s;
            j.item_percent = 0.0;
            j.eta_secs = None;
        }
    }
    actions
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Warteschlange konnte nicht gelesen werden: {0}")]
    Read(String),
    #[error("Warteschlange konnte nicht gespeichert werden: {0}")]
    Write(String),
}

/// JSON persistence in the app data folder.
pub struct QueueStore {
    path: PathBuf,
    /// What [`QueueStore::save_if_changed`] wrote last.
    last_saved: Mutex<Option<String>>,
}

impl QueueStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_saved: Mutex::new(None),
        }
    }

    /// Load and normalize: interrupted work restarts its current item.
    pub fn load(&self) -> Result<Queue, StoreError> {
        let mut q: Queue = match std::fs::read_to_string(&self.path) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| StoreError::Read(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Queue::default()),
            Err(e) => return Err(StoreError::Read(e.to_string())),
        };
        for j in &mut q.jobs {
            j.status = match j.status {
                JobStatus::Reading => JobStatus::Waiting,
                JobStatus::Encoding if j.needs_staging() && j.read_next >= j.items.len() => {
                    JobStatus::Staged
                }
                JobStatus::Encoding => JobStatus::Waiting,
                s => s,
            };
            j.item_percent = 0.0;
            j.eta_secs = None;
        }
        Ok(q)
    }

    pub fn save(&self, q: &Queue) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(q).map_err(|e| StoreError::Write(e.to_string()))?;
        self.write(&text)
    }

    /// Save unless nothing lasting changed since the last call; returns whether it wrote.
    /// Progress and remaining time are left out: they change twice a second while a job
    /// runs and are reset by [`QueueStore::load`] anyway.
    pub fn save_if_changed(&self, q: &Queue) -> Result<bool, StoreError> {
        let mut lasting = q.clone();
        for j in &mut lasting.jobs {
            j.item_percent = 0.0;
            j.eta_secs = None;
        }
        let text =
            serde_json::to_string_pretty(&lasting).map_err(|e| StoreError::Write(e.to_string()))?;
        let mut last = self.last_saved.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_deref() == Some(text.as_str()) {
            return Ok(false);
        }
        self.write(&text)?;
        *last = Some(text);
        Ok(true)
    }

    fn write(&self, text: &str) -> Result<(), StoreError> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d).map_err(|e| StoreError::Write(e.to_string()))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| StoreError::Write(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| StoreError::Write(e.to_string()))
    }

    /// Copy a queue file that could not be read next to it (`queue.broken.json`), so the
    /// next save does not destroy it. Returns the copy, `None` if there was nothing to copy.
    pub fn backup_broken(&self) -> Option<PathBuf> {
        let copy = self.path.with_extension("broken.json");
        std::fs::copy(&self.path, &copy).ok().map(|_| copy)
    }
}

/// Work folder of one job below the work root (staged titles of a disc).
pub fn job_work_dir(work_root: &Path, id: u64) -> PathBuf {
    work_root.join(format!("job-{id}"))
}

/// Delete `job-<id>` folders below `work_root` whose job is not in `keep` (cancelled and
/// removed jobs would otherwise leave gigabytes of staged video behind). Returns the count.
pub fn remove_stale_work_dirs(work_root: &Path, keep: &[u64]) -> usize {
    let Ok(entries) = std::fs::read_dir(work_root) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let id = e
                .file_name()
                .to_str()
                .and_then(|n| n.strip_prefix("job-"))
                .and_then(|n| n.parse::<u64>().ok());
            let path = e.path();
            matches!(id, Some(id) if !keep.contains(&id))
                && path.is_dir()
                && std::fs::remove_dir_all(&path).is_ok()
        })
        .count()
}

/// Does the actual work for queue actions (real: FFmpeg; tests: fakes).
pub trait JobExecutor: Send + Sync {
    /// Read item `idx` losslessly into the work folder; returns the staged file.
    fn read_item(
        &self,
        job: &Job,
        idx: usize,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<PathBuf, String>;
    /// Produce the final archive file for item `idx` (from `input` if staged).
    fn encode_item(
        &self,
        job: &Job,
        idx: usize,
        input: Option<&Path>,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(), String>;
    /// After the last item: metadata, cleanup. Returns warnings.
    fn finish(&self, job: &Job) -> Vec<String>;
}

/// Lock the queue even if a thread panicked while holding it: a poisoned lock must not
/// freeze every other job (and the display) for good.
pub fn lock(q: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    q.lock().unwrap_or_else(|e| e.into_inner())
}

fn apply(q: &Mutex<Queue>, id: u64, f: impl FnOnce(&mut Job)) -> Option<Job> {
    let mut g = lock(q);
    let j = g.job_mut(id)?;
    f(j);
    Some(j.clone())
}

fn progress_sink(
    q: &'static Mutex<Queue>,
    id: u64,
    notify: std::sync::Arc<dyn Fn() + Send + Sync>,
) -> ProgressSink {
    Box::new(move |u| {
        apply(q, id, |j| {
            j.item_percent = u.percent;
            j.eta_secs = u.eta_secs;
        });
        notify();
    })
}

/// Run one scheduled action to completion. `q` must live for the whole program
/// (the Tauri app keeps it in a `static`/leaked box; tests leak it too).
///
/// The job may already be marked as running (see [`claim`]). A run only ever touches a
/// job that is still in *its* running state: once the job was cancelled, retried or
/// otherwise taken away, the run ends without changing the status again.
pub fn execute_action(
    q: &'static Mutex<Queue>,
    action: Action,
    exec: &dyn JobExecutor,
    cancel: &CancelToken,
    notify: std::sync::Arc<dyn Fn() + Send + Sync>,
) {
    let (id, start, done) = match action {
        Action::StartRead(id) => (id, Event::StartRead, Event::ReadDone),
        Action::StartEncode(id) => (id, Event::StartEncode, Event::EncodeDone),
    };
    let Some(job) = apply(q, id, |j| {
        if let Ok(s) = transition(j.status, start) {
            j.status = s;
            j.item_percent = 0.0;
        }
    }) else {
        return;
    };
    notify();
    let is_read = matches!(action, Action::StartRead(_));
    let (first, running) = if is_read {
        (job.read_next, JobStatus::Reading)
    } else {
        (job.encode_next, JobStatus::Encoding)
    };
    for idx in first..job.items.len() {
        let current = lock(q).jobs.iter().find(|j| j.id == id).cloned();
        let Some(current) = current else { return };
        if current.status != running || cancel.is_cancelled() {
            return;
        }
        let sink = progress_sink(q, id, notify.clone());
        let started = std::time::Instant::now();
        let target = current.items[idx].output.display().to_string();
        apply(q, id, |j| {
            j.log.push(format!(
                "{} Titel {} → {}",
                if is_read { "Einlesen" } else { "Schreiben" },
                j.items[idx].title.number,
                target
            ))
        });
        let result = if is_read {
            exec.read_item(&current, idx, sink, cancel).map(Some)
        } else {
            let staged = current.staged.get(idx).cloned().flatten();
            exec.encode_item(&current, idx, staged.as_deref(), sink, cancel)
                .map(|_| None)
        };
        match result {
            Ok(staged) => {
                apply(q, id, |j| {
                    if is_read {
                        j.staged[idx] = staged;
                        j.read_next = idx + 1;
                    } else {
                        j.encode_next = idx + 1;
                    }
                    j.item_percent = 0.0;
                    j.log.push(format!(
                        "  fertig nach {:.0} s",
                        started.elapsed().as_secs_f64()
                    ));
                });
            }
            Err(e) => {
                apply(q, id, |j| {
                    j.log.push(format!("  Fehler: {e}"));
                    // Not ours any more (e.g. cancelled and already retried): hands off.
                    if j.status != running {
                        return;
                    }
                    if cancel.is_cancelled() {
                        j.status = JobStatus::Cancelled;
                    } else {
                        j.status = JobStatus::Failed;
                        j.error = Some(e);
                    }
                });
                notify();
                return;
            }
        }
        notify();
    }
    let snapshot = lock(q).jobs.iter().find(|j| j.id == id).cloned();
    let Some(snapshot) = snapshot.filter(|j| j.status == running) else {
        return;
    };
    let warnings = if is_read {
        Vec::new()
    } else {
        exec.finish(&snapshot)
    };
    apply(q, id, |j| {
        if j.status == running
            && let Ok(s) = transition(j.status, done)
        {
            j.status = s;
        }
        j.item_percent = 0.0;
        j.eta_secs = None;
        j.warnings.extend(warnings);
    });
    notify();
}

/// Run everything sequentially until nothing is left to do (tests, CLI).
pub fn run_until_idle(q: &'static Mutex<Queue>, exec: &dyn JobExecutor, max_encodes: usize) {
    loop {
        let actions = schedule(&lock(q), max_encodes);
        if actions.is_empty() {
            return;
        }
        for a in actions {
            execute_action(q, a, exec, &CancelToken::new(), std::sync::Arc::new(|| {}));
        }
    }
}

/// The real executor: FFmpeg for reading/encoding, NFO/artwork at the end.
pub struct FfmpegExecutor {
    pub runner: Box<dyn crate::process::ProcessRunner>,
    pub ffmpeg: PathBuf,
    /// Concrete encoder name (from `encode::choose_encoder`).
    pub encoder: String,
    pub work_root: PathBuf,
    pub http: Option<std::sync::Arc<crate::metadata::HttpClient>>,
}

impl FfmpegExecutor {
    fn work_dir(&self, job: &Job) -> PathBuf {
        job_work_dir(&self.work_root, job.id)
    }
}

/// Decorator that writes every step of a job to the persistent log.
pub struct LoggingExecutor<E> {
    pub inner: E,
    pub log: Arc<dyn EventLog>,
}

impl<E> LoggingExecutor<E> {
    fn start(&self, verb: &str, job: &Job, idx: usize) {
        let item = &job.items[idx];
        let range = item
            .range
            .map(|(s, e)| format!(" range {s:.0}-{e:.0} s"))
            .unwrap_or_default();
        self.log.log(&format!(
            "job {} \"{}\": {verb} item {}/{} title {}{range} -> {}",
            job.id,
            job.label,
            idx + 1,
            job.items.len(),
            item.title.number,
            item.output.display()
        ));
    }

    fn end<T>(
        &self,
        job: &Job,
        idx: usize,
        started: Instant,
        result: &Result<T, String>,
        extra: &str,
    ) {
        let secs = started.elapsed().as_secs();
        let what = format!("job {} item {}/{}", job.id, idx + 1, job.items.len());
        match result {
            Ok(_) => self.log.log(&format!("{what} ok after {secs} s{extra}")),
            Err(e) => self.log.log(&format!("{what} FAILED after {secs} s: {e}")),
        }
    }
}

impl<E: JobExecutor> JobExecutor for LoggingExecutor<E> {
    fn read_item(
        &self,
        job: &Job,
        idx: usize,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<PathBuf, String> {
        self.start("read", job, idx);
        let started = Instant::now();
        let result = self.inner.read_item(job, idx, sink, cancel);
        let staged = result
            .as_ref()
            .map(|p| format!(", staged as {}", p.display()))
            .unwrap_or_default();
        self.end(job, idx, started, &result, &staged);
        result
    }

    fn encode_item(
        &self,
        job: &Job,
        idx: usize,
        input: Option<&Path>,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(), String> {
        self.start("write", job, idx);
        let started = Instant::now();
        let result = self.inner.encode_item(job, idx, input, sink, cancel);
        self.end(job, idx, started, &result, "");
        result
    }

    fn finish(&self, job: &Job) -> Vec<String> {
        let warnings = self.inner.finish(job);
        self.log.log(&format!(
            "job {} finished, {} warning(s)",
            job.id,
            warnings.len()
        ));
        for w in &warnings {
            self.log.log(&format!("job {} warning: {w}", job.id));
        }
        warnings
    }
}

impl JobExecutor for FfmpegExecutor {
    fn read_item(
        &self,
        job: &Job,
        idx: usize,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<PathBuf, String> {
        let item = &job.items[idx];
        let dir = self.work_dir(job);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let out = dir.join(format!("item-{idx}.mkv"));
        let export = ExportJob {
            title: item.title.clone(),
            output: out.clone(),
            range: item.range,
        };
        crate::export::run_stage(
            self.runner.as_ref(),
            &self.ffmpeg,
            &export,
            sink,
            cancel.clone(),
        )
        .map_err(|e| e.to_string())?;
        Ok(out)
    }

    fn encode_item(
        &self,
        job: &Job,
        idx: usize,
        input: Option<&Path>,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(), String> {
        let item = &job.items[idx];
        let mut title = item.title.clone();
        let mut range = item.range;
        if let Some(staged) = input {
            title.input = TitleInput::File {
                path: staged.to_path_buf(),
            };
            if let Some((s, e)) = range {
                title.duration_secs = e - s;
            }
            range = None;
        }
        if let Some(dir) = item.output.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let export = ExportJob {
            title,
            output: item.output.clone(),
            range,
        };
        match &job.profile {
            Some(p) => crate::encode::run_encode(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                p,
                &self.encoder,
                sink,
                cancel.clone(),
            ),
            None => crate::export::run_export(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                sink,
                cancel.clone(),
            ),
        }
        .map_err(|e| e.to_string())
    }

    fn finish(&self, job: &Job) -> Vec<String> {
        let mut warnings = Vec::new();
        if let (Some(meta), Some(http)) = (&job.metadata, &self.http) {
            let input = match (&meta.series, &meta.movie) {
                (Some(series), _) => Some(crate::nfo::MetadataInput::Series {
                    series: series.clone(),
                    season: meta.season.clone(),
                }),
                (None, Some(movie)) => Some(crate::nfo::MetadataInput::Movie {
                    movie: movie.clone(),
                }),
                _ => None,
            };
            if let Some(input) = input {
                let items: Vec<crate::nfo::ArchiveItem> = job
                    .items
                    .iter()
                    .filter(|i| i.output.is_file())
                    .filter_map(|i| {
                        let e = i.episode.as_ref()?;
                        Some(crate::nfo::ArchiveItem {
                            video: i.output.clone(),
                            season: e.season,
                            episodes: e.episodes.clone(),
                        })
                    })
                    .collect();
                warnings = crate::nfo::write_archive_metadata(
                    http,
                    self.runner.as_ref(),
                    &self.ffmpeg,
                    &input,
                    &items,
                );
            }
        }
        let profile = match &job.profile {
            Some(p) => format!(
                "{:?} {:?} {:?} ({})",
                p.codec, p.container, p.quality, self.encoder
            ),
            None => "Verlustfrei (Remux)".to_string(),
        };
        for item in job.items.iter().filter(|i| i.output.is_file()) {
            let (season, episodes) = match &item.episode {
                Some(e) if !e.episodes.is_empty() => (Some(e.season), e.episodes.clone()),
                _ => (None, Vec::new()),
            };
            match crate::archive::ManifestEntry::describe(
                &item.output,
                season,
                episodes,
                &job.label,
                &profile,
            )
            .and_then(|entry| crate::archive::add_to_manifest(&item.output, entry))
            {
                Ok(()) => {}
                Err(e) => warnings.push(format!(
                    "Prüfsumme für {} fehlt: {e}",
                    item.output.display()
                )),
            }
        }
        let _ = std::fs::remove_dir_all(self.work_dir(job));
        warnings
    }
}
