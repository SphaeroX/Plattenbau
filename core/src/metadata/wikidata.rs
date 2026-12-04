//! Wikidata (free, no key, CC0): localized series and episode titles.
//!
//! TVmaze only knows English titles. Wikidata has episode items with labels in
//! many languages, linked to the series via TVmaze (`P8600`), TheTVDB (`P4835`)
//! or IMDb (`P345`) ids. One SPARQL query per series fetches everything.
//! Season numbers on Wikidata may differ from TVmaze (Doctor Who 2005 is counted
//! together with the classic series), so episodes are matched by English title.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use super::{Episode, ExternalIds, HttpClient, MetadataError, Season, Series};

const DEFAULT_BASE: &str = "https://query.wikidata.org/sparql";
const NAME: &str = "Wikidata";

/// A translated episode title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalizedEpisode {
    /// Season / episode number as counted on Wikidata (may differ from TVmaze).
    pub season: Option<u32>,
    pub number: Option<u32>,
    /// English title (empty if Wikidata has none).
    pub original: String,
    /// Title in the target language.
    pub title: String,
}

/// Titles of one series in the target language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalizedSeries {
    pub title: Option<String>,
    pub episodes: Vec<LocalizedEpisode>,
}

/// Lowercase letters and digits only: `Cat’s In The Bag…` == `Cat's in the Bag...`.
fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl LocalizedSeries {
    /// Replace the series title (the English one stays in `original_title`).
    pub fn apply_to_series(&self, series: &mut Series) {
        if let Some(t) = self.title.as_ref().filter(|t| !t.trim().is_empty()) {
            if series.original_title.is_empty() {
                series.original_title = series.title.clone();
            }
            series.title = t.clone();
        }
    }

    /// Replace English episode titles by their translation. Returns how many changed.
    ///
    /// Match by English title; with several candidates the one at the same
    /// season/number wins, otherwise nothing changes. Entries without an English
    /// title are matched by season and number.
    pub fn apply_to_season(&self, season: &mut Season) -> usize {
        let index = self.by_title();
        let mut changed = 0;
        for ep in &mut season.episodes {
            if let Some(f) = Self::find(&index, ep).filter(|f| f.title != ep.title) {
                ep.title = f.title.clone();
                if !ep.source.contains("wikidata") {
                    ep.source = format!("{}+wikidata", ep.source);
                }
                changed += 1;
            }
        }
        changed
    }

    /// Numbers of the episodes Wikidata has a translation for (even one equal
    /// to the English title), matched like [`apply_to_season`](Self::apply_to_season).
    pub fn localized_numbers(&self, season: &Season) -> Vec<u32> {
        let index = self.by_title();
        season
            .episodes
            .iter()
            .filter(|ep| Self::find(&index, ep).is_some())
            .map(|ep| ep.number)
            .collect()
    }

    fn by_title(&self) -> HashMap<String, Vec<&LocalizedEpisode>> {
        let mut by_title: HashMap<String, Vec<&LocalizedEpisode>> = HashMap::new();
        for e in self.episodes.iter().filter(|e| !e.title.trim().is_empty()) {
            by_title.entry(normalize(&e.original)).or_default().push(e);
        }
        by_title
    }

    fn find<'a>(
        by_title: &HashMap<String, Vec<&'a LocalizedEpisode>>,
        ep: &Episode,
    ) -> Option<&'a LocalizedEpisode> {
        let at =
            |e: &&&LocalizedEpisode| e.season == Some(ep.season) && e.number == Some(ep.number);
        let key = normalize(&ep.title);
        if key.is_empty() {
            return None;
        }
        match by_title.get(&key).map(Vec::as_slice) {
            Some([one]) => Some(*one),
            Some(many) => many.iter().find(at).copied(),
            None => by_title.get("").and_then(|c| c.iter().find(at).copied()),
        }
    }
}

pub struct WikidataLocalizer {
    http: Arc<HttpClient>,
    base: String,
    lang: String,
}

