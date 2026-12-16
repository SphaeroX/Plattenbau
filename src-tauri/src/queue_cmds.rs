//! Background queue: scheduler thread, persistence and commands (Task_13).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use plattenbau_core::encode;
use plattenbau_core::power::{
    SHUTDOWN_DELAY_SECS, ShutdownSwitch, abort_shutdown, schedule_shutdown,
};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::queue::{
    Action, Event, FfmpegExecutor, Job, JobStatus, Queue, QueueStore, WORK_DIR_NAME,
    choose_work_root, cleanup_work_root, execute_action, remove_job_work, schedule, transition,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::meta::MetaState;

static QUEUE: OnceLock<&'static Mutex<Queue>> = OnceLock::new();

pub struct QueueState {
    store: Mutex<Option<QueueStore>>,
    tokens: Mutex<HashMap<u64, CancelToken>>,
    dirty: AtomicBool,
    work_root: Mutex<PathBuf>,
    /// "Nach Abschluss herunterfahren" – memory only, off after every start.
    shutdown: ShutdownSwitch,
    /// Windows was told to shut down and can still be stopped.
    shutdown_pending: AtomicBool,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            store: Mutex::new(None),
            tokens: Mutex::new(HashMap::new()),
            dirty: AtomicBool::new(false),
            work_root: Mutex::new(PathBuf::new()),
            shutdown: ShutdownSwitch::default(),
            shutdown_pending: AtomicBool::new(false),
        }
    }
}

pub fn queue() -> &'static Mutex<Queue> {
    QUEUE.get_or_init(|| Box::leak(Box::new(Mutex::new(Queue::default()))))
}

/// Sends the slim queue (`Queue::ui_view`); the lock is released before the
/// event goes out so the workers are not held up by the WebView.
fn emit(app: &AppHandle) {
    let view = queue().lock().map(|q| q.ui_view());
    if let Ok(view) = view {
        let _ = app.emit("queue-changed", &view);
    }
}

/// Load the stored queue and start the scheduler thread.
pub fn init(app: &AppHandle, store_path: PathBuf, work_root: PathBuf) {
    let state = app.state::<QueueState>();
    let store = QueueStore::new(store_path);
    if let (Ok(loaded), Ok(mut q)) = (store.load(), queue().lock()) {
        *q = loaded;
    }
    if let Ok(mut s) = state.store.lock() {
        *s = Some(store);
    }
    if let Ok(mut w) = state.work_root.lock() {
        *w = work_root.clone();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Before the first tick, so no job writes yet; off the main thread
        // because it walks the whole (possibly sleeping) archive drive.
        startup_cleanup(&app, &work_root);
        let mut last_emit = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(400));
            tick(&app);
            let state = app.state::<QueueState>();
            if state.dirty.swap(false, Ordering::SeqCst) {
                if let (Ok(q), Ok(s)) = (queue().lock(), state.store.lock())
                    && let Some(store) = s.as_ref()
                {
                    let _ = store.save(&q);
                }
                if last_emit.elapsed() > Duration::from_millis(200) {
                    emit(&app);
                    last_emit = Instant::now();
                }
            }
        }
    });
}

/// Leftovers of crashes: `.part` files and staged discs of jobs that are gone.
fn startup_cleanup(app: &AppHandle, work_root: &std::path::Path) {
    plattenbau_core::archive::cleanup_parts(work_root);
    let live: Vec<u64> = queue()
        .lock()
        .map(|q| q.jobs.iter().map(|j| j.id).collect())
        .unwrap_or_default();
    // Staged discs of removed or crashed jobs would fill the drive for good.
    cleanup_work_root(work_root, &live);
    if let Ok(s) = app.state::<MetaState>().load_settings() {
        if !s.target_dir.is_empty() {
            let target = PathBuf::from(&s.target_dir);
            plattenbau_core::archive::cleanup_parts(&target);
            cleanup_work_root(&target.join(WORK_DIR_NAME), &live);
        }
        if !s.work_dir.is_empty() {
            cleanup_work_root(&PathBuf::from(&s.work_dir), &live);
        }
    }
}

