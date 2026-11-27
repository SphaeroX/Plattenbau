//! TVmaze (free, no key, English only). Series only – TVmaze has no movies.
//! Rate limit: about 20 requests per 10 seconds per IP.

use std::sync::Arc;

use serde_json::Value;

use super::{
    Episode, ExternalIds, HttpClient, ImageKind, ImageRef, MediaKind, MetadataError,
    MetadataProvider, Movie, SearchHit, Season, SeasonSummary, Series, strip_html, year_of,
};

const DEFAULT_BASE: &str = "https://api.tvmaze.com";
const NAME: &str = "TVmaze";

pub struct TvmazeProvider {
    http: Arc<HttpClient>,
    base: String,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}

fn id_text(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn image(v: &Value, kind: ImageKind) -> Option<ImageRef> {
    let original = v["original"].as_str().filter(|s| !s.is_empty())?;
    Some(ImageRef {
        url: original.to_string(),
        preview_url: v["medium"].as_str().unwrap_or(original).to_string(),
        kind,
        lang: None,
        source: "tvmaze".into(),
    })
}

impl TvmazeProvider {
    pub fn new(http: Arc<HttpClient>) -> Self {
        Self {
            http,
            base: DEFAULT_BASE.into(),
        }
    }

    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, MetadataError> {
        let mut url = reqwest::Url::parse(&format!("{}{path}", self.base))
            .map_err(|e| MetadataError::Network(e.to_string()))?;
        if !params.is_empty() {
            let mut q = url.query_pairs_mut();
            for (k, v) in params {
                q.append_pair(k, v);
            }
        }
        let key = format!("tvmaze:{url}");
        self.http.get_json(url.as_str(), &key, &[], NAME)
    }

    fn show_to_series(&self, s: &Value) -> Series {
        let premiered = s["premiered"]
            .as_str()
            .filter(|d| !d.is_empty())
            .map(str::to_string);
        Series {
            ids: ExternalIds {
                tmdb: None,
                imdb: s["externals"]["imdb"].as_str().map(str::to_string),
                tvdb: id_text(&s["externals"]["thetvdb"]),
                tvmaze: id_text(&s["id"]),
            },
            title: text(&s["name"]),
            original_title: text(&s["name"]),
            year: year_of(premiered.as_deref()),
            first_air_date: premiered,
            overview: strip_html(&text(&s["summary"])),
            genres: s["genres"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|g| g.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            studio: s["network"]["name"]
                .as_str()
                .or(s["webChannel"]["name"].as_str())
                .map(str::to_string),
            poster: image(&s["image"], ImageKind::Poster),
            fanart: None,
            extra_images: Vec::new(),
            seasons: Vec::new(),
        }
    }

    /// Find the TVmaze id via TheTVDB or IMDb id.
    pub fn lookup(&self, ids: &ExternalIds) -> Result<Option<String>, MetadataError> {
        if let Some(t) = &ids.tvmaze {
            return Ok(Some(t.clone()));
        }
        let queries = [
            ("thetvdb", ids.tvdb.as_deref()),
            ("imdb", ids.imdb.as_deref()),
        ];
        for (param, value) in queries {
            let Some(value) = value else { continue };
            match self.get("/lookup/shows", &[(param, value)]) {
                Ok(v) => return Ok(id_text(&v["id"])),
                Err(MetadataError::NotFound(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    fn episodes(&self, id: &str) -> Result<Vec<Episode>, MetadataError> {
        let v = self.get(&format!("/shows/{id}/episodes"), &[])?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter(|e| e["number"].is_u64())
                    .map(|e| Episode {
                        season: e["season"].as_u64().unwrap_or(0) as u32,
                        number: e["number"].as_u64().unwrap_or(0) as u32,
                        title: text(&e["name"]),
                        overview: strip_html(&text(&e["summary"])),
                        air_date: e["airdate"]
                            .as_str()
                            .filter(|d| !d.is_empty())
                            .map(str::to_string),
                        runtime_mins: e["runtime"].as_u64().map(|r| r as u32),
                        still: image(&e["image"], ImageKind::Still),
                        source: "tvmaze".into(),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }
}

impl MetadataProvider for TvmazeProvider {
    fn name(&self) -> &str {
        NAME
    }

    fn search(
        &self,
        query: &str,
        kind: Option<MediaKind>,
    ) -> Result<Vec<SearchHit>, MetadataError> {
        if kind == Some(MediaKind::Movie) {
            return Ok(Vec::new());
        }
        let v = self.get("/search/shows", &[("q", query)])?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .map(|r| {
                        let s = self.show_to_series(&r["show"]);
                        SearchHit {
                            id: s.ids.tvmaze.clone().unwrap_or_default(),
                            provider: "tvmaze".into(),
                            kind: MediaKind::Series,
                            title: s.title,
                            original_title: s.original_title,
                            year: s.year,
                            overview: s.overview,
                            poster: s.poster,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn series(&self, id: &str) -> Result<Series, MetadataError> {
        let mut s = self.show_to_series(&self.get(&format!("/shows/{id}"), &[])?);
        let eps = self.episodes(id)?;
        let mut numbers: Vec<u32> = eps.iter().map(|e| e.season).collect();
        numbers.sort_unstable();
        numbers.dedup();
        s.seasons = numbers
            .into_iter()
            .map(|n| SeasonSummary {
                number: n,
                name: format!("Season {n}"),
                episode_count: eps.iter().filter(|e| e.season == n).count() as u32,
                poster: None,
            })
            .collect();
        Ok(s)
    }

    fn season(&self, series_id: &str, number: u32) -> Result<Season, MetadataError> {
        let episodes: Vec<Episode> = self
            .episodes(series_id)?
            .into_iter()
            .filter(|e| e.season == number)
            .collect();
        if episodes.is_empty() {
            return Err(MetadataError::NotFound(format!(
                "TVmaze {series_id} Staffel {number}"
            )));
        }
        Ok(Season {
            number,
            name: format!("Season {number}"),
            overview: String::new(),
            poster: None,
            episodes,
        })
    }

    fn movie(&self, id: &str) -> Result<Movie, MetadataError> {
        Err(MetadataError::NotFound(format!(
            "TVmaze kennt keine Filme ({id})"
        )))
    }
}
