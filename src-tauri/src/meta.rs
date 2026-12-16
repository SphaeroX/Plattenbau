//! Commands for settings and metadata (search, series/movie details).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use plattenbau_core::disclabel::{self, DiscGuess};
use plattenbau_core::metadata::{
    FanartProvider, HttpClient, HttpConfig, MediaKind, MetadataService, MovieOutcome,
    SearchOutcome, SeasonOutcome, Series, SeriesOutcome, TmdbProvider, TvmazeProvider,
    WikidataLocalizer,
};
use plattenbau_core::settings::Settings;
use tauri::State;

/// Files and folders in the app data directory, resolved at startup.
#[derive(Default)]
pub struct MetaState {
    pub settings_file: Mutex<PathBuf>,
    pub cache_dir: Mutex<PathBuf>,
    pub http: Mutex<Option<Arc<HttpClient>>>,
}

impl MetaState {
    pub fn init(&self, settings_file: PathBuf, cache_dir: PathBuf) {
        if let Ok(mut f) = self.settings_file.lock() {
            *f = settings_file;
        }
        if let Ok(mut c) = self.cache_dir.lock() {
            *c = cache_dir.clone();
        }
        if let Ok(mut h) = self.http.lock() {
            *h = Some(Arc::new(HttpClient::new(HttpConfig {
                cache_dir: Some(cache_dir),
                ..Default::default()
            })));
        }
    }

    fn settings_path(&self) -> Result<PathBuf, String> {
        self.settings_file
            .lock()
            .map(|p| p.clone())
            .map_err(|e| e.to_string())
    }

    /// Folder of the settings file (app data directory); sync state lives here.
    pub fn data_dir(&self) -> Result<PathBuf, String> {
        let path = self.settings_path()?;
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "Einstellungsordner fehlt".to_string())
    }

    pub fn load_settings(&self) -> Result<Settings, String> {
        let s = Settings::load(&self.settings_path()?)
            .map(|s| s.with_env_overrides(|k| std::env::var(k).ok()))
            .map_err(|e| e.to_string())?;
        if let Ok(mut d) = crate::FFMPEG_DIR.lock() {
            *d = (!s.ffmpeg_dir.is_empty()).then(|| PathBuf::from(&s.ffmpeg_dir));
        }
        Ok(s)
    }

    pub fn http(&self) -> Arc<HttpClient> {
        self.http
            .lock()
            .ok()
            .and_then(|h| h.clone())
            .unwrap_or_else(|| Arc::new(HttpClient::new(HttpConfig::default())))
    }

    /// A service configured from the current settings (cheap to build).
    pub fn service(&self) -> Result<MetadataService, String> {
        let s = self.load_settings()?;
        let http = self.http();
        let lang2 = s
            .metadata_language
            .split('-')
            .next()
            .unwrap_or("de")
            .to_string();
        Ok(MetadataService::new(
            Box::new(
                TmdbProvider::new(http.clone(), s.tmdb_api_key.clone())
                    .with_languages(s.metadata_language.clone(), s.fallback_language.clone()),
            ),
            Some(Box::new(TvmazeProvider::new(http.clone()))),
            vec![Box::new(FanartProvider::new(
                http.clone(),
                s.fanart_api_key.clone(),
            ))],
        )
        .with_artwork_language(lang2)
        // Localized titles without a key when TMDB is missing (TVmaze is English only).
        .with_localizer(WikidataLocalizer::new(http, s.metadata_language.clone())))
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, MetaState>) -> Result<Settings, String> {
    // Stored values only (env overrides are not written back).
    let path = state.settings_path()?;
    Settings::load(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(state: State<'_, MetaState>, settings: Settings) -> Result<(), String> {
    let errors = settings.validate();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if let Ok(mut d) = crate::FFMPEG_DIR.lock() {
        *d = (!settings.ffmpeg_dir.is_empty()).then(|| PathBuf::from(&settings.ffmpeg_dir));
    }
    settings
        .save(&state.settings_path()?)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn guess_disc(label: String) -> DiscGuess {
    disclabel::parse_disc_label(&label)
}

/// Movie or series, judged from the analysed titles and the label (Task_35).
#[tauri::command]
pub fn guess_media_kind(
    label: String,
    titles: Vec<plattenbau_core::source::Title>,
) -> plattenbau_core::matching::KindGuess {
    plattenbau_core::matching::guess_kind(&titles, &disclabel::parse_disc_label(&label))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn search_media(
    state: State<'_, MetaState>,
    query: String,
    kind: Option<MediaKind>,
) -> Result<SearchOutcome, String> {
    let svc = state.service()?;
    blocking(move || svc.search(&query, kind).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn series_details(
    state: State<'_, MetaState>,
    provider: String,
    id: String,
) -> Result<SeriesOutcome, String> {
    let svc = state.service()?;
    blocking(move || {
        if provider == "tvmaze" {
            svc.series_from_tvmaze(&id)
        } else {
            svc.series(&id)
        }
        .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn season_details(
    state: State<'_, MetaState>,
    series: Series,
    number: u32,
) -> Result<SeasonOutcome, String> {
    let svc = state.service()?;
    blocking(move || svc.season(&series, number).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn movie_details(
    state: State<'_, MetaState>,
    id: String,
) -> Result<MovieOutcome, String> {
    let svc = state.service()?;
    blocking(move || svc.movie(&id).map_err(|e| e.to_string())).await
}

/// Pre-select tracks of all titles with the language filter from the settings.
#[tauri::command]
pub fn apply_track_rules(
    state: State<'_, MetaState>,
    titles: Vec<plattenbau_core::source::Title>,
) -> Result<Vec<plattenbau_core::source::Title>, String> {
    let rules = state.load_settings()?.tracks;
    Ok(titles
        .into_iter()
        .map(|mut t| {
            t.tracks = Some(plattenbau_core::tracks::select_tracks(&t, &rules));
            t
        })
        .collect())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyCheck {
    /// `None` = ok, otherwise the error message.
    pub tmdb: Option<String>,
    pub fanart: Option<String>,
}

/// "Testen" buttons in the settings: check the entered keys online.
#[tauri::command]
pub async fn test_api_keys(
    state: State<'_, MetaState>,
    tmdb_key: String,
    fanart_key: String,
) -> Result<KeyCheck, String> {
    let http = state.http();
    blocking(move || {
        let tmdb = plattenbau_core::metadata::check_tmdb_key(
            &http,
            &tmdb_key,
            "https://api.themoviedb.org/3",
        )
        .err()
        .map(|e| e.to_string());
        let fanart = if fanart_key.trim().is_empty() {
            None
        } else {
            plattenbau_core::metadata::check_fanart_key(
                &http,
                &fanart_key,
                "https://webservice.fanart.tv/v3",
            )
            .err()
            .map(|e| e.to_string())
        };
        Ok(KeyCheck { tmdb, fanart })
    })
    .await
}