fn tick(app: &AppHandle) {
    let meta = app.state::<MetaState>();
    let settings = match meta.load_settings() {
        Ok(s) => s,
        Err(_) => return,
    };
    let actions = {
        let Ok(mut q) = queue().lock() else { return };
        let actions = schedule(&q, settings.parallel_encodes.max(1) as usize);
        // Claim the jobs right away so the next tick does not start them twice.
        for a in &actions {
            let (id, ev) = match a {
                Action::StartRead(id) => (*id, Event::StartRead),
                Action::StartEncode(id) => (*id, Event::StartEncode),
            };
            if let Some(j) = q.job_mut(id)
                && let Ok(s) = transition(j.status, ev)
            {
                j.status = s;
            }
        }
        actions
    };
    for a in actions {
        spawn_action(app.clone(), a);
    }
}

fn spawn_action(app: AppHandle, action: Action) {
    std::thread::spawn(move || {
        let id = match action {
            Action::StartRead(id) | Action::StartEncode(id) => id,
        };
        let state = app.state::<QueueState>();
        let token = CancelToken::new();
        if let Ok(mut t) = state.tokens.lock() {
            t.insert(id, token.clone());
        }
        let Ok(paths) = crate::ffmpeg_paths() else {
            fail(id, "FFmpeg wurde nicht gefunden.");
            state.dirty.store(true, Ordering::SeqCst);
            return;
        };
        let job = queue()
            .lock()
            .ok()
            .and_then(|q| q.jobs.iter().find(|j| j.id == id).cloned());
        if let (Some(job), Action::StartEncode(_)) = (&job, action) {
            let needed: f64 = job.items[job.encode_next.min(job.items.len())..]
                .iter()
                .map(|i| encode::estimate_size_mb(&i.title, job.profile.as_ref()))
                .sum();
            let target = job
                .items
                .first()
                .map(|i| i.output.clone())
                .unwrap_or_default();
            if let Err(e) = plattenbau_core::archive::check_space(
                &plattenbau_core::archive::SystemDiskSpace,
                &target,
                needed,
            ) {
                fail(id, &e.to_string());
                state.dirty.store(true, Ordering::SeqCst);
                emit(&app);
                return;
            }
        }
        let profile = job.as_ref().and_then(|j| j.profile.clone());
        let encoder = match &profile {
            Some(p) => {
                let hw = crate::hw_encoders(&app.state::<crate::AppState>(), &paths.ffmpeg);
                encode::choose_encoder(p.encoder, p.codec, &hw)
            }
            None => String::new(),
        };
        let work_root = state
            .work_root
            .lock()
            .map(|w| w.clone())
            .unwrap_or_default();
        let settings_work = app
            .state::<MetaState>()
            .load_settings()
            .map(|s| s.work_dir)
            .unwrap_or_default();
        let exec = FfmpegExecutor {
            runner: Box::new(SystemRunner),
            ffmpeg: paths.ffmpeg,
            encoder,
            work_root: if settings_work.is_empty() {
                match &job {
                    Some(j) => {
                        choose_work_root(&work_root, j, &plattenbau_core::archive::SystemDiskSpace)
                    }
                    None => work_root,
                }
            } else {
                PathBuf::from(settings_work)
            },
            http: Some(app.state::<MetaState>().http()),
        };
        // `execute_action` performs the transition itself; undo our claim first.
        if let Ok(mut q) = queue().lock()
            && let Some(j) = q.job_mut(id)
        {
            j.status = match action {
                Action::StartRead(_) => JobStatus::Waiting,
                Action::StartEncode(_) if j.needs_staging() => JobStatus::Staged,
                Action::StartEncode(_) => JobStatus::Waiting,
            };
        }
        let app2 = app.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            app2.state::<QueueState>()
                .dirty
                .store(true, Ordering::SeqCst);
        });
        execute_action(queue(), action, &exec, &token, notify);
        after_action(&app, id, action);
        if let Ok(mut t) = state.tokens.lock() {
            t.remove(&id);
        }
        state.dirty.store(true, Ordering::SeqCst);
        emit(&app);
    });
}

fn fail(id: u64, msg: &str) {
    if let Ok(mut q) = queue().lock() {
        q.fail(id, msg);
    }
}

fn changed(state: &QueueState, app: &AppHandle) {
    state.dirty.store(true, Ordering::SeqCst);
    emit(app);
}

