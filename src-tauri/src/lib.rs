//! Thin Tauri layer: commands delegate to `plattenbau_core`, no domain logic here.

mod meta;
mod queue_cmds;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use plattenbau_core::applog::{EventLog, FileLog, LoggingRunner};
use plattenbau_core::archive::{self, VerifyIssue};
use plattenbau_core::drives::{DriveInfo, DriveProvider, SystemDrives, diff_drives};
use plattenbau_core::encode::{self, HwEncoder, OutputProfile};
use plattenbau_core::export::{self, ExportJob};
use plattenbau_core::ffmpeg::{self, FfmpegPaths, FfmpegStatus, LocateConfig};
use plattenbau_core::matching::{self, Assignment, MatchPlan};
use plattenbau_core::metadata::{Episode, Movie, Season, Series};
use plattenbau_core::naming::{self, Collision, MediaRef, NamingConfig};
use plattenbau_core::nfo::{self, ArchiveItem, MetadataInput};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::queue::{ItemEpisode, Job, JobItem, JobMetadata};
use plattenbau_core::source::{self, SourceAnalysis, Title, TitleInput, UnreadableTitle};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

/// Development fallback: the sidecar folder in the source tree.
fn dev_binaries_dir() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"))
}

/// FFmpeg folder from the settings (empty = automatic), updated on load/save.
pub(crate) static FFMPEG_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

fn locate_config() -> LocateConfig {
    let configured = FFMPEG_DIR.lock().ok().and_then(|d| d.clone());
    LocateConfig::from_environment(configured.or_else(dev_binaries_dir))
}

#[derive(Default)]
pub(crate) struct AppState {
    analyze_cancel: Mutex<Option<CancelToken>>,
    export_cancel: Mutex<Option<CancelToken>>,
    /// Working hardware encoders, probed once per session.
    hw_encoders: Mutex<Option<Vec<HwEncoder>>>,
    /// Sources the analysis or a quick export is reading right now (outside the queue).
    direct_sources: Mutex<Vec<PathBuf>>,
}

/// The persistent log file (`<AppLog>/plattenbau.log`).
pub(crate) struct LogState(pub Arc<FileLog>);

pub(crate) fn event_log(app: &AppHandle) -> Arc<dyn EventLog> {
    app.state::<LogState>().0.clone()
}

pub(crate) fn log(app: &AppHandle, message: &str) {
    app.state::<LogState>().0.log(message);
}

/// Runner for FFmpeg/ffprobe that records every call in the log file.
pub(crate) fn runner(app: &AppHandle) -> LoggingRunner<SystemRunner> {
    LoggingRunner::new(SystemRunner, event_log(app))
}

const DRIVE_BUSY: &str = "Diese Disc wird gerade von der Warteschlange gelesen. Zwei Lesevorgänge gleichzeitig bremsen das Laufwerk fast bis zum Stillstand – bitte warten, bis das Einlesen fertig ist.";

