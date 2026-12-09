//! Job queue: model, state machine, scheduler, persistence and execution.
//!
//! Disc jobs with a compression profile are read losslessly (all streams, `-map 0`)
//! into a work folder first, so the disc is free for the next one while encoding runs.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::encode::OutputProfile;
use crate::export::{ExportError, ExportJob, ProgressSink};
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
    /// Per-episode files, as set when the job was queued.
    #[serde(default)]
    pub sidecars: crate::nfo::SidecarOptions,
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
    /// The last failure was a read error: the rescue mode can help (Task_32).
    #[serde(default)]
    pub rescuable: bool,
    /// Read past unreadable spots instead of failing (Task_33).
    #[serde(default)]
    pub rescue: bool,
    /// Copy the title sector by sector before exporting (Task_34).
    #[serde(default)]
    pub rescue_sectors: bool,
    /// Ended in an earlier round (before a restart, or before the queue ran
    /// idle and got a new job): "Gesamt" leaves it out unless it is retried.
    #[serde(default)]
    pub earlier_round: bool,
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
            rescuable: false,
            rescue: false,
            rescue_sectors: false,
            earlier_round: false,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub jobs: Vec<Job>,
    pub paused: bool,
}

fn is_open(j: &Job) -> bool {
    !matches!(
        j.status,
        JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
    )
}

impl Queue {
    /// What the queue page needs, without metadata and title details.
    ///
    /// The queue goes to the WebView several times a second while a job runs,
    /// and Tauri embeds every event payload in a script it evaluates. With the
    /// full season texts, chapters and tracks of every disc this grew to
    /// megabytes per event and crashed the renderer during long encodes.
    pub fn ui_view(&self) -> Queue {
        let jobs = self
            .jobs
            .iter()
            .map(|j| Job {
                id: j.id,
                label: j.label.clone(),
                from_drive: j.from_drive,
                items: j
                    .items
                    .iter()
                    .map(|i| {
                        let mut title =
                            crate::source::Title::empty(i.title.number, i.title.input.clone());
                        title.duration_secs = i.title.duration_secs;
                        JobItem {
                            title,
                            range: i.range,
                            output: i.output.clone(),
                            episode: i.episode.clone(),
                        }
                    })
                    .collect(),
                profile: j.profile.clone(),
                metadata: None,
                status: j.status,
                read_next: j.read_next,
                encode_next: j.encode_next,
                staged: j.staged.clone(),
                item_percent: j.item_percent,
                eta_secs: j.eta_secs,
                error: j.error.clone(),
                warnings: j.warnings.clone(),
                log: j.log.clone(),
                rescuable: j.rescuable,
                rescue: j.rescue,
                rescue_sectors: j.rescue_sectors,
                earlier_round: j.earlier_round,
            })
            .collect();
        Queue {
            jobs,
            paused: self.paused,
        }
    }

    /// Nothing waits, reads or encodes any more.
    pub fn is_idle(&self) -> bool {
        !self.jobs.iter().any(is_open)
    }

    /// Append a job; on an idle queue it starts a new round.
    pub fn add(&mut self, job: Job) {
        if !self.jobs.iter().any(is_open) {
            self.close_round();
        }
        self.jobs.push(job);
    }

    /// Mark every ended job as belonging to an earlier round.
    fn close_round(&mut self) {
        for j in self.jobs.iter_mut().filter(|j| !is_open(j)) {
            j.earlier_round = true;
        }
    }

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

    /// Take finished (`Done`) jobs off the list and return them so the caller
    /// can delete their work folders. Failed and cancelled jobs stay for
    /// "Erneut". Archive files are never touched here.
    pub fn remove_finished(&mut self) -> Vec<Job> {
        let (gone, keep) = std::mem::take(&mut self.jobs)
            .into_iter()
            .partition(|j| j.status == JobStatus::Done);
        self.jobs = keep;
        gone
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

    /// Retry a failed job in rescue mode (gaps instead of failure).
    pub fn retry_rescue(&mut self, id: u64) -> bool {
        if !self.retry(id) {
            return false;
        }
        if let Some(j) = self.job_mut(id) {
            j.rescue = true;
            j.rescuable = false;
        }
        true
    }

    /// Retry a failed job with the sector-exact rescue (Task_34): only the
    /// sectors that stay unreadable are lost.
    pub fn retry_rescue_sectors(&mut self, id: u64) -> bool {
        if !self.retry_rescue(id) {
            return false;
        }
        if let Some(j) = self.job_mut(id) {
            j.rescue_sectors = true;
        }
        true
    }

    /// Progress of the current round (see `Job::earlier_round`).
    pub fn overall_percent(&self) -> f64 {
        let round: Vec<&Job> = self
            .jobs
            .iter()
            .filter(|j| is_open(j) || !j.earlier_round)
            .collect();
        if round.is_empty() {
            return 0.0;
        }
        round.iter().map(|j| j.percent()).sum::<f64>() / round.len() as f64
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
}

impl QueueStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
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
        // Jobs finished before the restart are not part of the new round.
        q.close_round();
        Ok(q)
    }