#[tauri::command]
pub fn queue_get() -> Queue {
    queue().lock().map(|q| q.ui_view()).unwrap_or_default()
}

/// Add a prepared job (built by `crate::build_queue_job`); the id is set here.
/// Nothing slow runs under the lock: the scheduler and the UI wait on it.
pub fn add_job(mut job: Job, state: &QueueState, app: &AppHandle) -> u64 {
    let id = {
        let Ok(mut q) = queue().lock() else { return 0 };
        let id = q.next_id();
        job.id = id;
        q.add(job);
        id
    };
    changed(state, app);
    id
}

#[tauri::command]
pub fn queue_pause(app: AppHandle, state: State<'_, QueueState>, paused: bool) {
    if let Ok(mut q) = queue().lock() {
        q.paused = paused;
    }
    changed(&state, &app);
}

#[tauri::command]
pub fn queue_cancel(app: AppHandle, state: State<'_, QueueState>, id: u64) {
    if let Ok(mut q) = queue().lock()
        && let Some(j) = q.job_mut(id)
        && let Ok(s) = transition(j.status, Event::Cancel)
    {
        j.status = s;
    }
    if let Ok(t) = state.tokens.lock()
        && let Some(tok) = t.get(&id)
    {
        tok.cancel();
    }
    changed(&state, &app);
}

#[tauri::command]
pub fn queue_remove(app: AppHandle, state: State<'_, QueueState>, id: u64) -> bool {
    let removed = queue().lock().ok().and_then(|mut q| {
        let job = q.jobs.iter().find(|j| j.id == id).cloned()?;
        q.remove(id).then_some(job)
    });
    let ok = removed.is_some();
    remove_work_in_background(removed.into_iter().collect());
    changed(&state, &app);
    ok
}

/// "Aufräumen": drop finished jobs (list entries and work
/// folders only, never archive files). Returns how many were removed.
#[tauri::command]
pub fn queue_remove_finished(app: AppHandle, state: State<'_, QueueState>) -> usize {
    let removed = queue()
        .lock()
        .map(|mut q| q.remove_finished())
        .unwrap_or_default();
    let count = removed.len();
    remove_work_in_background(removed);
    changed(&state, &app);
    count
}

/// Staged discs are several GB: delete them without holding up the window.
fn remove_work_in_background(jobs: Vec<Job>) {
    if jobs.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for job in &jobs {
            remove_job_work(job);
        }
    });
}

#[tauri::command]
pub fn queue_move(app: AppHandle, state: State<'_, QueueState>, id: u64, delta: i64) {
    if let Ok(mut q) = queue().lock() {
        q.move_job(id, delta);
    }
    changed(&state, &app);
}

