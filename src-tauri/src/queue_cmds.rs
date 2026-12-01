//! Background queue: scheduler thread, persistence and commands (Task_13).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use plattenbau_core::encode;
use plattenbau_core::process::CancelToken;
use plattenbau_core::queue::{
    self, Action, Event, FfmpegExecutor, Job, JobStatus, LoggingExecutor, Queue, QueueStore, claim,
    execute_action, job_work_dir, remove_stale_work_dirs, transition,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::meta::MetaState;

static QUEUE: OnceLock<&'static Mutex<Queue>> = OnceLock::new();

pub struct QueueState {
    store: Mutex<Option<QueueStore>>,
    /// One token per running job; an entry means "a run of this job has not ended yet".
    tokens: Mutex<HashMap<u64, CancelToken>>,
    dirty: AtomicBool,
    work_root: Mutex<PathBuf>,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            store: Mutex::new(None),
            tokens: Mutex::new(HashMap::new()),
            dirty: AtomicBool::new(false),
            work_root: Mutex::new(PathBuf::new()),
        }
    }
}

pub fn queue() -> &'static Mutex<Queue> {
    QUEUE.get_or_init(|| Box::leak(Box::new(Mutex::new(Queue::default()))))
}

fn lock_queue() -> MutexGuard<'static, Queue> {
    queue::lock(queue())
}

/// Is a running job reading from `source` right now (see `Queue::reads_from`)?
pub fn reads_from(source: &Path) -> bool {
    lock_queue().reads_from(source)
}

fn emit(app: &AppHandle) {
    let _ = app.emit("queue-changed", &*lock_queue());
}

/// Default work folder plus the one from the settings (if any).
fn work_roots(app: &AppHandle) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(w) = app.state::<QueueState>().work_root.lock()
        && !w.as_os_str().is_empty()
    {
        roots.push(w.clone());
    }
    if let Ok(s) = app.state::<MetaState>().load_settings()
        && !s.work_dir.is_empty()
        && !roots.contains(&PathBuf::from(&s.work_dir))
    {
        roots.push(PathBuf::from(s.work_dir));
    }
    roots
}

/// Load the stored queue and start the scheduler thread.
pub fn init(app: &AppHandle, store_path: PathBuf, work_root: PathBuf) {
    let state = app.state::<QueueState>();
    let store = QueueStore::new(store_path);
    let loaded = match store.load() {
        Ok(loaded) => {
            crate::log(app, &format!("queue loaded: {} job(s)", loaded.jobs.len()));
            *lock_queue() = loaded;
            true
        }
        Err(e) => {
            // Start empty, but keep the unreadable file: the next save would destroy it.
            let copy = store.backup_broken();
            crate::log(
                app,
                &format!("queue could not be loaded ({e}); copy kept: {copy:?}"),
            );
            false
        }
    };
    if let Ok(mut s) = state.store.lock() {
        *s = Some(store);
    }
    if let Ok(mut w) = state.work_root.lock() {
        *w = work_root;
    }
    let ids: Vec<u64> = lock_queue().jobs.iter().map(|j| j.id).collect();
    for root in work_roots(app) {
        let parts = plattenbau_core::archive::cleanup_parts(&root);
        // Staged titles of jobs that no longer exist (cancelled and removed, old crashes).
        let dirs = if loaded {
            remove_stale_work_dirs(&root, &ids)
        } else {
            0
        };
        if parts + dirs > 0 {
            crate::log(
                app,
                &format!(
                    "work folder {}: removed {parts} partial file(s), {dirs} stale job folder(s)",
                    root.display()
                ),
            );
        }
    }
    if let Ok(s) = app.state::<MetaState>().load_settings()
        && !s.target_dir.is_empty()
    {
        plattenbau_core::archive::cleanup_parts(&PathBuf::from(&s.target_dir));
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut save_error: Option<String> = None;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            tick(&app);
            let state = app.state::<QueueState>();
            if state.dirty.swap(false, Ordering::SeqCst) {
                // Progress alone does not touch the disk (see `save_if_changed`).
                let saved = match state.store.lock() {
                    Ok(s) => s
                        .as_ref()
                        .map(|store| store.save_if_changed(&lock_queue()).map(|_| ())),
                    Err(_) => None,
                };
                let error = saved.and_then(|r| r.err()).map(|e| e.to_string());
                if error != save_error {
                    if let Some(e) = &error {
                        crate::log(&app, &format!("queue could not be saved: {e}"));
                    }
                    save_error = error;
                }
                emit(&app);
            }
        }
    });
}

