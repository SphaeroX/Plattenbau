//! Thin Tauri layer: commands delegate to `plattenbau_core`, no domain logic here.

mod meta;
mod queue_cmds;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::archive::{self, VerifyIssue};
use plattenbau_core::bluray::{self, BlurayStatus};
use plattenbau_core::drives::{
    DriveInfo, DriveProvider, SystemDrives, diff_drives, running_decrypters,
};
use plattenbau_core::encode::{self, HwEncoder, OutputProfile};
use plattenbau_core::export::{self, ExportJob};
use plattenbau_core::ffmpeg::{self, FfmpegPaths, FfmpegStatus, LocateConfig};
use plattenbau_core::matching::{self, Assignment, MatchPlan};
use plattenbau_core::metadata::{Episode, Movie, Season, Series};
use plattenbau_core::naming::{self, Collision, MediaRef, NamingConfig};
use plattenbau_core::nfo::{self, ArchiveItem, MetadataInput};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::queue::{ItemEpisode, Job, JobItem, JobMetadata};
use plattenbau_core::source::{self, SourceAnalysis, Title, UnreadableTitle};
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
    /// The ISO export runs at most once at a time.
    iso_job: plattenbau_core::process::JobSlot,
    /// Working hardware encoders, probed once per session.
    hw_encoders: Mutex<Option<Vec<HwEncoder>>>,
    /// Last Blu-ray disc state, for the settings/status card.
    last_disc: Mutex<Option<bluray::aacs::DiscStatus>>,
    /// Last analysed source path, for the diagnostics report.
    last_source: Mutex<Option<PathBuf>>,
    /// Structural protection seen in the last analysis.
    last_structural: Mutex<bool>,
}

pub(crate) fn hw_encoders(state: &AppState, ffmpeg: &Path) -> Vec<HwEncoder> {
    if let Some(v) = state.hw_encoders.lock().ok().and_then(|s| s.clone()) {
        return v;
    }
    // Probe without holding the lock: three FFmpeg runs would hold up every
    // other caller (the first queue job waits for the encoder list).
    let v = encode::detect_hw_encoders(&SystemRunner, ffmpeg);
    if let Ok(mut slot) = state.hw_encoders.lock() {
        *slot = Some(v.clone());
    }
    v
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

/// Run work that starts processes, scans files or uses the network away from
/// the main thread. Tauri runs commands without `async` on the main thread, so
/// the window would freeze for as long as they take.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ffmpeg_status() -> Result<FfmpegStatus, String> {
    blocking(|| ffmpeg::status(&SystemRunner, &locate_config())).await
}

/// Blu-ray capability + KEYDB summary for the settings page.
#[tauri::command]
async fn bluray_status(
    meta: State<'_, meta::MetaState>,
    state: State<'_, AppState>,
) -> Result<BlurayStatus, String> {
    let paths = ffmpeg_paths()?;
    let settings = meta.load_settings()?;
    let last = state.last_disc.lock().ok().and_then(|slot| slot.clone());
    blocking(move || {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let override_path =
            Some(PathBuf::from(&settings.bluray_keydb_path)).filter(|p| !p.as_os_str().is_empty());
        let cap = bluray::capability(&paths.ffmpeg, exe_dir.as_deref(), override_path.as_deref());
        let status = BlurayStatus::from_capability_with(cap, last);
        let mk = bluray::makemkv::find_from_env();
        let (path, version, license) = match &mk {
            Some(m) => (
                Some(m.exe.display().to_string()),
                bluray::makemkv::version(&SystemRunner, m),
                bluray::makemkv::license_state(&SystemRunner, m),
            ),
            None => (None, None, bluray::makemkv::LicenseState::Unknown),
        };
        status
            .with_makemkv(path, version, license)
            .with_decrypters(running_decrypters(&SystemRunner))
    })
    .await
}

/// BD+ material state for the settings card.
#[tauri::command]
fn bluray_bdplus_state() -> Result<bluray::bdplus::BdPlusMaterial, String> {
    let dir = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|a| a.join("bdplus"))
        .ok_or("Ohne APPDATA ist der BD+-Ordner nicht bestimmbar.")?;
    Ok(bluray::bdplus::BdPlusMaterial::read(&dir))
}