/// Run a retry variant off the UI thread: "Erneut" may clean up an unfinished
/// backup folder (up to ~100 GB on a USB disk).
async fn retry_with(
    app: AppHandle,
    retry: impl FnOnce(&mut Queue) -> bool + Send + 'static,
) -> bool {
    let ok = tauri::async_runtime::spawn_blocking(move || {
        queue().lock().map(|mut q| retry(&mut q)).unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    changed(&app.state::<QueueState>(), &app);
    ok
}

#[tauri::command]
pub async fn queue_retry(app: AppHandle, id: u64) -> bool {
    retry_with(app, move |q| q.retry(id)).await
}

/// Retry a job in rescue mode: unreadable spots become gaps (Task_32/33).
#[tauri::command]
pub async fn queue_retry_rescue(app: AppHandle, id: u64) -> bool {
    retry_with(app, move |q| q.retry_rescue(id)).await
}

/// Retry a job with the sector-exact rescue: the title is copied sector by
/// sector into the work folder first (Task_34).
#[tauri::command]
pub async fn queue_retry_rescue_sectors(app: AppHandle, id: u64) -> bool {
    retry_with(app, move |q| q.retry_rescue_sectors(id)).await
}

/// Comfort features after a step: auto-eject after reading, notifications (Task_15).
fn after_action(app: &AppHandle, id: u64, action: Action) {
    let Ok(settings) = app.state::<MetaState>().load_settings() else {
        return;
    };
    let Some(job) = queue()
        .lock()
        .ok()
        .and_then(|q| q.jobs.iter().find(|j| j.id == id).cloned())
    else {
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
    maybe_shutdown(app, job.status);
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
    let idle = queue()
        .lock()
        .map(|q| {
            q.jobs.iter().all(|j| {
                !matches!(
                    j.status,
                    JobStatus::Waiting
                        | JobStatus::Reading
                        | JobStatus::Staged
                        | JobStatus::Encoding
                )
            })
        })
        .unwrap_or(false);
    if idle {
        let _ = app
            .notification()
            .builder()
            .title("Plattenbau")
            .body("Die Warteschlange ist abgearbeitet.")
            .show();
    }
}

/// State of "Nach Abschluss herunterfahren" for the queue page.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutdownState {
    pub armed: bool,
    /// Seconds Windows waits before shutting down; `None` = nothing scheduled.
    pub pending_secs: Option<u32>,
}

fn shutdown_state(state: &QueueState) -> ShutdownState {
    ShutdownState {
        armed: state.shutdown.is_armed(),
        pending_secs: state
            .shutdown_pending
            .load(Ordering::SeqCst)
            .then_some(SHUTDOWN_DELAY_SECS),
    }
}

fn emit_shutdown(app: &AppHandle) {
    let _ = app.emit(
        "shutdown-changed",
        shutdown_state(&app.state::<QueueState>()),
    );
}

/// The last job step left the queue idle: shut down if the user asked for it.
fn maybe_shutdown(app: &AppHandle, finished: JobStatus) {
    let state = app.state::<QueueState>();
    let fire = queue()
        .lock()
        .map(|q| state.shutdown.take(&q, finished))
        .unwrap_or(false);
    if !fire {
        return;
    }
    match schedule_shutdown(&SystemRunner, SHUTDOWN_DELAY_SECS) {
        Ok(()) => state.shutdown_pending.store(true, Ordering::SeqCst),
        Err(e) => {
            let _ = app
                .notification()
                .builder()
                .title("Plattenbau")
                .body(e)
                .show();
        }
    }
    emit_shutdown(app);
}

#[tauri::command]
pub fn shutdown_get(state: State<'_, QueueState>) -> ShutdownState {
    shutdown_state(&state)
}

#[tauri::command]
pub fn shutdown_set(app: AppHandle, state: State<'_, QueueState>, armed: bool) -> ShutdownState {
    state.shutdown.set(armed);
    emit_shutdown(&app);
    shutdown_state(&state)
}

/// Stop a scheduled shutdown (`shutdown /a`).
#[tauri::command]
pub fn shutdown_abort(app: AppHandle, state: State<'_, QueueState>) -> Result<(), String> {
    abort_shutdown(&SystemRunner)?;
    state.shutdown_pending.store(false, Ordering::SeqCst);
    emit_shutdown(&app);
    Ok(())
}

#[tauri::command]
pub fn queue_report() -> String {
    queue()
        .lock()
        .map(|q| plattenbau_core::report::report_text(&q.jobs))
        .unwrap_or_default()
}

/// Save the report as a text file in the archive folder; returns its path.
#[tauri::command]
pub fn save_report(target_dir: String) -> Result<String, String> {
    let text = queue_report();
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = PathBuf::from(target_dir).join(format!("Plattenbau-Bericht-{secs}.txt"));
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Save the disc structure as an anonymised replay fixture (Task_41); returns its path.
/// For a DVD folder the cell sectors of all titles (also unreadable ones) are added.
#[tauri::command]
pub fn export_disc_fixture(
    analysis: plattenbau_core::source::SourceAnalysis,
    episodes: Vec<plattenbau_core::metadata::Episode>,
    plan: Option<plattenbau_core::matching::MatchPlan>,
    disc: u32,
    path: String,
) -> Result<String, String> {
    let structure = if analysis.kind == "dvd" {
        let numbers: Vec<u32> = analysis
            .titles
            .iter()
            .map(|t| t.number)
            .chain(analysis.unreadable.iter().map(|u| u.number))
            .collect();
        plattenbau_core::dvd::ifo::disc_structure(&analysis.path, &numbers)
    } else {
        plattenbau_core::source::Structure::new()
    };
    let value = plattenbau_core::report::disc_fixture(
        &analysis,
        &structure,
        &episodes,
        plan.as_ref(),
        disc,
    );
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}