fn value(row: &Value, key: &str) -> Option<String> {
    row[key]["value"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn number(row: &Value, key: &str) -> Option<u32> {
    value(row, key).and_then(|v| v.parse().ok())
}

/// Only characters that are safe inside a SPARQL string literal.
fn literal(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .then(|| s.to_string())
}

/// `Lost (Fernsehserie)` → `Lost` (Wikipedia article titles).
fn strip_disambiguation(title: &str) -> String {
    match title.rfind(" (") {
        Some(i) if title.ends_with(')') && i > 0 => title[..i].trim().to_string(),
        _ => title.trim().to_string(),
    }
}

impl WikidataLocalizer {
    /// `lang`: ISO 639-1 code (`de`, `fr` …) or a tag like `de-DE`.
    pub fn new(http: Arc<HttpClient>, lang: impl Into<String>) -> Self {
        let lang = lang.into();
        let lang = lang.split(['-', '_']).next().unwrap_or("").to_lowercase();
        Self {
            http,
            base: DEFAULT_BASE.into(),
            lang,
        }
    }

    /// Full URL of the SPARQL endpoint.
    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into();
        self
    }

    pub fn language(&self) -> &str {
        &self.lang
    }

    fn query(&self, ids: &ExternalIds) -> Option<String> {
        let candidates = [
            ("P8600", ids.tvmaze.as_deref()),
            ("P4835", ids.tvdb.as_deref()),
            ("P345", ids.imdb.as_deref()),
        ];
        let branches: Vec<String> = candidates
            .iter()
            .enumerate()
            .filter_map(|(i, (prop, id))| {
                let id = literal((*id)?)?;
                Some(format!(
                    "{{ ?show wdt:{prop} \"{id}\" . BIND({} AS ?p) }}",
                    i + 1
                ))
            })
            .collect();
        if branches.is_empty() {
            return None;
        }
        let lang = &self.lang;
        Some(format!(
            r#"SELECT ?show ?showLabel ?article ?ep ?epLabel ?epEn ?season ?number WHERE {{
  {{ SELECT ?show (MIN(?p) AS ?prio) WHERE {{ {branches} }} GROUP BY ?show ORDER BY ?prio LIMIT 1 }}
  OPTIONAL {{ ?show rdfs:label ?showLabel FILTER(LANG(?showLabel) = "{lang}") }}
  OPTIONAL {{ ?a schema:about ?show ; schema:isPartOf <https://{lang}.wikipedia.org/> ; schema:name ?article }}
  OPTIONAL {{
    ?ep wdt:P179 ?show .
    FILTER NOT EXISTS {{ ?ep wdt:P31 wd:Q3464665 }}
    OPTIONAL {{ ?ep rdfs:label ?epLabel FILTER(LANG(?epLabel) = "{lang}") }}
    OPTIONAL {{ ?ep rdfs:label ?epEn FILTER(LANG(?epEn) = "en") }}
    OPTIONAL {{ ?ep p:P4908 ?ps . ?ps ps:P4908 ?s . OPTIONAL {{ ?ps pq:P1545 ?number }} OPTIONAL {{ ?s p:P179 ?ss . ?ss pq:P1545 ?season }} }}
  }}
}}"#,
            branches = branches.join(" UNION ")
        ))
    }

    /// Titles in the target language; `None` for English, without usable ids or
    /// when Wikidata does not know the series.
    pub fn lookup(&self, ids: &ExternalIds) -> Result<Option<LocalizedSeries>, MetadataError> {
        if self.lang.is_empty() || self.lang == "en" || literal(&self.lang).is_none() {
            return Ok(None);
        }
        let Some(query) = self.query(ids) else {
            return Ok(None);
        };
        let mut url =
            reqwest::Url::parse(&self.base).map_err(|e| MetadataError::Network(e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("format", "json")
            .append_pair("query", &query);
        let key = format!("wikidata:{url}");
        let headers = [("Accept", "application/sparql-results+json".to_string())];
        let v = self.http.get_json(url.as_str(), &key, &headers, NAME)?;
        let rows = v["results"]["bindings"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if rows.is_empty() {
            return Ok(None);
        }
        let title = rows.iter().find_map(|r| value(r, "showLabel")).or_else(|| {
            rows.iter()
                .find_map(|r| value(r, "article"))
                .map(|a| strip_disambiguation(&a))
        });
        let mut seen = std::collections::HashSet::new();
        let episodes = rows
            .iter()
            .filter_map(|r| {
                let title = value(r, "epLabel")?;
                let ep = LocalizedEpisode {
                    season: number(r, "season"),
                    number: number(r, "number"),
                    original: value(r, "epEn").unwrap_or_default(),
                    title,
                };
                // Several seasons/labels multiply rows; keep each item/position once.
                seen.insert((value(r, "ep"), ep.season, ep.number))
                    .then_some(ep)
            })
            .collect();
        Ok(Some(LocalizedSeries { title, episodes }))
    }
}