/// Plain-text support report. The same text is written to `<AppData>\diagnostics.txt`.
#[tauri::command]
async fn bluray_diagnostics(
    state: State<'_, AppState>,
    meta: State<'_, meta::MetaState>,
    anonymize: bool,
) -> Result<String, String> {
    let paths = ffmpeg_paths()?;
    let settings = meta.load_settings()?;
    let disc_root = state.last_source.lock().ok().and_then(|s| s.clone());
    let structural = state.last_structural.lock().is_ok_and(|s| *s);
    blocking(move || {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let override_path =
            Some(PathBuf::from(&settings.bluray_keydb_path)).filter(|p| !p.as_os_str().is_empty());
        let cap = bluray::capability(&paths.ffmpeg, exe_dir.as_deref(), override_path.as_deref());
        let status = ffmpeg::status(&SystemRunner, &locate_config());
        let drives = SystemDrives.list();
        let selected_drive = drives
            .iter()
            .find(|d| d.has_media)
            .or_else(|| drives.first());
        let drive_letter = selected_drive.map(|d| d.letter.clone());
        let drive =
            selected_drive.map(|d| format!("{} {}", d.letter, d.label.clone().unwrap_or_default()));
        let dlls: Vec<PathBuf> = [cap.aacs_dll.clone(), cap.bdplus_dll.clone()]
            .into_iter()
            .flatten()
            .collect();
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let keydb = cap.keydb.path.clone();
        let bdplus_dir = appdata.as_ref().map(|a| a.join("bdplus"));
        let mut makemkv_exe = None;
        let mut makemkv_version = None;
        let mut makemkv_license = None;
        let notes = {
            let mut n = vec![format!(
                "libbluray: {}, libaacs: {}, libbdplus: {}",
                cap.libbluray,
                cap.aacs_dll.is_some(),
                cap.bdplus_dll.is_some()
            )];
            match bluray::makemkv::find_from_env() {
                Some(m) => {
                    let v = bluray::makemkv::version(&SystemRunner, &m);
                    let l = bluray::makemkv::license_state(&SystemRunner, &m);
                    n.push(format!(
                        "MakeMKV: {} ({}), Lizenz {l:?}",
                        m.exe.display(),
                        v.as_deref().unwrap_or("Version unbekannt")
                    ));
                    makemkv_exe = Some(m.exe.clone());
                    makemkv_version = v;
                    makemkv_license = Some(l);
                }
                None => n.push("MakeMKV: nicht gefunden".into()),
            }
            n
        };
        let input = bluray::diagnostics::DiagnosticInput {
            app_version: env!("CARGO_PKG_VERSION").into(),
            os: format!(
                "{} {} ({})",
                std::env::var("OS").unwrap_or_else(|_| std::env::consts::OS.into()),
                std::env::consts::ARCH,
                std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default()
            ),
            ffmpeg: paths.ffmpeg.clone(),
            ffmpeg_version: status.version.clone(),
            dlls,
            keydb,
            bdplus_dir,
            bdplus_dll: cap.bdplus_dll.clone(),
            drive,
            disc_root,
            structural,
            makemkv: makemkv_exe,
            makemkv_version,
            makemkv_license,
            appdata: appdata.clone(),
            user_profile: profile,
            notes,
        };
        let mut diagnostics = bluray::diagnostics::collect(&input);
        if let (Some(exe), Some(letter)) = (input.makemkv.as_deref(), drive_letter.as_deref()) {
            use bluray::makemkv::{self, RobotEvent};
            use plattenbau_core::process::ProcessRunner;
            let mut events: Vec<RobotEvent> = Vec::new();
            if let Ok(out) = SystemRunner.run(&makemkv::drive_info_command(exe, letter))
                && out.success()
            {
                events.extend(makemkv::plain_events(&out.stdout));
            }
            if let Ok(out) = SystemRunner.run(&makemkv::info_command(exe, 9999)) {
                events.extend(makemkv::parse_robot(&out.stdout));
            }
            let state = bluray::uhd::libredrive_state(&events);
            if state != bluray::uhd::LibreDriveState::Unknown {
                diagnostics.libredrive = Some(state);
            }
        }
        let text = diagnostics.to_text(anonymize);
        if let Some(dir) = &appdata {
            let _ = std::fs::write(dir.join("diagnostics.txt"), &text);
        }
        text
    })
    .await
}

