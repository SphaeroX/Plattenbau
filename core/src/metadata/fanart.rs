//! Fanart.tv v3 (free personal API key). Artwork only: logos, banners, clear art …
//! Series are keyed by TheTVDB id, movies by TMDB id.

use std::sync::Arc;

use serde_json::Value;

use super::{ArtworkProvider, ExternalIds, HttpClient, ImageKind, ImageRef, MetadataError};

const DEFAULT_BASE: &str = "https://webservice.fanart.tv/v3";
const NAME: &str = "Fanart.tv";

const TV_KINDS: [(&str, ImageKind); 7] = [
    ("hdtvlogo", ImageKind::Logo),
    ("clearlogo", ImageKind::Logo),
    ("tvbanner", ImageKind::Banner),
    ("hdclearart", ImageKind::ClearArt),
    ("clearart", ImageKind::ClearArt),
    ("showbackground", ImageKind::Fanart),
    ("tvposter", ImageKind::Poster),
];

const MOVIE_KINDS: [(&str, ImageKind); 7] = [
    ("hdmovielogo", ImageKind::Logo),
    ("movielogo", ImageKind::Logo),
    ("moviebanner", ImageKind::Banner),
    ("hdmovieclearart", ImageKind::ClearArt),
    ("movieart", ImageKind::ClearArt),
    ("moviebackground", ImageKind::Fanart),
    ("movieposter", ImageKind::Poster),
];

pub struct FanartProvider {
    http: Arc<HttpClient>,
    key: String,
    base: String,
}

impl FanartProvider {
    pub fn new(http: Arc<HttpClient>, key: impl Into<String>) -> Self {
        Self {
            http,
            key: key.into().trim().to_string(),
            base: DEFAULT_BASE.into(),
        }
    }

    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    fn fetch(&self, path: &str) -> Result<Option<Value>, MetadataError> {
        let url = format!("{}{path}?api_key={}", self.base, self.key);
        let key = format!("fanart:{}{path}", self.base);
        match self.http.get_json(&url, &key, &[], NAME) {
            Ok(v) => Ok(Some(v)),
            Err(MetadataError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn collect(v: &Value, kinds: &[(&str, ImageKind)], lang: &str) -> Vec<ImageRef> {
        let rank = |l: &str| match l {
            l if l == lang => 0,
            "en" => 1,
            "" | "00" => 2,
            _ => 3,
        };
        let mut out = Vec::new();
        for (field, kind) in kinds {
            let mut items: Vec<&Value> = v[*field]
                .as_array()
                .map(|a| a.iter().collect())
                .unwrap_or_default();
            items.sort_by_key(|i| {
                let likes: i64 = i["likes"]
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                (rank(i["lang"].as_str().unwrap_or("")), -likes)
            });
            for i in items {
                let Some(url) = i["url"].as_str() else {
                    continue;
                };
                let lang = i["lang"]
                    .as_str()
                    .filter(|l| !l.is_empty() && *l != "00")
                    .map(str::to_string);
                out.push(ImageRef {
                    url: url.to_string(),
                    preview_url: url.replace("/fanart/", "/preview/"),
                    kind: *kind,
                    lang,
                    source: "fanart".into(),
                });
            }
        }
        out
    }
}

impl ArtworkProvider for FanartProvider {
    fn name(&self) -> &str {
        NAME
    }

    fn series_art(&self, ids: &ExternalIds, lang: &str) -> Result<Vec<ImageRef>, MetadataError> {
        let Some(tvdb) = ids.tvdb.as_deref().filter(|_| !self.key.is_empty()) else {
            return Ok(Vec::new());
        };
        Ok(self
            .fetch(&format!("/tv/{tvdb}"))?
            .map(|v| Self::collect(&v, &TV_KINDS, lang))
            .unwrap_or_default())
    }

    fn movie_art(&self, ids: &ExternalIds, lang: &str) -> Result<Vec<ImageRef>, MetadataError> {
        let Some(id) = ids
            .tmdb
            .as_deref()
            .or(ids.imdb.as_deref())
            .filter(|_| !self.key.is_empty())
        else {
            return Ok(Vec::new());
        };
        Ok(self
            .fetch(&format!("/movies/{id}"))?
            .map(|v| Self::collect(&v, &MOVIE_KINDS, lang))
            .unwrap_or_default())
    }
}