/// Sources that are being read outside the queue (see [`DirectUse`]).
pub(crate) fn direct_sources(app: &AppHandle) -> Vec<PathBuf> {
    app.state::<AppState>()
        .direct_sources
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

/// Marks sources as "being read" for as long as it lives, so the queue does not start
/// a second reader on the same disc.
struct DirectUse {
    app: AppHandle,
    sources: Vec<PathBuf>,
}

impl DirectUse {
    fn new(app: &AppHandle, sources: Vec<PathBuf>) -> Self {
        if let Ok(mut s) = app.state::<AppState>().direct_sources.lock() {
            s.extend(sources.iter().cloned());
        }
        Self {
            app: app.clone(),
            sources,
        }
    }
}

impl Drop for DirectUse {
    fn drop(&mut self) {
        if let Ok(mut s) = self.app.state::<AppState>().direct_sources.lock() {
            for source in &self.sources {
                if let Some(i) = s.iter().position(|p| p == source) {
                    s.remove(i);
                }
            }
        }
    }
}

pub(crate) fn hw_encoders(app: &AppHandle, ffmpeg: &Path) -> Vec<HwEncoder> {
    let state = app.state::<AppState>();
    if let Ok(mut slot) = state.hw_encoders.lock() {
        if let Some(v) = slot.as_ref() {
            return v.clone();
        }
        let v = encode::detect_hw_encoders(&runner(app), ffmpeg);
        log(app, &format!("working hardware encoders: {v:?}"));
        *slot = Some(v.clone());
        return v;
    }
    Vec::new()
}

fn new_token(slot: &Mutex<Option<CancelToken>>) -> Result<CancelToken, String> {
    let token = CancelToken::new();
    *slot.lock().map_err(|e| e.to_string())? = Some(token.clone());
    Ok(token)
}

fn cancel_slot(slot: &Mutex<Option<CancelToken>>) {
    if let Ok(guard) = slot.lock()
        && let Some(t) = guard.as_ref()
    {
        t.cancel();
    }
}

pub(crate) fn ffmpeg_paths() -> Result<FfmpegPaths, String> {
    ffmpeg::locate(&locate_config()).map_err(|e| e.to_string())
}

#[tauri::command]
fn ffmpeg_status() -> FfmpegStatus {
    ffmpeg::status(&SystemRunner, &locate_config())
}

/// Path of the log file, shown in the queue so it can be found after a failure.
#[tauri::command]
fn log_file_path(log: State<'_, LogState>) -> String {
    log.0.path().display().to_string()
}

/// Open the folder of the log file in the file manager.
#[tauri::command]
fn open_log_folder(log: State<'_, LogState>) -> Result<(), String> {
    let dir = log
        .0
        .path()
        .parent()
        .map(Path::to_path_buf)
        .ok_or("Der Protokollordner ist unbekannt.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    // Not through the process runner: the file manager is not waited for and must
    // outlive the app (the runner ties children to the app's lifetime).
    std::process::Command::new(opener)
        .arg(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            format!(
                "Der Ordner {} konnte nicht geöffnet werden: {e}",
                dir.display()
            )
        })
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AnalyzeProgress {
    done: u32,
    total: u32,
}

#[tauri::command]
async fn analyze_source(
    app: AppHandle,
    state: State<'_, AppState>,
    meta: State<'_, meta::MetaState>,
    path: String,
    name: Option<String>,
) -> Result<SourceAnalysis, String> {
    let paths = ffmpeg_paths()?;
    let rules = meta.load_settings()?.flag_rules;
    if queue_cmds::reads_from(Path::new(&path)) {
        return Err(DRIVE_BUSY.into());
    }
    let token = new_token(&state.analyze_cancel)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _in_use = DirectUse::new(&app, vec![PathBuf::from(&path)]);
        log(&app, &format!("analyze: {path}"));
        let result = source::analyze_source_with_rules(
            &runner(&app),
            &paths.ffprobe,
            Path::new(&path),
            &mut |done, total| {
                let _ = app.emit("analyze-progress", AnalyzeProgress { done, total });
            },
            &token,
            &rules,
        );
        match &result {
            Ok(a) => {
                log(
                    &app,
                    &format!(
                        "analyze ok: {} ({}), {} title(s), {} unreadable",
                        a.name,
                        a.kind,
                        a.titles.len(),
                        a.unreadable.len()
                    ),
                );
                for u in &a.unreadable {
                    log(&app, &format!("  unreadable {}: {}", u.name, u.reason));
                }
            }
            Err(e) => log(&app, &format!("analyze failed: {e}")),
        }
        result
            .map(|mut a| {
                if let Some(n) = name.filter(|n| !n.is_empty()) {
                    a.name = n;
                }
                a
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel_analyze(state: State<'_, AppState>) {
    cancel_slot(&state.analyze_cancel);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportRequest {
    titles: Vec<Title>,
    target_dir: String,
    source_name: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportProgressEvent {
    index: usize,
    count: usize,
    title_number: u32,
    percent: f64,
    eta_secs: Option<f64>,
    speed: Option<f64>,
    done: bool,
}

#[derive(Serialize, Default)]
struct ExportResult {
    files: Vec<String>,
    warnings: Vec<String>,
}

/// Runs export jobs one after another, emitting `export-progress`.
fn run_jobs(
    app: &AppHandle,
    ffmpeg: &Path,
    jobs: Vec<ExportJob>,
    token: &CancelToken,
    encode: Option<(&OutputProfile, &str)>,
) -> Result<ExportResult, String> {
    let count = jobs.len();
    let mut files = Vec::new();
    for (index, job) in jobs.into_iter().enumerate() {
        if let Some(dir) = job.output.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("Ordner {} kann nicht angelegt werden: {e}", dir.display()))?;
        }
        let title_number = job.title.number;
        let app2 = app.clone();
        let sink: export::ProgressSink = Box::new(move |u| {
            let _ = app2.emit(
                "export-progress",
                ExportProgressEvent {
                    index,
                    count,
                    title_number,
                    percent: u.percent,
                    eta_secs: u.eta_secs,
                    speed: u.speed,
                    done: u.done,
                },
            );
        });
        let logged = runner(app);
        match encode {
            Some((profile, encoder)) => {
                encode::run_encode(&logged, ffmpeg, &job, profile, encoder, sink, token.clone())
            }
            None => export::run_export(&logged, ffmpeg, &job, sink, token.clone()),
        }
        .map_err(|e| {
            log(app, &format!("export of title {title_number} failed: {e}"));
            e.to_string()
        })?;
        files.push(job.output.display().to_string());
    }
    Ok(ExportResult {
        files,
        warnings: Vec::new(),
    })
}

/// Losslessly exports the given titles one after another (Task_03 walking skeleton).
#[tauri::command]
async fn export_titles(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ExportRequest,
) -> Result<ExportResult, String> {
    let paths = ffmpeg_paths()?;
    let sources: Vec<PathBuf> = request
        .titles
        .iter()
        .map(|t| {
            let (TitleInput::DvdTitle { path, .. } | TitleInput::File { path }) = &t.input;
            path.clone()
        })
        .collect();
    if sources.iter().any(|p| queue_cmds::reads_from(p)) {
        return Err(DRIVE_BUSY.into());
    }
    let token = new_token(&state.export_cancel)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _in_use = DirectUse::new(&app, sources);
        log(
            &app,
            &format!(
                "quick export: {} title(s) -> {}",
                request.titles.len(),
                request.target_dir
            ),
        );
        let jobs = request
            .titles
            .into_iter()
            .map(|title| {
                let name = export::default_file_name(&request.source_name, title.number);
                ExportJob {
                    output: PathBuf::from(&request.target_dir).join(name),
                    title,
                    range: None,
                }
            })
            .collect();
        run_jobs(&app, &paths.ffmpeg, jobs, &token, None)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanExportRequest {
    plan: MatchPlan,
    titles: Vec<Title>,
    target_dir: String,
    media: MediaRef,
    episodes: Vec<Episode>,
    collision: Collision,
    /// Metadata for NFO files and artwork (Task_10).
    series: Option<Series>,
    season: Option<Season>,
    movie: Option<Movie>,
    /// `None` = lossless remux (Task_12).
    profile: Option<OutputProfile>,
}

fn ext_for(profile: &Option<OutputProfile>) -> &'static str {
    profile
        .as_ref()
        .map(|p| p.container.extension())
        .unwrap_or("mkv")
}

/// Target path per plan item (`None` = ignored or skipped because it exists).
fn plan_targets(
    plan: &MatchPlan,
    target_dir: &str,
    media: &MediaRef,
    episodes: &[Episode],
    naming: &NamingConfig,
    ext: &str,
) -> Vec<Option<PathBuf>> {
    let root = PathBuf::from(target_dir);
    plan.items
        .iter()
        .map(|item| naming::item_path(&root, naming, media, item, episodes, ext))
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetsRequest {
    plan: MatchPlan,
    target_dir: String,
    media: MediaRef,
    episodes: Vec<Episode>,
    profile: Option<OutputProfile>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TargetInfo {
    path: Option<String>,
    exists: bool,
}

/// Preview of the archive paths for the match table.
#[tauri::command]
fn preview_targets(
    meta: State<'_, meta::MetaState>,
    request: TargetsRequest,
) -> Result<Vec<TargetInfo>, String> {
    let naming = meta.load_settings()?.naming;
    Ok(plan_targets(
        &request.plan,
        &request.target_dir,
        &request.media,
        &request.episodes,
        &naming,
        ext_for(&request.profile),
    )
    .into_iter()
    .map(|p| TargetInfo {
        exists: p.as_ref().is_some_and(|p| p.exists()),
        path: p.map(|p| p.display().to_string()),
    })
    .collect())
}

/// Exports according to the confirmed match plan (split parts included).
#[tauri::command]
async fn export_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    meta: State<'_, meta::MetaState>,
    request: PlanExportRequest,
) -> Result<ExportResult, String> {
    let paths = ffmpeg_paths()?;
    let naming = meta.load_settings()?.naming;
    let http = meta.http();
    let hw = if request.profile.is_some() {
        hw_encoders(&app, &paths.ffmpeg)
    } else {
        Vec::new()
    };
    let token = new_token(&state.export_cancel)?;
    tauri::async_runtime::spawn_blocking(move || {
        let targets = plan_targets(
            &request.plan,
            &request.target_dir,
            &request.media,
            &request.episodes,
            &naming,
            ext_for(&request.profile),
        );
        let mut archive_items = Vec::new();
        let jobs: Vec<ExportJob> = request
            .plan
            .items
            .iter()
            .zip(targets)
            .filter_map(|(item, target)| {
                let target = naming::resolve_collision(&target?, request.collision)?;
                let title = request
                    .titles
                    .iter()
                    .find(|t| t.number == item.title_number)?;
                if let Some((season, numbers, _)) = item.assignment.episodes() {
                    archive_items.push(ArchiveItem {
                        video: target.clone(),
                        season,
                        episodes: numbers.to_vec(),
                    });
                } else if item.assignment == Assignment::Movie {
                    archive_items.push(ArchiveItem {
                        video: target.clone(),
                        season: 0,
                        episodes: Vec::new(),
                    });
                }
                Some(ExportJob {
                    title: title.clone(),
                    output: target,
                    range: item.range,
                })
            })
            .collect();
        let encoder = request
            .profile
            .as_ref()
            .map(|p| encode::choose_encoder(p.encoder, p.codec, &hw));
        let enc = request.profile.as_ref().zip(encoder.as_deref());
        let mut result = run_jobs(&app, &paths.ffmpeg, jobs, &token, enc)?;
        let input = match (request.series, request.movie) {
            (Some(series), _) => Some(MetadataInput::Series {
                series,
                season: request
                    .season
                    .map(|s| matching::season_with_custom_titles(&request.plan, &s)),
            }),
            (None, Some(movie)) => Some(MetadataInput::Movie { movie }),
            _ => None,
        };
        if let Some(input) = input {
            let done: Vec<ArchiveItem> = archive_items
                .into_iter()
                .filter(|i| i.video.is_file())
                .collect();
            result.warnings =
                nfo::write_archive_metadata(&http, &runner(&app), &paths.ffmpeg, &input, &done);
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueAddRequest {
    label: String,
    from_drive: bool,
    #[serde(flatten)]
    export: PlanExportRequest,
}

/// Put the confirmed plan into the queue (Task_13); targets/collisions are resolved now.
#[tauri::command]
fn queue_add(
    app: AppHandle,
    meta: State<'_, meta::MetaState>,
    queue_state: State<'_, queue_cmds::QueueState>,
    request: QueueAddRequest,
) -> Result<u64, String> {
    let naming = meta.load_settings()?.naming;
    let r = request.export;
    let targets = plan_targets(
        &r.plan,
        &r.target_dir,
        &r.media,
        &r.episodes,
        &naming,
        ext_for(&r.profile),
    );
    let items: Vec<JobItem> = r
        .plan
        .items
        .iter()
        .zip(targets)
        .filter_map(|(item, target)| {
            let output = naming::resolve_collision(&target?, r.collision)?;
            let title = r
                .titles
                .iter()
                .find(|t| t.number == item.title_number)?
                .clone();
            let episode = match (&item.assignment, item.assignment.episodes()) {
                (_, Some((season, numbers, _))) => Some(ItemEpisode {
                    season,
                    episodes: numbers.to_vec(),
                }),
                (Assignment::Movie, _) => Some(ItemEpisode {
                    season: 0,
                    episodes: Vec::new(),
                }),
                _ => None,
            };
            Some(JobItem {
                title,
                range: item.range,
                output,
                episode,
            })
        })
        .collect();
    if items.is_empty() {
        return Err("Keine Dateien zu exportieren (alle ignoriert oder bereits vorhanden).".into());
    }
    let needed: f64 = items
        .iter()
        .map(|i| {
            let full = encode::estimate_size_mb(&i.title, r.profile.as_ref());
            match i.range {
                Some((s, e)) => full * (e - s) / i.title.duration_secs.max(1.0),
                None => full,
            }
        })
        .sum();
    archive::check_space(
        &archive::SystemDiskSpace,
        &PathBuf::from(&r.target_dir),
        needed,
    )
    .map_err(|e| e.to_string())?;
    archive::cleanup_parts(&PathBuf::from(&r.target_dir));
    log(
        &app,
        &format!(
            "queue add: \"{}\" from_drive={} profile={:?} collision={:?}, {} item(s)",
            request.label,
            request.from_drive,
            r.profile,
            r.collision,
            items.len()
        ),
    );
    for i in &items {
        log(
            &app,
            &format!(
                "  title {} range {:?} -> {}",
                i.title.number,
                i.range,
                i.output.display()
            ),
        );
    }
    let metadata = JobMetadata {
        series: r.series,
        season: r
            .season
            .map(|s| matching::season_with_custom_titles(&r.plan, &s)),
        movie: r.movie,
    };
    let id = queue_cmds::add_job(
        |id| {
            Job::new(
                id,
                request.label,
                request.from_drive,
                items,
                r.profile,
                Some(metadata),
            )
        },
        &queue_state,
        &app,
    );
    Ok(id)
}

/// "Archiv prüfen": recompute checksums below the archive root.
#[tauri::command]
async fn verify_archive(root: String) -> Result<Vec<VerifyIssue>, String> {
    tauri::async_runtime::spawn_blocking(move || archive::verify_archive(&PathBuf::from(root)))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EncoderInfo {
    hardware: Vec<HwEncoder>,
}

/// Which hardware encoders work on this machine (probe encode, cached).
#[tauri::command]
async fn encoder_info(app: AppHandle) -> Result<EncoderInfo, String> {
    let paths = ffmpeg_paths()?;
    tauri::async_runtime::spawn_blocking(move || EncoderInfo {
        hardware: hw_encoders(&app, &paths.ffmpeg),
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EstimateRequest {
    titles: Vec<Title>,
    plan: MatchPlan,
    profile: Option<OutputProfile>,
}

/// Estimated total output size in MB for the plan.
#[tauri::command]
fn estimate_size(request: EstimateRequest) -> f64 {
    request
        .plan
        .items
        .iter()
        .filter(|i| i.assignment.is_exported())
        .filter_map(|i| {
            let t = request.titles.iter().find(|t| t.number == i.title_number)?;
            let full = encode::estimate_size_mb(t, request.profile.as_ref());
            Some(full * (i.duration_secs / t.duration_secs.max(1.0)))
        })
        .sum()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProposeRequest {
    titles: Vec<Title>,
    episodes: Vec<Episode>,
    season: u32,
    disc: u32,
    /// `None` = estimate from the disc number / archive.
    start_episode: Option<u32>,
    movie: bool,
    /// For the archive index (already archived episodes → next start episode).
    target_dir: Option<String>,
    media: Option<MediaRef>,
    /// Titles that could not be read: shown in the plan, keep their episode slot.
    #[serde(default)]
    unreadable: Vec<UnreadableTitle>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProposeResult {
    plan: MatchPlan,
    start_episode: u32,
}

#[tauri::command]
fn propose_plan(meta: State<'_, meta::MetaState>, request: ProposeRequest) -> ProposeResult {
    if request.movie {
        return ProposeResult {
            plan: matching::propose_movie_with_unreadable(&request.titles, &request.unreadable),
            start_episode: 0,
        };
    }
    let season_len = request
        .episodes
        .iter()
        .filter(|e| e.season == request.season)
        .count() as u32;
    let archived = match (&request.target_dir, &request.media, meta.load_settings()) {
        (Some(dir), Some(media), Ok(s)) if !dir.is_empty() => {
            let folder = naming::media_folder(&PathBuf::from(dir), &s.naming, media);
            archive::archived_episodes(&folder)
        }
        _ => Default::default(),
    };
    let start = request.start_episode.unwrap_or_else(|| {
        if archived.iter().any(|(s, _)| *s == request.season) {
            archive::next_unarchived_episode(&archived, request.season)
        } else {
            matching::estimate_start_episode(&request.titles, request.disc, season_len)
        }
    });
    ProposeResult {
        plan: matching::propose_series_with_unreadable(
            &request.titles,
            &request.unreadable,
            &request.episodes,
            request.season,
            start,
            &matching::MatchRules::default(),
        ),
        start_episode: start,
    }
}

#[tauri::command]
fn cancel_export(state: State<'_, AppState>) {
    cancel_slot(&state.export_cancel);
}

#[tauri::command]
fn list_drives() -> Vec<DriveInfo> {
    SystemDrives.list()
}

#[tauri::command]
fn eject_drive(letter: String) -> Result<(), String> {
    SystemDrives.eject(&letter).map_err(|e| e.to_string())
}

/// Polls the optical drives and emits `drives-changed` (full list) and `drive-event`.
fn watch_drives(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = SystemDrives.list();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = SystemDrives.list();
            let events = diff_drives(&last, &now);
            if now != last {
                let _ = app.emit("drives-changed", &now);
            }
            for e in events {
                let _ = app.emit("drive-event", e);
            }
            last = now;
        }
    });
}

/// A panic in a background thread would otherwise vanish without a trace.
fn log_panics(log: Arc<FileLog>) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log.log(&format!("PANIC: {info}"));
        default(info);
    }));
}

/// Record once per start which FFmpeg is used and what it can do (DVD, CSS).
fn log_ffmpeg_status(app: AppHandle) {
    std::thread::spawn(move || {
        // Settings first: they may point to another FFmpeg folder.
        let _ = app.state::<meta::MetaState>().load_settings();
        let status = ffmpeg::status(&SystemRunner, &locate_config());
        let path = ffmpeg_paths().map(|p| p.ffmpeg.display().to_string());
        log(&app, &format!("ffmpeg: {path:?} {status:?}"));
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin: a second start only brings the running window to the
        // front. Two apps would work off the same stored queue at the same time.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(AppState::default())
        .manage(meta::MetaState::default())
        .manage(queue_cmds::QueueState::default())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let cache = app.path().app_cache_dir()?.join("metadata");
            let log_dir = app
                .path()
                .app_log_dir()
                .unwrap_or_else(|_| data.join("logs"));
            let file_log = Arc::new(FileLog::new(log_dir.join("plattenbau.log")));
            file_log.log(&format!(
                "=== Plattenbau {} started ===",
                env!("CARGO_PKG_VERSION")
            ));
            log_panics(file_log.clone());
            app.manage(LogState(file_log));
            app.state::<meta::MetaState>()
                .init(data.join("settings.json"), cache.clone());
            queue_cmds::init(
                app.handle(),
                data.join("queue.json"),
                cache
                    .parent()
                    .map(|c| c.join("work"))
                    .unwrap_or_else(|| cache.join("work")),
            );
            watch_drives(app.handle().clone());
            log_ffmpeg_status(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ffmpeg_status,
            log_file_path,
            open_log_folder,
            analyze_source,
            cancel_analyze,
            export_titles,
            export_plan,
            preview_targets,
            queue_add,
            verify_archive,
            queue_cmds::queue_get,
            queue_cmds::queue_pause,
            queue_cmds::queue_cancel,
            queue_cmds::queue_remove,
            queue_cmds::queue_move,
            queue_cmds::queue_retry,
            encoder_info,
            estimate_size,
            propose_plan,
            cancel_export,
            list_drives,
            eject_drive,
            meta::get_settings,
            meta::save_settings,
            meta::guess_disc,
            meta::test_api_keys,
            queue_cmds::queue_report,
            queue_cmds::save_report,
            meta::apply_track_rules,
            meta::search_media,
            meta::series_details,
            meta::season_details,
            meta::movie_details
        ])
        .run(tauri::generate_context!())
        .expect("error while running Plattenbau");
}