/// Remember the correct playlist for a disc (Screen-Pass override).
#[tauri::command]
fn bluray_set_playlist(disc_id: String, playlist: u32) -> Result<(), String> {
    let path = bluray::obfuscation::default_overrides_path()
        .ok_or("Ohne APPDATA können Playlist-Wahlen nicht gespeichert werden.")?;
    bluray::obfuscation::set_override(&disc_id, playlist, &path).map_err(|e| e.to_string())
}

/// Fetch the BD+ conversion table for one disc from the community database.
#[tauri::command]
async fn bluray_bdplus_fetch(disc_id: String) -> Result<String, String> {
    blocking(move || {
        let paths = bluray::setup::SetupPaths::from_env(None)
            .ok_or("Ohne APPDATA kann das BD+-Material nicht abgelegt werden.")?;
        paths.ensure_dirs().map_err(|e| e.to_string())?;
        let fv = bluray::fvonline::FvOnline::new(bluray::fvonline::DEFAULT_BASE);
        let table = fv.fetch_bdplus_table(&disc_id).map_err(|e| e.to_string())?;
        let target =
            bluray::bdplus::install_table(&paths.convtab_dir(), &table.file_name, &table.bytes)
                .map_err(|e| e.to_string())?;
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Tabelle");
        Ok(format!("BD+-Tabelle gespeichert: {name}."))
    })
    .await?
}

