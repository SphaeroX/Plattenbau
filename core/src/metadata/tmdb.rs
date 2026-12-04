//! The Movie Database (TMDB) v3 API.
//!
//! Attribution required in the app: "This product uses the TMDB API but is not
//! endorsed or certified by TMDB."

use std::sync::Arc;

use serde_json::Value;

use super::{
    Episode, ExternalIds, HttpClient, ImageKind, ImageRef, MediaKind, MetadataError,
    MetadataProvider, Movie, SearchHit, Season, SeasonSummary, Series, is_placeholder_title,
    year_of,
};

const DEFAULT_BASE: &str = "https://api.themoviedb.org/3";
const IMAGE_BASE: &str = "https://image.tmdb.org/t/p";
const NAME: &str = "TMDB";

pub struct TmdbProvider {
    http: Arc<HttpClient>,
    key: String,
    base: String,
    language: String,
    fallback: String,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}

fn opt_text(v: &Value) -> Option<String> {
    Some(text(v)).filter(|s| !s.is_empty())
}

fn id_text(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn image(path: &Value, kind: ImageKind, preview_size: &str) -> Option<ImageRef> {
    let p = path.as_str().filter(|p| !p.is_empty())?;
    Some(ImageRef {
        url: format!("{IMAGE_BASE}/original{p}"),
        preview_url: format!("{IMAGE_BASE}/{preview_size}{p}"),
        kind,
        lang: None,
        source: "tmdb".into(),
    })
}

fn names(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|g| opt_text(&g["name"])).collect())
        .unwrap_or_default()
}

/// Keep `primary` unless empty.
fn or_fallback(primary: String, fallback: impl FnOnce() -> String) -> String {
    if primary.is_empty() {
        fallback()
    } else {
        primary
    }
}

impl TmdbProvider {
    /// `key`: v3 API key or v4 read access token (starts with `eyJ`).
    pub fn new(http: Arc<HttpClient>, key: impl Into<String>) -> Self {
        Self {
            http,
            key: key.into().trim().to_string(),
            base: DEFAULT_BASE.into(),
            language: "de-DE".into(),
            fallback: "en-US".into(),
        }
    }

    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_languages(
        mut self,
        language: impl Into<String>,
        fallback: impl Into<String>,
    ) -> Self {
        self.language = language.into();
        self.fallback = fallback.into();
        self
    }

    fn is_bearer(&self) -> bool {
        self.key.starts_with("eyJ") && self.key.len() > 40
    }

    /// GET `path` with query params; the API key is never part of the cache key.
    fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, MetadataError> {
        if self.key.is_empty() {
            return Err(MetadataError::NoApiKey(NAME.into()));
        }
        let mut url = reqwest::Url::parse(&format!("{}{path}", self.base))
            .map_err(|e| MetadataError::Network(e.to_string()))?;
        {
            let mut q = url.query_pairs_mut();
            for (k, v) in params {
                q.append_pair(k, v);
            }
        }
        let cache_key = format!("tmdb:{url}");
        let mut headers = Vec::new();
        if self.is_bearer() {
            headers.push(("Authorization", format!("Bearer {}", self.key)));
        } else {
            url.query_pairs_mut().append_pair("api_key", &self.key);
        }
        self.http.get_json(url.as_str(), &cache_key, &headers, NAME)
    }

    fn hit(&self, r: &Value, kind: MediaKind) -> SearchHit {
        let (title, orig, date) = match kind {
            MediaKind::Series => (&r["name"], &r["original_name"], &r["first_air_date"]),
            MediaKind::Movie => (&r["title"], &r["original_title"], &r["release_date"]),
        };
        SearchHit {
            id: id_text(&r["id"]).unwrap_or_default(),
            provider: "tmdb".into(),
            kind,
            title: text(title),
            original_title: text(orig),
            year: year_of(date.as_str()),
            overview: text(&r["overview"]),
            poster: image(&r["poster_path"], ImageKind::Poster, "w342"),
        }
    }

    fn search_kind(&self, query: &str, kind: MediaKind) -> Result<Vec<SearchHit>, MetadataError> {
        let path = match kind {
            MediaKind::Series => "/search/tv",
            MediaKind::Movie => "/search/movie",
        };
        let v = self.get(
            path,
            &[
                ("query", query),
                ("language", &self.language),
                ("include_adult", "false"),
            ],
        )?;
        Ok(v["results"]
            .as_array()
            .map(|a| a.iter().map(|r| self.hit(r, kind)).collect())
            .unwrap_or_default())
    }

    fn ids(&self, v: &Value) -> ExternalIds {
        ExternalIds {
            tmdb: id_text(&v["id"]),
            imdb: opt_text(&v["external_ids"]["imdb_id"]).or_else(|| opt_text(&v["imdb_id"])),
            tvdb: id_text(&v["external_ids"]["tvdb_id"]),
            tvmaze: None,
        }
    }
}

impl MetadataProvider for TmdbProvider {
    fn name(&self) -> &str {
        NAME
    }

    fn search(
        &self,
        query: &str,
        kind: Option<MediaKind>,
    ) -> Result<Vec<SearchHit>, MetadataError> {
        match kind {
            Some(k) => self.search_kind(query, k),
            None => {
                let mut hits = self.search_kind(query, MediaKind::Series)?;
                hits.extend(self.search_kind(query, MediaKind::Movie)?);
                Ok(hits)
            }
        }
    }