fn tick(app: &AppHandle) {
    let meta = app.state::<MetaState>();
    let settings = match meta.load_settings() {
        Ok(s) => s,
        Err(_) => return,
    };
    let state = app.state::<QueueState>();
    let in_use = crate::direct_sources(app);
    let started: Vec<(Action, CancelToken)> = {
        let mut q = lock_queue();
        let Ok(mut tokens) = state.tokens.lock() else {
            return;
        };
        // Disc jobs wait while the analysis or a quick export still reads their disc.
        let blocked: Vec<u64> = q
            .jobs
            .iter()
            .filter(|j| {
                j.from_drive
                    && j.status == JobStatus::Waiting
                    && in_use.iter().any(|p| j.uses_source(p))
            })
            .map(|j| j.id)
            .collect();
        // Marks the jobs as running right away; a job whose previous run has not ended
        // yet (cancel + retry) is not started a second time.
        let actions = claim(&mut q, settings.parallel_encodes.max(1) as usize, &|id| {
            tokens.contains_key(&id) || blocked.contains(&id)
        });
        actions
            .into_iter()
            .map(|a| {
                let token = CancelToken::new();
                tokens.insert(a.job_id(), token.clone());
                (a, token)
            })
            .collect()
    };
    for (action, token) in started {
        spawn_action(app.clone(), action, token);
    }
}

/// Where staged titles are written: the folder from the settings, else the default one.
fn work_root_for_new_files(app: &AppHandle) -> PathBuf {
    let configured = app
        .state::<MetaState>()
        .load_settings()
        .map(|s| s.work_dir)
        .unwrap_or_default();
    if configured.is_empty() {
        app.state::<QueueState>()
            .work_root
            .lock()
            .map(|w| w.clone())
            .unwrap_or_default()
    } else {
        PathBuf::from(configured)
    }
}

/// Ends a run whatever happens: frees the job for the next run and refreshes the UI.
struct Running {
    app: AppHandle,
    id: u64,
    token: CancelToken,
}

impl Drop for Running {
    fn drop(&mut self) {
        if std::thread::panicking() {
            fail(
                &self.app,
                self.id,
                "Interner Fehler bei der Verarbeitung. Einzelheiten stehen in der Protokolldatei.",
            );
        }
        let state = self.app.state::<QueueState>();
        if let Ok(mut tokens) = state.tokens.lock()
            && tokens.get(&self.id).is_some_and(|t| t.same_as(&self.token))
        {
            tokens.remove(&self.id);
        }
        state.dirty.store(true, Ordering::SeqCst);
        emit(&self.app);
    }
}

fn spawn_action(app: AppHandle, action: Action, token: CancelToken) {
    std::thread::spawn(move || {
        let id = action.job_id();
        let _running = Running {
            app: app.clone(),
            id,
            token: token.clone(),
        };
        let Ok(paths) = crate::ffmpeg_paths() else {
            fail(&app, id, "FFmpeg wurde nicht gefunden.");
            return;
        };
        let job = lock_queue().jobs.iter().find(|j| j.id == id).cloned();
        let work_root = work_root_for_new_files(&app);
        if let Some(job) = &job {
            use plattenbau_core::archive::{SystemDiskSpace, check_space};
            let problem = match action {
                // Reading copies the titles losslessly into the work folder first.
                Action::StartRead(_) => {
                    check_space(&SystemDiskSpace, &work_root, job.remaining_staging_mb())
                        .err()
                        .map(|e| format!("Arbeitsordner {}: {e}", work_root.display()))
                }
                Action::StartEncode(_) => {
                    let target = job
                        .items
                        .first()
                        .map(|i| i.output.clone())
                        .unwrap_or_default();
                    check_space(&SystemDiskSpace, &target, job.remaining_output_mb())
                        .err()
                        .map(|e| e.to_string())
                }
            };
            if let Some(message) = problem {
                fail(&app, id, &message);
                return;
            }
        }
        let profile = job.and_then(|j| j.profile);
        let encoder = match &profile {
            Some(p) => {
                let hw = crate::hw_encoders(&app, &paths.ffmpeg);
                encode::choose_encoder(p.encoder, p.codec, &hw)
            }
            None => String::new(),
        };
        let exec = LoggingExecutor {
            inner: FfmpegExecutor {
                runner: Box::new(crate::runner(&app)),
                ffmpeg: paths.ffmpeg,
                encoder: encoder.clone(),
                work_root,
                http: Some(app.state::<MetaState>().http()),
            },
            log: crate::event_log(&app),
        };
        let app2 = app.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            app2.state::<QueueState>()
                .dirty
                .store(true, Ordering::SeqCst);
        });
        crate::log(
            &app,
            &format!("job {id}: {action:?} starts (encoder: {encoder:?})"),
        );
        // The job is already marked as running (`claim`); `execute_action` takes it from there.
        execute_action(queue(), action, &exec, &token, notify);
        let end = lock_queue()
            .jobs
            .iter()
            .find(|j| j.id == id)
            .map(|j| (j.status, j.error.clone()));
        crate::log(&app, &format!("job {id}: {action:?} ended: {end:?}"));
        after_action(&app, id, action);
    });
}

/// Mark a job that was just started as failed (it never got to run).
fn fail(app: &AppHandle, id: u64, msg: &str) {
    crate::log(app, &format!("job {id} failed: {msg}"));
    if let Some(j) = lock_queue().job_mut(id)
        && matches!(j.status, JobStatus::Reading | JobStatus::Encoding)
    {
        j.status = JobStatus::Failed;
        j.error = Some(msg.to_string());
    }
}