/// Fetch/refresh the community KEYDB on request. Never removes a working file.
#[tauri::command]
async fn bluray_keydb_update(meta: State<'_, meta::MetaState>) -> Result<String, String> {
    let settings = meta.load_settings()?;
    let http = meta.http();
    let data_dir = meta.data_dir()?;
    blocking(move || {
        let override_path =
            Some(PathBuf::from(&settings.bluray_keydb_path)).filter(|p| !p.as_os_str().is_empty());
        let paths = bluray::setup::SetupPaths::from_env(override_path.as_deref())
            .ok_or("Ohne APPDATA kann die Schlüsseldatenbank nicht abgelegt werden.")?;
        paths.ensure_dirs().map_err(|e| e.to_string())?;
        let target = paths.target_keydb_path();
        if settings
            .bluray_keydb_url
            .contains("fvonline-db.bplaced.net")
        {
            let dir = data_dir;
            let state_path = dir.join("fvonline.json");
            let cache_path = dir.join("fvonline_reduced.cfg");
            let mut state = bluray::fvonline::FvState::load(&state_path);
            let fv = bluray::fvonline::FvOnline::new(bluray::fvonline::DEFAULT_BASE);
            return match bluray::setup::sync_keydb_reduced(
                &fv,
                &mut state,
                &state_path,
                &cache_path,
                &target,
            ) {
                bluray::setup::FvSync::Updated { entries, delta } => Ok(format!(
                    "Schlüsseldatenbank aktualisiert: {entries} Einträge{}.",
                    if delta { " (Delta)" } else { "" }
                )),
                bluray::setup::FvSync::UpToDate => {
                    Ok("Schlüsseldatenbank ist aktuell.".to_string())
                }
                bluray::setup::FvSync::Failed(reason) => {
                    Err(format!("Aktualisierung fehlgeschlagen: {reason}"))
                }
            };
        }
        let stale = if settings.bluray_auto_update { 1 } else { 0 };
        match bluray::setup::download_keydb(&http, &settings.bluray_keydb_url, stale, &target) {
            bluray::setup::KeydbUpdate::Updated { entries } => Ok(format!(
                "Schlüsseldatenbank aktualisiert: {entries} Einträge."
            )),
            bluray::setup::KeydbUpdate::Fresh { age_days } => Ok(format!(
                "Schlüsseldatenbank ist aktuell ({age_days} Tage alt)."
            )),
            bluray::setup::KeydbUpdate::Failed(reason) => {
                Err(format!("Aktualisierung fehlgeschlagen: {reason}"))
            }
        }
    })
    .await?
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
    let settings = meta.load_settings()?;
    let rules = settings.flag_rules;
    let keydb =
        Some(PathBuf::from(&settings.bluray_keydb_path)).filter(|p| !p.as_os_str().is_empty());
    let allow_bdplus_risk = settings.bluray_allow_bdplus_risk;
    let bluray_backend = settings.bluray_backend;
    let makemkv_exe = bluray::makemkv::find_from_env().map(|m| m.exe);
    let token = new_token(&state.analyze_cancel)?;
    if let Ok(mut slot) = state.last_source.lock() {
        *slot = Some(PathBuf::from(&path));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let result = source::analyze_source_options(
            &SystemRunner,
            &paths.ffprobe,
            Path::new(&path),
            &mut |done, total| {
                let _ = app.emit("analyze-progress", AnalyzeProgress { done, total });
            },
            &token,
            &rules,
            &source::AnalyzeOptions {
                keydb,
                bdplus_dir: std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("bdplus")),
                allow_bdplus_risk,
                backend: bluray_backend,
                makemkv_exe,
                decrypters: running_decrypters(&SystemRunner),
                ..Default::default()
            },
        );
        let disc_inf = bluray::decrypter::has_disc_inf(Path::new(&path));
        let disc = match &result {
            Ok(a) if a.disc_id.is_some() => Some(bluray::aacs::DiscStatus {
                disc_id: a.disc_id.clone(),
                needs_key: a.needs_key,
                reason: a.warnings.last().cloned().filter(|_| a.needs_key),
                disc_inf,
            }),
            Err(source::SourceError::BlurayProtected { disc_id, reason }) => {
                Some(bluray::aacs::DiscStatus {
                    disc_id: disc_id.clone(),
                    needs_key: true,
                    reason: Some(source::bluray_protected_message(disc_id.as_deref(), reason)),
                    disc_inf,
                })
            }
            _ => None,
        };
        if let Some(disc) = disc
            && let Ok(mut slot) = app.state::<AppState>().last_disc.lock()
        {
            *slot = Some(disc);
        }
        let structural = result.as_ref().is_ok_and(|a| a.structural_protection);
        if let Ok(mut slot) = app.state::<AppState>().last_structural.lock() {
            *slot = structural;
        }
        result
            .map(|mut a| {
                // Blu-ray metadata names the film better than the volume label.
                if let Some(t) = a.meta_title.clone() {
                    a.name = t;
                } else if let Some(n) = name.filter(|n| !n.is_empty()) {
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
        let created = match job.output.parent() {
            Some(dir) => archive::create_dirs(dir)
                .map_err(|e| format!("Ordner {} kann nicht angelegt werden: {e}", dir.display()))?,
            None => Vec::new(),
        };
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
        match encode {
            Some((profile, encoder)) => encode::run_encode(
                &SystemRunner,
                ffmpeg,
                &job,
                profile,
                encoder,
                sink,
                token.clone(),
            ),
            None => export::run_export(&SystemRunner, ffmpeg, &job, sink, token.clone()),
        }
        .map_err(|e| {
            // Nothing was archived: do not leave the empty folders behind.
            archive::remove_empty_dirs(&created);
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
    archive::require_target_root(Path::new(&request.target_dir)).map_err(|e| e.to_string())?;
    let paths = ffmpeg_paths()?;
    let token = new_token(&state.export_cancel)?;
    tauri::async_runtime::spawn_blocking(move || {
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

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct IsoProgressEvent {
    written: u64,
    total: u64,
}

/// Write a decrypted Blu-ray folder as an ISO image (Task_52).
#[tauri::command]
async fn export_iso(
    app: AppHandle,
    state: State<'_, AppState>,
    meta: State<'_, meta::MetaState>,
    source: String,
    target: String,
) -> Result<String, String> {
    let archive_root = meta
        .load_settings()
        .map(|s| s.target_dir)
        .unwrap_or_default();
    let claim = state
        .iso_job
        .claim()
        .ok_or_else(|| "Es läuft bereits ein ISO-Export.".to_string())?;
    blocking(move || {
        let token = claim.token();
        let source_path = PathBuf::from(&source);
        let target_path = PathBuf::from(&target);
        if !source_path.join("BDMV").is_dir() {
            return Err("Keine Blu-ray-Struktur (BDMV) im Quellordner".to_string());
        }
        if target_path.exists() {
            return Err(format!(
                "Die Zieldatei „{}“ existiert bereits. Bitte einen anderen Dateinamen wählen.",
                target_path.display()
            ));
        }
        archive::check_iso_space(&archive::SystemDiskSpace, &source_path, &target_path)
            .map_err(|e| e.to_string())?;
        let progress_app = app.clone();
        let mut on_progress = |written: u64, total: u64| {
            let _ = progress_app.emit("iso-progress", IsoProgressEvent { written, total });
        };
        let summary =
            bluray::udf_write::write_iso(&source_path, &target_path, &mut on_progress, token)
                .map_err(|e| e.to_string())?;
        let in_archive =
            !archive_root.trim().is_empty() && target_path.starts_with(Path::new(&archive_root));
        let note = if in_archive {
            let label = source_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Quelle");
            let entry = archive::ManifestEntry::describe_iso(&target_path, label).map_err(|e| {
                format!("ISO geschrieben, aber Manifest-Eintrag fehlgeschlagen: {e}")
            })?;
            archive::add_to_manifest(&target_path, entry).map_err(|e| {
                format!("ISO geschrieben, aber Manifest-Eintrag fehlgeschlagen: {e}")
            })?;
            ""
        } else {
            " (nicht im Archivordner – kein Manifest-Eintrag)"
        };
        let name = target_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| target_path.display().to_string());
        let size = if summary.bytes >= 1_000_000_000 {
            format!("{:.1} GB", summary.bytes as f64 / 1_000_000_000.0)
        } else {
            format!("{:.1} MB", summary.bytes as f64 / 1_000_000.0)
        };
        Ok(format!("ISO gespeichert: {name} ({size}){note}."))
    })
    .await?
}

#[tauri::command]
fn cancel_iso(state: State<'_, AppState>) {
    state.iso_job.cancel();
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanExportRequest {
    plan: MatchPlan,
    titles: Vec<Title>,
    target_dir: String,
    media: MediaRef,
    /// Hand-picked or existing series/movie folder (`None` = default name).
    #[serde(default)]
    media_dir: Option<String>,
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
    media_dir: Option<&str>,
    episodes: &[Episode],
    naming: &NamingConfig,
    ext: &str,
) -> Vec<Option<PathBuf>> {
    let dir = naming::resolve_media_folder(&PathBuf::from(target_dir), naming, media, media_dir);
    plan.items
        .iter()
        .map(|item| naming::item_path_in(&dir, naming, media, item, episodes, ext))
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetsRequest {
    plan: MatchPlan,
    target_dir: String,
    media: MediaRef,
    #[serde(default)]
    media_dir: Option<String>,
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
async fn preview_targets(
    meta: State<'_, meta::MetaState>,
    request: TargetsRequest,
) -> Result<Vec<TargetInfo>, String> {
    let naming = meta.load_settings()?.naming;
    // `exists()` per file on the archive drive: a sleeping USB disk takes seconds.
    blocking(move || preview_targets_blocking(&request, &naming)).await
}

fn preview_targets_blocking(request: &TargetsRequest, naming: &NamingConfig) -> Vec<TargetInfo> {
    plan_targets(
        &request.plan,
        &request.target_dir,
        &request.media,
        request.media_dir.as_deref(),
        &request.episodes,
        naming,
        ext_for(&request.profile),
    )
    .into_iter()
    .map(|p| TargetInfo {
        exists: p.as_ref().is_some_and(|p| p.exists()),
        path: p.map(|p| p.display().to_string()),
    })
    .collect()
}

/// Exports according to the confirmed match plan (split parts included).
#[tauri::command]
async fn export_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    meta: State<'_, meta::MetaState>,
    request: PlanExportRequest,
) -> Result<ExportResult, String> {
    archive::require_target_root(Path::new(&request.target_dir)).map_err(|e| e.to_string())?;
    let paths = ffmpeg_paths()?;
    let settings = meta.load_settings()?;
    let naming = settings.naming;
    let sidecars = settings.sidecars;
    let http = meta.http();
    let hw = if request.profile.is_some() {
        hw_encoders(&state, &paths.ffmpeg)
    } else {
        Vec::new()
    };
    let token = new_token(&state.export_cancel)?;
    tauri::async_runtime::spawn_blocking(move || {
        let targets = plan_targets(
            &request.plan,
            &request.target_dir,
            &request.media,
            request.media_dir.as_deref(),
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
            result.warnings = nfo::write_archive_metadata_with(
                &http,
                &SystemRunner,
                &paths.ffmpeg,
                &input,
                &done,
                &sidecars,
            );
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
    /// Full-disc MakeMKV backup instead of title exports (Task_48).
    #[serde(default)]
    backup: Option<bool>,
    #[serde(flatten)]
    export: PlanExportRequest,
}

/// Put the confirmed plan into the queue (Task_13); targets/collisions are resolved now.
#[tauri::command]
async fn queue_add(
    app: AppHandle,
    meta: State<'_, meta::MetaState>,
    request: QueueAddRequest,
) -> Result<u64, String> {
    let settings = meta.load_settings()?;
    // Archive drive and optical drive are queried: off the main thread, or the
    // window hangs while a USB disk wakes up.
    let job = blocking(move || {
        let makemkv_exe = bluray::makemkv::find_from_env().map(|m| m.exe);
        build_queue_job(request, settings, makemkv_exe)
    })
    .await??;
    let state = app.state::<queue_cmds::QueueState>();
    Ok(queue_cmds::add_job(job, &state, &app))
}

/// Resolve targets, collisions and free space for a queue job (id set on add).
fn build_queue_job(
    request: QueueAddRequest,
    settings: plattenbau_core::settings::Settings,
    makemkv_exe: Option<PathBuf>,
) -> Result<Job, String> {
    let naming = settings.naming;
    let backend = settings.bluray_backend;
    let backup = request.backup.unwrap_or(false);
    let r = request.export;
    archive::require_target_root(Path::new(&r.target_dir)).map_err(|e| e.to_string())?;
    let targets = plan_targets(
        &r.plan,
        &r.target_dir,
        &r.media,
        r.media_dir.as_deref(),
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
    let metadata = JobMetadata {
        series: r.series,
        season: r
            .season
            .map(|s| matching::season_with_custom_titles(&r.plan, &s)),
        movie: r.movie,
        sidecars: settings.sidecars,
    };
    let mut job = Job::new(
        0,
        request.label,
        request.from_drive,
        items,
        r.profile,
        Some(metadata),
    );
    job.backup = backup;
    if job.backup {
        plattenbau_core::queue::check_backup_job(&job, backend, makemkv_exe.as_deref())?;
        plattenbau_core::queue::check_backup_space(&archive::SystemDiskSpace, &job, None)?;
    } else {
        archive::check_space(
            &archive::SystemDiskSpace,
            &PathBuf::from(&r.target_dir),
            needed,
        )
        .map_err(|e| e.to_string())?;
    }
    // The disc is in the drive now: later reads check it is still there.
    job.remember_disc(&SystemDrives);
    Ok(job)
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
    let hardware = blocking(move || hw_encoders(&app.state::<AppState>(), &paths.ffmpeg)).await?;
    Ok(EncoderInfo { hardware })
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
    #[serde(default)]
    media_dir: Option<String>,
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

/// An existing archive folder for this series/movie (same ID in its NFO or
/// same name with another year), so later seasons land in the same folder.
#[tauri::command]
async fn find_media_folder(
    meta: State<'_, meta::MetaState>,
    target_dir: String,
    media: MediaRef,
    ids: plattenbau_core::metadata::ExternalIds,
) -> Result<Option<String>, String> {
    if target_dir.trim().is_empty() {
        return Ok(None);
    }
    let Ok(settings) = meta.load_settings() else {
        return Ok(None);
    };
    // Reads the NFO of every folder below Serien/Filme.
    blocking(move || {
        naming::find_media_folder(Path::new(&target_dir), &settings.naming, &media, &ids)
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
async fn propose_plan(
    meta: State<'_, meta::MetaState>,
    request: ProposeRequest,
) -> Result<ProposeResult, String> {
    let settings = meta.load_settings();
    // Reads the archive index (manifest, files) on the archive drive.
    blocking(move || propose_plan_blocking(request, settings)).await
}

fn propose_plan_blocking(
    request: ProposeRequest,
    settings: Result<plattenbau_core::settings::Settings, String>,
) -> ProposeResult {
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
    let archived = match (&request.target_dir, &request.media, settings) {
        (Some(dir), Some(media), Ok(s)) if !dir.is_empty() => {
            let folder = naming::resolve_media_folder(
                &PathBuf::from(dir),
                &s.naming,
                media,
                request.media_dir.as_deref(),
            );
            archive::archived_episodes(&folder)
        }
        _ => Default::default(),
    };
    let start = request.start_episode.unwrap_or_else(|| {
        if archived.iter().any(|(s, _)| *s == request.season) {
            archive::next_unarchived_episode(&archived, request.season)
        } else {
            let estimate =
                matching::estimate_start_episode(&request.titles, request.disc, season_len);
            matching::refine_start_by_runtime(&request.titles, &request.episodes, estimate)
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
async fn list_drives() -> Result<Vec<DriveInfo>, String> {
    // A drive that is spinning up or read by a queue job answers slowly.
    blocking(|| SystemDrives.list()).await
}

#[tauri::command]
async fn eject_drive(letter: String) -> Result<(), String> {
    blocking(move || SystemDrives.eject(&letter).map_err(|e| e.to_string())).await?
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(AppState::default())
        .manage(meta::MetaState::default())
        .manage(queue_cmds::QueueState::default())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let cache = app.path().app_cache_dir()?.join("metadata");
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
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            find_media_folder,
            ffmpeg_status,
            bluray_status,
            bluray_keydb_update,
            bluray_bdplus_state,
            bluray_bdplus_fetch,
            bluray_diagnostics,
            bluray_set_playlist,
            analyze_source,
            cancel_analyze,
            export_titles,
            export_plan,
            export_iso,
            cancel_iso,
            preview_targets,
            queue_add,
            verify_archive,
            queue_cmds::queue_get,
            queue_cmds::queue_pause,
            queue_cmds::queue_cancel,
            queue_cmds::queue_remove,
            queue_cmds::queue_remove_finished,
            queue_cmds::queue_move,
            queue_cmds::queue_retry,
            queue_cmds::queue_retry_rescue,
            queue_cmds::queue_retry_rescue_sectors,
            encoder_info,
            estimate_size,
            propose_plan,
            cancel_export,
            list_drives,
            eject_drive,
            meta::get_settings,
            meta::save_settings,
            meta::guess_disc,
            meta::guess_media_kind,
            meta::test_api_keys,
            queue_cmds::queue_report,
            queue_cmds::shutdown_get,
            queue_cmds::shutdown_set,
            queue_cmds::shutdown_abort,
            queue_cmds::save_report,
            queue_cmds::export_disc_fixture,
            meta::apply_track_rules,
            meta::search_media,
            meta::series_details,
            meta::season_details,
            meta::movie_details
        ])
        .run(tauri::generate_context!())
        .expect("error while running Plattenbau");
}