    fn series(&self, id: &str) -> Result<Series, MetadataError> {
        let path = format!("/tv/{id}");
        let v = self.get(
            &path,
            &[
                ("language", &self.language),
                ("append_to_response", "external_ids"),
            ],
        )?;
        let mut overview = text(&v["overview"]);
        if overview.is_empty() {
            overview = text(&self.get(&path, &[("language", &self.fallback)])?["overview"]);
        }
        let seasons = v["seasons"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| SeasonSummary {
                        number: s["season_number"].as_u64().unwrap_or(0) as u32,
                        name: text(&s["name"]),
                        episode_count: s["episode_count"].as_u64().unwrap_or(0) as u32,
                        poster: image(&s["poster_path"], ImageKind::SeasonPoster, "w185"),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let first_air_date = opt_text(&v["first_air_date"]);
        Ok(Series {
            ids: self.ids(&v),
            title: text(&v["name"]),
            original_title: text(&v["original_name"]),
            year: year_of(first_air_date.as_deref()),
            first_air_date,
            overview,
            genres: names(&v["genres"]),
            studio: names(&v["networks"]).into_iter().next(),
            poster: image(&v["poster_path"], ImageKind::Poster, "w342"),
            fanart: image(&v["backdrop_path"], ImageKind::Fanart, "w780"),
            extra_images: Vec::new(),
            seasons,
        })
    }

    fn season(&self, series_id: &str, number: u32) -> Result<Season, MetadataError> {
        Ok(self.localized_season(series_id, number)?.0)
    }

    fn localized_season(
        &self,
        series_id: &str,
        number: u32,
    ) -> Result<(Season, Vec<u32>), MetadataError> {
        let path = format!("/tv/{series_id}/season/{number}");
        let v = self.get(&path, &[("language", &self.language)])?;
        let eps = v["episodes"].as_array().cloned().unwrap_or_default();
        // No translation: TMDB sends an empty name or a placeholder.
        let name = |e: &Value| Some(text(&e["name"])).filter(|n| !is_placeholder_title(n));
        let needs_fallback = text(&v["overview"]).is_empty()
            || eps.iter().any(|e| {
                name(e).unwrap_or_default().is_empty()
                    || text(&e["overview"]).is_empty()
                    || e["runtime"].is_null()
            });
        let fb = if needs_fallback {
            Some(self.get(&path, &[("language", &self.fallback)])?)
        } else {
            None
        };
        let fb_ep = |n: u64| -> Option<Value> {
            fb.as_ref()?["episodes"]
                .as_array()?
                .iter()
                .find(|e| e["episode_number"].as_u64() == Some(n))
                .cloned()
        };
        let mut fallback = Vec::new();
        let episodes = eps
            .iter()
            .map(|e| {
                let n = e["episode_number"].as_u64().unwrap_or(0);
                let f = fb_ep(n).unwrap_or(Value::Null);
                let title = match name(e).filter(|t| !t.is_empty()) {
                    Some(t) => t,
                    None => match name(&f).filter(|t| !t.is_empty()) {
                        Some(t) => {
                            fallback.push(n as u32);
                            t
                        }
                        // Better a placeholder than nothing.
                        None => or_fallback(text(&e["name"]), || text(&f["name"])),
                    },
                };
                Episode {
                    season: e["season_number"].as_u64().unwrap_or(number as u64) as u32,
                    number: n as u32,
                    title,
                    overview: or_fallback(text(&e["overview"]), || text(&f["overview"])),
                    air_date: opt_text(&e["air_date"]).or_else(|| opt_text(&f["air_date"])),
                    runtime_mins: e["runtime"]
                        .as_u64()
                        .or_else(|| f["runtime"].as_u64())
                        .map(|r| r as u32),
                    still: image(&e["still_path"], ImageKind::Still, "w300")
                        .or_else(|| image(&f["still_path"], ImageKind::Still, "w300")),
                    source: "tmdb".into(),
                }
            })
            .collect();
        let season = Season {
            number,
            name: or_fallback(text(&v["name"]), || {
                fb.as_ref().map(|f| text(&f["name"])).unwrap_or_default()
            }),
            overview: or_fallback(text(&v["overview"]), || {
                fb.as_ref()
                    .map(|f| text(&f["overview"]))
                    .unwrap_or_default()
            }),
            poster: image(&v["poster_path"], ImageKind::SeasonPoster, "w185"),
            episodes,
        };
        Ok((season, fallback))
    }

    fn movie(&self, id: &str) -> Result<Movie, MetadataError> {
        let path = format!("/movie/{id}");
        let v = self.get(
            &path,
            &[
                ("language", &self.language),
                ("append_to_response", "external_ids"),
            ],
        )?;
        let mut overview = text(&v["overview"]);
        if overview.is_empty() {
            overview = text(&self.get(&path, &[("language", &self.fallback)])?["overview"]);
        }
        let release_date = opt_text(&v["release_date"]);
        Ok(Movie {
            ids: self.ids(&v),
            title: text(&v["title"]),
            original_title: text(&v["original_title"]),
            year: year_of(release_date.as_deref()),
            release_date,
            overview,
            runtime_mins: v["runtime"].as_u64().map(|r| r as u32),
            genres: names(&v["genres"]),
            studio: names(&v["production_companies"]).into_iter().next(),
            poster: image(&v["poster_path"], ImageKind::Poster, "w342"),
            fanart: image(&v["backdrop_path"], ImageKind::Fanart, "w780"),
            extra_images: Vec::new(),
        })
    }
}
