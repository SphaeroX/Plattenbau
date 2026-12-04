//! Combines providers by fixed priorities:
//! texts TMDB (de → en) → TVmaze (en); episode lists TMDB, gaps from TVmaze;
//! artwork TMDB + Fanart.tv; English TVmaze titles are translated via Wikidata.
//! A failing secondary source only yields a warning.

use serde::Serialize;

use super::{
    ArtworkProvider, ImageKind, MediaKind, MetadataError, MetadataProvider, Movie, SearchHit,
    Season, Series, TvmazeProvider, WikidataLocalizer,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOutcome {
    pub hits: Vec<SearchHit>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesOutcome {
    pub series: Series,
    pub warnings: Vec<String>,
    /// The title is not in the preferred language (English TVmaze title).
    pub title_fallback: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonOutcome {
    pub season: Season,
    pub warnings: Vec<String>,
    /// Episodes whose title is not in the preferred language (fallback language
    /// or English TVmaze title without translation).
    pub fallback_titles: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovieOutcome {
    pub movie: Movie,
    pub warnings: Vec<String>,
}

pub struct MetadataService {
    primary: Box<dyn MetadataProvider>,
    tvmaze: Option<Box<TvmazeProvider>>,
    artwork: Vec<Box<dyn ArtworkProvider>>,
    /// Translates English TVmaze titles (no key needed).
    localizer: Option<WikidataLocalizer>,
    /// Preferred artwork language (ISO 639-1).
    lang: String,
}

const EXTRA_KINDS: [ImageKind; 3] = [ImageKind::Logo, ImageKind::Banner, ImageKind::ClearArt];

impl MetadataService {
    pub fn new(
        primary: Box<dyn MetadataProvider>,
        tvmaze: Option<Box<TvmazeProvider>>,
        artwork: Vec<Box<dyn ArtworkProvider>>,
    ) -> Self {
        Self {
            primary,
            tvmaze,
            artwork,
            localizer: None,
            lang: "de".into(),
        }
    }

    pub fn with_localizer(mut self, localizer: WikidataLocalizer) -> Self {
        self.localizer = Some(localizer);
        self
    }

    pub fn with_artwork_language(mut self, lang: impl Into<String>) -> Self {
        self.lang = lang.into();
        self
    }

    pub fn search(
        &self,
        query: &str,
        kind: Option<MediaKind>,
    ) -> Result<SearchOutcome, MetadataError> {
        let mut warnings = Vec::new();
        match self.primary.search(query, kind) {
            Ok(hits) if !hits.is_empty() => return Ok(SearchOutcome { hits, warnings }),
            Ok(_) => {}
            Err(e) => {
                warnings.push(format!("{}: {e}", self.primary.name()));
                if self.tvmaze.is_none() {
                    return Err(e);
                }
            }
        }
        let hits = match &self.tvmaze {
            Some(t) => t.search(query, kind).unwrap_or_else(|e| {
                warnings.push(format!("TVmaze: {e}"));
                Vec::new()
            }),
            None => Vec::new(),
        };
        Ok(SearchOutcome { hits, warnings })
    }

    fn add_series_art(&self, s: &mut Series, warnings: &mut Vec<String>) {
        for a in &self.artwork {
            match a.series_art(&s.ids, &self.lang) {
                Ok(images) => {
                    if s.fanart.is_none() {
                        s.fanart = images.iter().find(|i| i.kind == ImageKind::Fanart).cloned();
                    }
                    s.extra_images
                        .extend(images.into_iter().filter(|i| EXTRA_KINDS.contains(&i.kind)));
                }
                Err(e) => warnings.push(format!("{}: {e}", a.name())),
            }
        }
    }

    /// Series details from the primary provider (TMDB id), enriched with TVmaze id and artwork.
    pub fn series(&self, id: &str) -> Result<SeriesOutcome, MetadataError> {
        let mut warnings = Vec::new();
        let mut series = self.primary.series(id)?;
        if let Some(t) = &self.tvmaze {
            match t.lookup(&series.ids) {
                Ok(tid) => series.ids.tvmaze = tid,
                Err(e) => warnings.push(format!("TVmaze: {e}")),
            }
        }
        self.add_series_art(&mut series, &mut warnings);
        Ok(SeriesOutcome {
            series,
            warnings,
            title_fallback: false,
        })
    }

    /// TVmaze only speaks English.
    fn prefers_english(&self) -> bool {
        self.lang.is_empty() || self.lang.starts_with("en")
    }

    /// Series picked from a TVmaze search hit (fallback without TMDB).
    pub fn series_from_tvmaze(&self, id: &str) -> Result<SeriesOutcome, MetadataError> {
        let t = self
            .tvmaze
            .as_ref()
            .ok_or_else(|| MetadataError::NotFound("TVmaze".into()))?;
        let mut warnings = Vec::new();
        let mut series = t.series(id)?;
        let mut title_fallback = !self.prefers_english();
        if let Some(l) = &self.localizer {
            match l.lookup(&series.ids) {
                Ok(Some(loc)) => {
                    if loc.title.as_ref().is_some_and(|t| !t.trim().is_empty()) {
                        title_fallback = false;
                    }
                    loc.apply_to_series(&mut series)
                }
                Ok(None) => {}
                Err(e) => warnings.push(format!("Wikidata: {e}")),
            }
        }
        self.add_series_art(&mut series, &mut warnings);
        Ok(SeriesOutcome {
            series,
            warnings,
            title_fallback,
        })
    }

    fn needs_gap_fill(series: &Series, season: &Season) -> bool {
        let expected = series
            .seasons
            .iter()
            .find(|s| s.number == season.number)
            .map(|s| s.episode_count);
        expected.is_some_and(|n| (season.episodes.len() as u32) < n)
            || season.episodes.iter().any(|e| e.title.is_empty())
    }

    /// Season with episodes; gaps (missing episodes / titles) are filled from TVmaze.
    pub fn season(&self, series: &Series, number: u32) -> Result<SeasonOutcome, MetadataError> {
        let mut warnings = Vec::new();
        // A series picked from TVmaze has no TMDB id: go straight to TVmaze, no warning.
        let primary = series
            .ids
            .tmdb
            .as_ref()
            .map(|id| self.primary.localized_season(id, number));
        let mut fallback: Vec<u32> = Vec::new();
        let mut season = match primary {
            Some(Ok((s, f))) => {
                fallback = f;
                s
            }
            other => {
                if let Some(Err(e)) = other {
                    warnings.push(format!("{}: {e}", self.primary.name()));
                }
                Season {
                    number,
                    name: String::new(),
                    overview: String::new(),
                    poster: None,
                    episodes: Vec::new(),
                }
            }
        };
        let gap = season.episodes.is_empty() || Self::needs_gap_fill(series, &season);
        let mut tvmaze_titles: Vec<u32> = Vec::new();
        if let (Some(t), true) = (&self.tvmaze, gap) {
            // Retry the lookup if it was not possible when loading the series.
            let tvmaze_id = match series.ids.tvmaze.clone() {
                Some(id) => Ok(Some(id)),
                None => t.lookup(&series.ids),
            };
            let result = match tvmaze_id {
                Ok(Some(tid)) => t.season(&tid, number),
                Ok(None) => Err(MetadataError::NotFound("Serie bei TVmaze unbekannt".into())),
                Err(e) => Err(e),
            };
            match result {
                Ok(extra) => {
                    for e in extra.episodes {
                        match season.episodes.iter_mut().find(|x| x.number == e.number) {
                            Some(x) => {
                                let mut filled = false;
                                if x.title.is_empty() && !e.title.is_empty() {
                                    x.title = e.title.clone();
                                    filled = true;
                                    tvmaze_titles.push(x.number);
                                }
                                if x.overview.is_empty() && !e.overview.is_empty() {
                                    x.overview = e.overview.clone();
                                    filled = true;
                                }
                                if x.runtime_mins.is_none() && e.runtime_mins.is_some() {
                                    x.runtime_mins = e.runtime_mins;
                                    filled = true;
                                }
                                if filled {
                                    x.source = format!("{}+tvmaze", x.source);
                                }
                            }
                            None => {
                                if !e.title.is_empty() {
                                    tvmaze_titles.push(e.number);
                                }
                                season.episodes.push(e)
                            }
                        }
                    }
                    season.episodes.sort_by_key(|e| e.number);
                }
                Err(e) => warnings.push(format!("TVmaze: {e}")),
            }
        }
        if season.episodes.is_empty() {
            return Err(MetadataError::NotFound(format!("Staffel {number}")));
        }
        if !self.prefers_english() {
            fallback.extend(&tvmaze_titles);
        }
        let english = season.episodes.iter().any(|e| e.source.contains("tvmaze"));
        if let (Some(l), true) = (&self.localizer, english) {
            match l.lookup(&series.ids) {
                Ok(Some(loc)) => {
                    let translated = loc.localized_numbers(&season);
                    fallback.retain(|n| !translated.contains(n));
                    loc.apply_to_season(&mut season);
                }
                Ok(None) => {}
                Err(e) => warnings.push(format!("Wikidata: {e}")),
            }
        }
        fallback.sort_unstable();
        fallback.dedup();
        Ok(SeasonOutcome {
            season,
            warnings,
            fallback_titles: fallback,
        })
    }

    pub fn movie(&self, id: &str) -> Result<MovieOutcome, MetadataError> {
        let mut warnings = Vec::new();
        let mut movie = self.primary.movie(id)?;
        for a in &self.artwork {
            match a.movie_art(&movie.ids, &self.lang) {
                Ok(images) => {
                    if movie.fanart.is_none() {
                        movie.fanart = images.iter().find(|i| i.kind == ImageKind::Fanart).cloned();
                    }
                    movie
                        .extra_images
                        .extend(images.into_iter().filter(|i| EXTRA_KINDS.contains(&i.kind)));
                }
                Err(e) => warnings.push(format!("{}: {e}", a.name())),
            }
        }
        Ok(MovieOutcome { movie, warnings })
    }
}