    pub fn save(&self, q: &Queue) -> Result<(), StoreError> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d).map_err(|e| StoreError::Write(e.to_string()))?;
        }
        let text = serde_json::to_string_pretty(q).map_err(|e| StoreError::Write(e.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| StoreError::Write(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| StoreError::Write(e.to_string()))
    }
}

/// Does the actual work for queue actions (real: FFmpeg; tests: fakes).
pub trait JobExecutor: Send + Sync {
    /// Read item `idx` losslessly into the work folder; returns the staged file
    /// and notes for the user (e.g. gaps of a rescue read).
    fn read_item(
        &self,
        job: &Job,
        idx: usize,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(PathBuf, Vec<String>), String>;
    /// Produce the final archive file for item `idx` (from `input` if staged);
    /// returns notes for the user.
    fn encode_item(
        &self,
        job: &Job,
        idx: usize,
        input: Option<&Path>,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<Vec<String>, String>;
    /// After the last item: metadata, cleanup. Returns warnings.
    fn finish(&self, job: &Job) -> Vec<String>;
}

fn apply(q: &Mutex<Queue>, id: u64, f: impl FnOnce(&mut Job)) -> Option<Job> {
    let mut g = q.lock().ok()?;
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
    let first = if is_read {
        job.read_next
    } else {
        job.encode_next
    };
    for idx in first..job.items.len() {
        let current = q
            .lock()
            .ok()
            .and_then(|g| g.jobs.iter().find(|j| j.id == id).cloned());
        let Some(current) = current else { return };
        if current.status == JobStatus::Cancelled || cancel.is_cancelled() {
            return;
        }
        let sink = progress_sink(q, id, notify.clone());
        let started = std::time::Instant::now();
        let target = current.items[idx].output.display().to_string();
        apply(q, id, |j| {
            let number = j.items[idx].title.number;
            // Reading before an encode only fills the work folder: the archive
            // (and its series folder) gets the file when it is encoded.
            j.log.push(if is_read {
                format!(
                    "Einlesen Titel {number} in den Arbeitsordner (Ziel beim Kodieren: {target})"
                )
            } else {
                format!("Schreiben Titel {number} → {target}")
            })
        });
        let result = if is_read {
            exec.read_item(&current, idx, sink, cancel)
                .map(|(path, notes)| (Some(path), notes))
        } else {
            let staged = current.staged.get(idx).cloned().flatten();
            exec.encode_item(&current, idx, staged.as_deref(), sink, cancel)
                .map(|notes| (None, notes))
        };
        match result {
            Ok((staged, notes)) => {
                apply(q, id, |j| {
                    for note in notes {
                        j.log.push(format!("  {note}"));
                        j.warnings.push(note);
                    }
                    if is_read {
                        if let Some(path) = &staged {
                            j.log
                                .push(format!("  zwischengespeichert: {}", path.display()));
                        }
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
                    if cancel.is_cancelled() {
                        j.status = JobStatus::Cancelled;
                    } else if let Ok(s) = transition(j.status, Event::Fail) {
                        j.status = s;
                        j.rescuable = e.starts_with(crate::export::READ_ERROR_PREFIX);
                        j.error = Some(e);
                    }
                });
                notify();
                return;
            }
        }
        notify();
    }
    let warnings = if is_read {
        Vec::new()
    } else {
        let snapshot = q
            .lock()
            .ok()
            .and_then(|g| g.jobs.iter().find(|j| j.id == id).cloned());
        snapshot.map(|j| exec.finish(&j)).unwrap_or_default()
    };
    apply(q, id, |j| {
        if let Ok(s) = transition(j.status, done) {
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
        let actions = match q.lock() {
            Ok(g) => schedule(&g, max_encodes),
            Err(_) => return,
        };
        if actions.is_empty() {
            return;
        }
        for a in actions {
            execute_action(q, a, exec, &CancelToken::new(), std::sync::Arc::new(|| {}));
        }
    }
}

/// Rescue mode applies to FFmpeg reads; MakeMKV cannot restart behind a gap.
/// Sector copy first: the person asked for it, or the analysis could not read
/// the title (`Title::rescue`, Task_41).
pub fn needs_sector_copy(job: &Job, title: &Title) -> bool {
    job.rescue_sectors || title.rescue.is_some()
}

/// Result of probing a sector copy again. A Blu-ray copy that cannot be
/// probed is still remuxed losslessly with every track (`-map 0:v/a?/s?`,
/// no track choice); a VOB without known streams, or an encode, fails.
pub fn after_reprobe(
    copy: Title,
    probed: Result<Title, crate::source::SourceError>,
    lossless: bool,
) -> Result<Title, String> {
    match probed {
        Ok(t) => Ok(t),
        Err(_) if lossless && matches!(copy.input, TitleInput::BlurayTitle { .. }) => {
            let mut t = copy;
            t.tracks = None;
            t.rescue = None;
            Ok(t)
        }
        Err(e) => Err(format!(
            "Titel {} wurde kopiert, ist aber nicht lesbar: {e}",
            copy.number
        )),
    }
}

/// While encoding: copy the title sector by sector first (not when it was
/// already staged). A lossless job always may; with a profile only a title
/// the analysis could not read, which cannot be read directly at all.
pub fn copies_while_encoding(job: &Job, title: &Title, staged: bool) -> bool {
    !staged && needs_sector_copy(job, title) && (job.profile.is_none() || title.rescue.is_some())
}

fn rescues(job: &Job, title: &Title) -> bool {
    job.rescue && !matches!(title.input, TitleInput::MakeMkvTitle { .. })
}

/// Notes for the job after a rescue read: what is missing, or that nothing is.
fn rescue_notes(title: &Title, report: &crate::rescue::RescueReport) -> Vec<String> {
    vec![format!(
        "Titel {} (Rettungsmodus): {}",
        title.number,
        report.summary()
    )]
}

/// Longest time the sector rescue reads one title before it fills the rest.
pub const SECTOR_RESCUE_LIMIT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// A title copied sector by sector into the work folder.
struct SectorCopy {
    title: Title,
    notes: Vec<String>,
    /// Image file or disc folder; removed once the export succeeded.
    path: PathBuf,
}

impl SectorCopy {
    fn remove(&self) {
        if self.path.is_dir() {
            let _ = std::fs::remove_dir_all(&self.path);
        } else {
            let _ = std::fs::remove_file(&self.path);
            let mut map = self.path.clone().into_os_string();
            map.push(".map.json");
            let _ = std::fs::remove_file(map);
        }
    }
}

fn sector_error(e: crate::rescue::sectors::SectorError) -> String {
    match e {
        crate::rescue::sectors::SectorError::Cancelled => ExportError::Cancelled.to_string(),
        other => other.to_string(),
    }
}

/// Copy `title` sector by sector into `dir` (DVD through libdvdcss, Blu-ray
/// stream files unit by unit). `None`: this input cannot be copied that way.
fn sector_copy(
    ffmpeg: &Path,
    dir: &Path,
    idx: usize,
    title: &Title,
    sink: &mut ProgressSink,
    cancel: &CancelToken,
) -> Result<Option<SectorCopy>, String> {
    use crate::rescue::sectors::{RescueOptions, SectorProgress, rescue_sectors};
    let started = std::time::Instant::now();
    let now = move || started.elapsed();
    let duration = title.duration_secs;
    let mut progress = |p: SectorProgress| {
        let fraction = if p.total > 0 {
            p.done as f64 / p.total as f64
        } else {
            1.0
        };
        sink(crate::export::ProgressUpdate {
            out_secs: duration * fraction,
            percent: (fraction * 100.0).clamp(0.0, 100.0),
            speed: None,
            eta_secs: None,
            done: false,
        });
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (rescued, report, path) = match &title.input {
        TitleInput::DvdTitle { path, title: n } => {
            let sectors = crate::dvd::ifo::title_sectors(path, *n).map_err(|e| e.to_string())?;
            let dll = crate::dvd::css::find_dll(ffmpeg)
                .ok_or("libdvdcss fehlt – die sektorgenaue Rettung braucht libdvdcss-2.dll.")?;
            let mut src = crate::dvd::css::DvdTitleSource::open(&dll, path, &sectors)?;
            let image = dir.join(format!("item-{idx}.vob"));
            let mut map = image.clone().into_os_string();
            map.push(".map.json");
            let opts = RescueOptions {
                block: 32,
                retries: 3,
                time_limit: Some(SECTOR_RESCUE_LIMIT),
            };
            let report = rescue_sectors(
                &mut src,
                &image,
                Path::new(&map),
                &opts,
                &now,
                cancel,
                &mut progress,
            )
            .map_err(sector_error)?;
            let mut t = title.clone();
            t.input = TitleInput::RescuedVob {
                path: image.clone(),
                ids: title.stream_ids.clone(),
            };
            // Gaps are filled now; fault tolerance would only add its own -fflags.
            t.structural_risk = false;
            (t, report, image)
        }
        TitleInput::BlurayTitle { path, playlist } => {
            let clips = title
                .bluray
                .as_ref()
                .map(|b| b.clips.clone())
                .filter(|c| !c.is_empty())
                .ok_or("Die Clips der Playlist sind unbekannt – bitte die Disc neu analysieren.")?;
            let dest = dir.join(format!("item-{idx}.bd"));
            let opts = RescueOptions {
                block: 32,
                retries: 3,
                time_limit: Some(SECTOR_RESCUE_LIMIT),
            };
            let r = crate::rescue::bluray::rescue_bluray_title(
                path,
                &clips,
                &dest,
                &opts,
                &now,
                cancel,
                &mut progress,
                &crate::rescue::bluray::open_file,
            )
            .map_err(sector_error)?;
            let mut t = title.clone();
            t.input = TitleInput::BlurayTitle {
                path: r.root.clone(),
                playlist: *playlist,
            };
            (t, r.report, dest)
        }
        _ => return Ok(None),
    };
    Ok(Some(SectorCopy {
        title: rescued,
        notes: vec![format!(
            "Titel {} (sektorgenau): {}",
            title.number,
            report.summary()
        )],
        path,
    }))
}

/// Name of the work folder the app puts next to the archive when the system
/// drive has less room (a dot folder: Jellyfin does not scan it).
pub const WORK_DIR_NAME: &str = ".plattenbau-arbeit";

/// Where to read a disc to before encoding. The default sits on the system
/// drive; a whole disc does not always fit there while the archive drive is
/// empty. The archive's work folder is taken when its volume has more room.
pub fn choose_work_root(
    default: &Path,
    job: &Job,
    disk: &dyn crate::archive::DiskSpace,
) -> PathBuf {
    let Some(archive) = job.items.first().and_then(|i| {
        crate::archive::media_dir_for(&i.output)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join(WORK_DIR_NAME))
    }) else {
        return default.to_path_buf();
    };
    match (disk.free_bytes(default), disk.free_bytes(&archive)) {
        (Some(here), Some(there)) if there > here => archive,
        _ => default.to_path_buf(),
    }
}

fn job_work_name(id: u64) -> String {
    format!("job-{id}")
}

/// Remove the folders holding the staged files of `job` (wherever the work
/// folder was when they were read).
pub fn remove_job_work(job: &Job) {
    let name = job_work_name(job.id);
    for staged in job.staged.iter().flatten() {
        if let Some(dir) = staged.parent()
            && dir.file_name().is_some_and(|n| n == name.as_str())
        {
            let _ = std::fs::remove_dir_all(dir);
            remove_empty_archive_work(dir.parent());
        }
    }
}

/// The work folder next to the archive goes once it is empty.
fn remove_empty_archive_work(dir: Option<&Path>) {
    if let Some(dir) = dir
        && dir.file_name().is_some_and(|n| n == WORK_DIR_NAME)
    {
        // `remove_dir` refuses a folder that is not empty.
        let _ = std::fs::remove_dir(dir);
    }
}

/// Remove `job-N` folders below `root` whose job is gone from the queue
/// (removed jobs, crashes). Returns the count.
pub fn cleanup_work_root(root: &Path, live_ids: &[u64]) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        let p = e.path();
        let id = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("job-"))
            .and_then(|n| n.parse::<u64>().ok());
        if let Some(id) = id
            && p.is_dir()
            && !live_ids.contains(&id)
            && std::fs::remove_dir_all(&p).is_ok()
        {
            removed += 1;
        }
    }
    remove_empty_archive_work(Some(root));
    removed
}

/// Reading failed: a full disk here is the work folder, not the archive.
fn stage_error(e: ExportError) -> String {
    match e {
        ExportError::DiskFull { .. } => format!(
            "Der Arbeitsordner ist voll. {e} Die Disc wird vor dem Kodieren dort zwischengespeichert; wählen Sie in den Einstellungen einen Arbeitsordner auf einer Festplatte mit mehr Platz."
        ),
        other => other.to_string(),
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
        self.work_root.join(job_work_name(job.id))
    }

    /// `sector_copy`; a title the analysis could not read has no streams
    /// yet, so its copy is probed for them.
    fn sector_copy(
        &self,
        dir: &Path,
        idx: usize,
        title: &Title,
        lossless: bool,
        sink: &mut ProgressSink,
        cancel: &CancelToken,
    ) -> Result<Option<SectorCopy>, String> {
        let Some(mut copy) = sector_copy(&self.ffmpeg, dir, idx, title, sink, cancel)? else {
            return Ok(None);
        };
        if title.rescue.is_some() {
            let ffprobe = crate::ffmpeg::ffprobe_beside(&self.ffmpeg);
            let runner = self.runner.as_ref();
            let probed = match &copy.title.input {
                TitleInput::RescuedVob { path, .. } => {
                    let path = path.clone();
                    Some(crate::source::reprobe_rescued(
                        runner,
                        &ffprobe,
                        &copy.title,
                        &path,
                    ))
                }
                TitleInput::BlurayTitle { .. } => Some(crate::source::reprobe_bluray_title(
                    runner,
                    &ffprobe,
                    &copy.title,
                )),
                _ => None,
            };
            if let Some(p) = probed {
                copy.title = after_reprobe(copy.title.clone(), p, lossless)?;
            }
        }
        Ok(Some(copy))
    }
}

impl JobExecutor for FfmpegExecutor {
    fn read_item(
        &self,
        job: &Job,
        idx: usize,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(PathBuf, Vec<String>), String> {
        let item = &job.items[idx];
        let dir = self.work_dir(job);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let out = dir.join(format!("item-{idx}.mkv"));
        let mut sink = sink;
        if needs_sector_copy(job, &item.title)
            && let Some(copy) = self.sector_copy(
                &dir,
                idx,
                &item.title,
                job.profile.is_none(),
                &mut sink,
                cancel,
            )?
        {
            let export = ExportJob {
                title: copy.title.clone(),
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
            .map_err(stage_error)?;
            copy.remove();
            return Ok((out, copy.notes));
        }
        let export = ExportJob {
            title: item.title.clone(),
            output: out.clone(),
            range: item.range,
        };
        if rescues(job, &item.title) {
            let report = crate::rescue::run_rescue(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                sink,
                cancel.clone(),
                crate::export::stage_command,
            )
            .map_err(stage_error)?;
            return Ok((out, rescue_notes(&item.title, &report)));
        }
        crate::export::run_stage(
            self.runner.as_ref(),
            &self.ffmpeg,
            &export,
            sink,
            cancel.clone(),
        )
        .map_err(stage_error)?;
        Ok((out, Vec::new()))
    }

    fn encode_item(
        &self,
        job: &Job,
        idx: usize,
        input: Option<&Path>,
        sink: ProgressSink,
        cancel: &CancelToken,
    ) -> Result<Vec<String>, String> {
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
        let mut sink = sink;
        let copy = if copies_while_encoding(job, &item.title, input.is_some()) {
            self.sector_copy(
                &self.work_dir(job),
                idx,
                &item.title,
                job.profile.is_none(),
                &mut sink,
                cancel,
            )?
        } else {
            None
        };
        if let Some(c) = &copy {
            title = c.title.clone();
        }
        let created = match item.output.parent() {
            Some(dir) => {
                crate::archive::create_dirs(dir).map_err(|e| format!("{}: {e}", dir.display()))?
            }
            None => Vec::new(),
        };
        let export = ExportJob {
            title,
            output: item.output.clone(),
            range,
        };
        let result = match &job.profile {
            Some(p) => crate::encode::run_encode(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                p,
                &self.encoder,
                sink,
                cancel.clone(),
            )
            .map(|()| copy.as_ref().map(|c| c.notes.clone()).unwrap_or_default()),
            None if copy.is_some() => crate::export::run_export(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                sink,
                cancel.clone(),
            )
            .map(|()| copy.as_ref().map(|c| c.notes.clone()).unwrap_or_default()),
            None if input.is_none() && rescues(job, &export.title) => crate::rescue::run_rescue(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                sink,
                cancel.clone(),
                crate::export::remux_command,
            )
            .map(|report| rescue_notes(&item.title, &report)),
            None => crate::export::run_export(
                self.runner.as_ref(),
                &self.ffmpeg,
                &export,
                sink,
                cancel.clone(),
            )
            .map(|()| Vec::new()),
        };
        if result.is_err() {
            // Nothing was archived: do not leave the empty folders behind.
            crate::archive::remove_empty_dirs(&created);
        } else if let Some(c) = &copy {
            c.remove();
        }
        result.map_err(|e| e.to_string())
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
                warnings = crate::nfo::write_archive_metadata_with(
                    http,
                    self.runner.as_ref(),
                    &self.ffmpeg,
                    &input,
                    &items,
                    &meta.sidecars,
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
        remove_job_work(job);
        warnings
    }
}