fn changed(state: &QueueState, app: &AppHandle) {
    state.dirty.store(true, Ordering::SeqCst);
    emit(app);
}

#[tauri::command]
pub fn queue_get() -> Queue {
    lock_queue().clone()
}

/// Add a prepared job (built by `crate::build_job`).
pub fn add_job(job_builder: impl FnOnce(u64) -> Job, state: &QueueState, app: &AppHandle) -> u64 {
    let id = {
        let mut q = lock_queue();
        let id = q.next_id();
        q.jobs.push(job_builder(id));
        id
    };
    changed(state, app);
    id
}

#[tauri::command]
pub fn queue_pause(app: AppHandle, state: State<'_, QueueState>, paused: bool) {
    lock_queue().paused = paused;
    crate::log(&app, &format!("queue paused: {paused}"));
    changed(&state, &app);
}

#[tauri::command]
pub fn queue_cancel(app: AppHandle, state: State<'_, QueueState>, id: u64) {
    if let Some(j) = lock_queue().job_mut(id)
        && let Ok(s) = transition(j.status, Event::Cancel)
    {
        j.status = s;
    }
    crate::log(&app, &format!("job {id}: cancelled by the user"));
    if let Ok(t) = state.tokens.lock()
        && let Some(tok) = t.get(&id)
    {
        tok.cancel();
    }
    changed(&state, &app);
}

#[tauri::command]
pub fn queue_remove(app: AppHandle, state: State<'_, QueueState>, id: u64) -> bool {
    let ok = lock_queue().remove(id);
    if ok {
        // Staged titles of a disc can be several gigabytes: do not leave them behind.
        for root in work_roots(&app) {
            let _ = std::fs::remove_dir_all(job_work_dir(&root, id));
        }
        crate::log(&app, &format!("job {id}: removed"));
    }
    changed(&state, &app);
    ok
}

#[tauri::command]
pub fn queue_move(app: AppHandle, state: State<'_, QueueState>, id: u64, delta: i64) {
    lock_queue().move_job(id, delta);
    changed(&state, &app);
}

#[tauri::command]
pub fn queue_retry(app: AppHandle, state: State<'_, QueueState>, id: u64) -> bool {
    let ok = lock_queue().retry(id);
    crate::log(&app, &format!("job {id}: retry requested ({ok})"));
    changed(&state, &app);
    ok
}

/// Comfort features after a step: auto-eject after reading, notifications (Task_15).
fn after_action(app: &AppHandle, id: u64, action: Action) {
    let Ok(settings) = app.state::<MetaState>().load_settings() else {
        return;
    };
    let Some(job) = lock_queue().jobs.iter().find(|j| j.id == id).cloned() else {
        return;
    };
    // The disc is free once it has been read (staging) or archived directly (remux).
    let disc_done = match action {
        Action::StartRead(_) => job.status == JobStatus::Staged,
        Action::StartEncode(_) => {
            job.status == JobStatus::Done && job.from_drive && job.profile.is_none()
        }
    };
    if settings.auto_eject
        && disc_done
        && job.from_drive
        && let Some(letter) = job
            .items
            .first()
            .and_then(|i| plattenbau_core::report::drive_letter_of(&i.title))
    {
        use plattenbau_core::drives::DriveProvider;
        let _ = plattenbau_core::drives::SystemDrives.eject(&letter);
    }
    if !settings.notify {
        return;
    }
    let body = match job.status {
        JobStatus::Done => Some(format!("Fertig: {}", job.label)),
        JobStatus::Failed => Some(format!(
            "Fehler bei {}: {}",
            job.label,
            job.error.clone().unwrap_or_default()
        )),
        JobStatus::Staged if disc_done => Some(format!(
            "Disc eingelesen – die nächste kann rein: {}",
            job.label
        )),
        _ => None,
    };
    if let Some(body) = body {
        let _ = app
            .notification()
            .builder()
            .title("Plattenbau")
            .body(body)
            .show();
    }
    let idle = lock_queue().jobs.iter().all(|j| {
        !matches!(
            j.status,
            JobStatus::Waiting | JobStatus::Reading | JobStatus::Staged | JobStatus::Encoding
        )
    });
    if idle {
        let _ = app
            .notification()
            .builder()
            .title("Plattenbau")
            .body("Die Warteschlange ist abgearbeitet.")
            .show();
    }
}

#[tauri::command]
pub fn queue_report() -> String {
    plattenbau_core::report::report_text(&lock_queue().jobs)
}

/// Save the report as a text file in the archive folder; returns its path.
#[tauri::command]
pub fn save_report(log: State<'_, crate::LogState>, target_dir: String) -> Result<String, String> {
    // Whoever reads the report after a failure should find the details as well.
    let text = format!(
        "{}\nProtokolldatei mit allen Einzelheiten: {}\n",
        queue_report(),
        log.0.path().display()
    );
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = PathBuf::from(target_dir).join(format!("Plattenbau-Bericht-{secs}.txt"));
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}
