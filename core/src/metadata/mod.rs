//! Metadata from online databases behind a provider-neutral model.
//!
//! Providers: TMDB (main), TVmaze and Fanart.tv (Task_06), Wikidata for
//! localized titles without a key (Task_19). All are free;
//! paid sources may be added as further [`MetadataProvider`] implementations.

mod fanart;
mod http;
mod service;
mod tmdb;
mod tvmaze;
mod wikidata;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use fanart::FanartProvider;
pub use http::{HttpClient, HttpConfig};
pub use service::{MetadataService, MovieOutcome, SearchOutcome, SeasonOutcome, SeriesOutcome};
pub use tmdb::TmdbProvider;
pub use tvmaze::TvmazeProvider;
pub use wikidata::{LocalizedEpisode, LocalizedSeries, WikidataLocalizer};

#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("Für {0} ist kein API-Schlüssel hinterlegt (Einstellungen → Metadaten).")]
    NoApiKey(String),
    #[error("Der API-Schlüssel für {0} ist ungültig.")]
    InvalidApiKey(String),
    #[error("Nicht gefunden: {0}")]
    NotFound(String),
    #[error("Keine Verbindung zur Datenbank: {0}")]
    Network(String),
    #[error("Die Datenbank meldet zu viele Anfragen – bitte später erneut versuchen.")]
    RateLimited,
    #[error("Unerwartete Antwort der Datenbank: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Series,
    Movie,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImageKind {
    Poster,
    Fanart,
    SeasonPoster,
    Still,
    Logo,
    Banner,
    ClearArt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRef {
    /// Full URL in the size used for archiving (usually original).
    pub url: String,
    /// Small preview URL for the GUI.
    pub preview_url: String,
    pub kind: ImageKind,
    pub lang: Option<String>,
    /// Provider name (`tmdb`, `tvmaze`, `fanart`).
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalIds {
    pub tmdb: Option<String>,
    pub imdb: Option<String>,
    pub tvdb: Option<String>,
    pub tvmaze: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// Provider-specific id.
    pub id: String,
    pub provider: String,
    pub kind: MediaKind,
    pub title: String,
    pub original_title: String,
    pub year: Option<i32>,
    pub overview: String,
    pub poster: Option<ImageRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonSummary {
    pub number: u32,
    pub name: String,
    pub episode_count: u32,
    pub poster: Option<ImageRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub ids: ExternalIds,
    pub title: String,
    pub original_title: String,
    pub year: Option<i32>,
    pub first_air_date: Option<String>,
    pub overview: String,
    pub genres: Vec<String>,
    pub studio: Option<String>,
    pub poster: Option<ImageRef>,
    pub fanart: Option<ImageRef>,
    /// Extra artwork (logos, banners …) from additional providers.
    pub extra_images: Vec<ImageRef>,
    pub seasons: Vec<SeasonSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    pub season: u32,
    pub number: u32,
    pub title: String,
    pub overview: String,
    pub air_date: Option<String>,
    pub runtime_mins: Option<u32>,
    pub still: Option<ImageRef>,
    /// Where the data came from: `tmdb`, `tvmaze` or `tmdb+tvmaze` (filled gaps).
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Season {
    pub number: u32,
    pub name: String,
    pub overview: String,
    pub poster: Option<ImageRef>,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Movie {
    pub ids: ExternalIds,
    pub title: String,
    pub original_title: String,
    pub year: Option<i32>,
    pub release_date: Option<String>,
    pub overview: String,
    pub runtime_mins: Option<u32>,
    pub genres: Vec<String>,
    pub studio: Option<String>,
    pub poster: Option<ImageRef>,
    pub fanart: Option<ImageRef>,
    pub extra_images: Vec<ImageRef>,
}

/// A metadata source. Ids are the provider's own ids.
pub trait MetadataProvider: Send + Sync {
    fn name(&self) -> &str;
    fn search(&self, query: &str, kind: Option<MediaKind>)
    -> Result<Vec<SearchHit>, MetadataError>;
    fn series(&self, id: &str) -> Result<Series, MetadataError>;
    fn season(&self, series_id: &str, number: u32) -> Result<Season, MetadataError>;
    fn movie(&self, id: &str) -> Result<Movie, MetadataError>;
    /// Like [`season`](Self::season), plus the numbers of episodes whose title
    /// is not in the preferred language (taken from the fallback language).
    fn localized_season(
        &self,
        series_id: &str,
        number: u32,
    ) -> Result<(Season, Vec<u32>), MetadataError> {
        Ok((self.season(series_id, number)?, Vec::new()))
    }
}

/// A generic title a database shows when no translation exists
/// (`Episode 3`, `Folge 12` …): as good as no title.
pub fn is_placeholder_title(title: &str) -> bool {
    const WORDS: [&str; 7] = [
        "episode",
        "folge",
        "épisode",
        "episodio",
        "episódio",
        "aflevering",
        "odcinek",
    ];
    let mut parts = title.split_whitespace();
    match (parts.next(), parts.next(), parts.next()) {
        (Some(w), Some(n), None) => {
            WORDS.contains(&w.to_lowercase().as_str()) && n.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

/// `2005-03-26` → 2005
pub(crate) fn year_of(date: Option<&str>) -> Option<i32> {
    date.and_then(|d| d.get(0..4)).and_then(|y| y.parse().ok())
}

/// Additional artwork (logos, banners, clear art) keyed by external ids.
pub trait ArtworkProvider: Send + Sync {
    fn name(&self) -> &str;
    /// `lang`: preferred ISO 639-1 code (e.g. `de`), used for sorting.
    fn series_art(&self, ids: &ExternalIds, lang: &str) -> Result<Vec<ImageRef>, MetadataError>;
    fn movie_art(&self, ids: &ExternalIds, lang: &str) -> Result<Vec<ImageRef>, MetadataError>;
}

/// Remove HTML tags and decode the common entities (TVmaze summaries are HTML).
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

/// Check a TMDB key (v3 key or v4 token) against `/configuration`.
pub fn check_tmdb_key(http: &HttpClient, key: &str, base: &str) -> Result<(), MetadataError> {
    if key.trim().is_empty() {
        return Err(MetadataError::NoApiKey("TMDB".into()));
    }
    let key = key.trim();
    let (url, headers) = if key.starts_with("eyJ") && key.len() > 40 {
        (
            format!("{base}/configuration"),
            vec![("Authorization", format!("Bearer {key}"))],
        )
    } else {
        (format!("{base}/configuration?api_key={key}"), Vec::new())
    };
    http.get_json_uncached(&url, &headers, "TMDB").map(|_| ())
}

/// Check a Fanart.tv personal key with a known series (TheTVDB 78804).
pub fn check_fanart_key(http: &HttpClient, key: &str, base: &str) -> Result<(), MetadataError> {
    if key.trim().is_empty() {
        return Err(MetadataError::NoApiKey("Fanart.tv".into()));
    }
    http.get_json_uncached(
        &format!("{base}/tv/78804?api_key={}", key.trim()),
        &[],
        "Fanart.tv",
    )
    .map(|_| ())
}
