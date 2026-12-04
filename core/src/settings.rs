//! User settings, stored as JSON in the app data folder. The GUI for them comes in Task_15.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::encode::OutputProfile;
use crate::naming::NamingConfig;
use crate::source::FlagRules;
use crate::tracks::TrackRules;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("Einstellungen konnten nicht gelesen werden: {0}")]
    Read(String),
    #[error("Einstellungen konnten nicht gespeichert werden: {0}")]
    Write(String),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub tmdb_api_key: String,
    pub fanart_api_key: String,
    /// Language for titles and descriptions (TMDB; Wikidata titles without TMDB).
    pub metadata_language: String,
    pub fallback_language: String,
    /// Default archive root.
    pub target_dir: String,
    /// Explicit FFmpeg folder (empty = automatic).
    pub ffmpeg_dir: String,
    /// File/folder naming templates (Task_09).
    pub naming: NamingConfig,
    /// Language filter for audio/subtitles (Task_11).
    pub tracks: TrackRules,
    /// Work folder for disc reads before encoding (empty = app cache).
    pub work_dir: String,
    /// Parallel encodes in the queue (Task_13).
    pub parallel_encodes: u32,
    /// Thresholds for short/duplicate/play-all titles.
    pub flag_rules: FlagRules,
    /// Preselected output; `None` = lossless remux.
    pub default_profile: Option<OutputProfile>,
    /// Windows notification when a job ends / the queue is empty.
    pub notify: bool,
    /// Eject the disc after it has been read.
    pub auto_eject: bool,
    /// Explicit KEYDB path (empty = `%APPDATA%\aacs\KEYDB.cfg`, then `%ProgramData%`).
    pub bluray_keydb_path: String,
    /// Download URL for KEYDB updates.
    pub bluray_keydb_url: String,
    /// Refresh the database when a disc is inserted.
    #[serde(default)]
    pub bluray_auto_update: bool,
    /// Allow BD+ discs without VM/tables (risky, possible picture errors).
    #[serde(default = "yes")]
    pub bluray_allow_bdplus_risk: bool,
    /// The one-time "own discs, legal copies" hint was acknowledged.
    #[serde(default)]
    pub bluray_legal_ack: bool,
    /// Decryption backend for Blu-rays.
    #[serde(default)]
    pub bluray_backend: crate::bluray::makemkv::Backend,
    /// Per-episode `.nfo` and thumbnail next to the videos.
    pub sidecars: crate::nfo::SidecarOptions,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tmdb_api_key: String::new(),
            fanart_api_key: String::new(),
            metadata_language: "de-DE".into(),
            fallback_language: "en-US".into(),
            target_dir: String::new(),
            ffmpeg_dir: String::new(),
            naming: NamingConfig::default(),
            tracks: TrackRules::default(),
            work_dir: String::new(),
            parallel_encodes: 1,
            flag_rules: FlagRules::default(),
            default_profile: Some(OutputProfile::default()),
            notify: true,
            auto_eject: true,
            bluray_keydb_path: String::new(),
            bluray_keydb_url: "https://fvonline-db.bplaced.net/fv_download.php?lang=eng".into(),
            bluray_auto_update: false,
            bluray_allow_bdplus_risk: true,
            bluray_legal_ack: false,
            bluray_backend: crate::bluray::makemkv::Backend::Auto,
            sidecars: crate::nfo::SidecarOptions::default(),
        }
    }
}

/// Never print API keys (logs, error reports).
impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mask = |k: &str| if k.is_empty() { "<leer>" } else { "<gesetzt>" };
        f.debug_struct("Settings")
            .field("tmdb_api_key", &mask(&self.tmdb_api_key))
            .field("fanart_api_key", &mask(&self.fanart_api_key))
            .field("metadata_language", &self.metadata_language)
            .field("fallback_language", &self.fallback_language)
            .field("target_dir", &self.target_dir)
            .field("ffmpeg_dir", &self.ffmpeg_dir)
            .field("naming", &self.naming)
            .field("tracks", &self.tracks)
            .field("work_dir", &self.work_dir)
            .field("parallel_encodes", &self.parallel_encodes)
            .field("flag_rules", &self.flag_rules)
            .field("default_profile", &self.default_profile)
            .field("notify", &self.notify)
            .field("auto_eject", &self.auto_eject)
            .field("bluray_keydb_path", &self.bluray_keydb_path)
            .field("bluray_keydb_url", &self.bluray_keydb_url)
            .field("bluray_auto_update", &self.bluray_auto_update)
            .field("bluray_allow_bdplus_risk", &self.bluray_allow_bdplus_risk)
            .field("bluray_legal_ack", &self.bluray_legal_ack)
            .field("bluray_backend", &self.bluray_backend)
            .field("sidecars", &self.sidecars)
            .finish()
    }
}

impl Settings {
    /// Load from `path`; a missing file yields defaults, a broken one an error.
    pub fn load(path: &Path) -> Result<Self, SettingsError> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| SettingsError::Read(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(SettingsError::Read(e.to_string())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| SettingsError::Write(e.to_string()))?;
        }
        let text =
            serde_json::to_string_pretty(self).map_err(|e| SettingsError::Write(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| SettingsError::Write(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| SettingsError::Write(e.to_string()))
    }

    /// `PLATTENBAU_TMDB_KEY` / `PLATTENBAU_FANART_KEY` override stored keys (development).
    pub fn with_env_overrides(mut self, get: impl Fn(&str) -> Option<String>) -> Self {
        if let Some(k) = get("PLATTENBAU_TMDB_KEY").filter(|k| !k.is_empty()) {
            self.tmdb_api_key = k;
        }
        if let Some(k) = get("PLATTENBAU_FANART_KEY").filter(|k| !k.is_empty()) {
            self.fanart_api_key = k;
        }
        self
    }

    /// All problems as German sentences; empty = valid.
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        for (name, t) in [
            ("Serien", &self.naming.series_template),
            ("Filme", &self.naming.movie_template),
        ] {
            if let Err(msg) = crate::naming::validate_template(t) {
                e.push(format!("Namensschema {name}: {msg}"));
            }
        }
        if !(1..=4).contains(&self.parallel_encodes) {
            e.push("Parallele Kodierungen müssen zwischen 1 und 4 liegen.".into());
        }
        let bad_lang = |l: &String| l.len() != 3 || !l.chars().all(|c| c.is_ascii_lowercase());
        if self
            .tracks
            .audio_langs
            .iter()
            .chain(&self.tracks.subtitle_langs)
            .any(bad_lang)
        {
            e.push(
                "Sprachcode ungültig – bitte dreistellige Codes wie ger, eng, fre verwenden."
                    .into(),
            );
        }
        if self.flag_rules.min_secs < 0.0 {
            e.push("Die Mindestdauer für Titel darf nicht negativ sein.".into());
        }
        let url = self.bluray_keydb_url.trim();
        if !url.is_empty() && !(url.starts_with("http://") || url.starts_with("https://")) {
            e.push("KEYDB-URL muss mit http:// oder https:// beginnen.".into());
        }
        let path = self.bluray_keydb_path.trim();
        if !path.is_empty() && path.ends_with('\\') {
            e.push("KEYDB-Pfad muss auf eine Datei zeigen, nicht auf einen Ordner.".into());
        }
        e
    }
}
