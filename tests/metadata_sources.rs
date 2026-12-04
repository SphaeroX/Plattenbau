mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::http::{Response, TestServer};
use plattenbau_core::metadata::{
    ArtworkProvider, ExternalIds, FanartProvider, HttpClient, HttpConfig, ImageKind, MediaKind,
    MetadataProvider, MetadataService, TmdbProvider, TvmazeProvider, strip_html,
};

fn fx(dir: &str, name: &str) -> String {
    std::fs::read_to_string(
        common::repo_root()
            .join("tests/fixtures")
            .join(dir)
            .join(name),
    )
    .unwrap()
}

fn http() -> Arc<HttpClient> {
    Arc::new(HttpClient::new(HttpConfig {
        cache_dir: None,
        ttl: Duration::from_secs(60),
        min_interval: Duration::ZERO,
        retry_base: Duration::from_millis(5),
        timeout: Duration::from_secs(5),
    }))
}

/// One server for all three APIs; `tmdb_season_gap` makes TMDB season 1 lack episode 3,
/// `tvmaze_down` makes TVmaze fail with 500.
fn server(tmdb_season_gap: bool, tvmaze_down: Arc<AtomicBool>) -> TestServer {
    TestServer::start(move |r| {
        let lang = r.param("language").unwrap_or_default();
        let p = r.path.as_str();
        if p.starts_with("/tvmaze") && tvmaze_down.load(Ordering::SeqCst) {
            return Response::json(500, "{}");
        }
        match p {
            "/3/search/tv" => Response::json(200, fx("tmdb", "search_tv.json")),
            "/3/tv/57243" => Response::json(200, fx("tmdb", "tv_57243_de.json")),
            "/3/tv/57243/season/1" if lang == "en-US" => {
                Response::json(200, fx("tmdb", "tv_57243_s1_en.json"))
            }
            "/3/tv/57243/season/1" if tmdb_season_gap => {
                Response::json(200, fx("tmdb", "tv_57243_s1_gap.json"))
            }
            "/3/tv/57243/season/1" => Response::json(200, fx("tmdb", "tv_57243_s1_de.json")),
            "/3/movie/999" => Response::json(200, fx("tmdb", "movie_999_de.json")),
            "/tvmaze/search/shows" => Response::json(200, fx("tvmaze", "search.json")),
            "/tvmaze/lookup/shows" if r.param("thetvdb").as_deref() == Some("78804") => {
                Response::json(200, fx("tvmaze", "show_210.json"))
            }
            "/tvmaze/shows/210" => Response::json(200, fx("tvmaze", "show_210.json")),
            "/tvmaze/shows/210/episodes" => Response::json(200, fx("tvmaze", "episodes_210.json")),
            "/fanart/v3/tv/78804" => Response::json(200, fx("fanart", "tv_78804.json")),
            "/fanart/v3/movies/999" => Response::json(200, fx("fanart", "movie_999.json")),
            _ => Response::not_found(),
        }
    })
}

fn tvmaze(s: &TestServer) -> TvmazeProvider {
    TvmazeProvider::new(http()).with_base_url(format!("{}/tvmaze", s.base))
}
fn tmdb(s: &TestServer, key: &str) -> TmdbProvider {
    TmdbProvider::new(http(), key).with_base_url(format!("{}/3", s.base))
}
fn fanart(s: &TestServer, key: &str) -> FanartProvider {
    FanartProvider::new(http(), key).with_base_url(format!("{}/fanart/v3", s.base))
}
fn service(s: &TestServer, tmdb_key: &str, fanart_key: &str) -> MetadataService {
    MetadataService::new(
        Box::new(tmdb(s, tmdb_key)),
        Some(Box::new(tvmaze(s))),
        vec![Box::new(fanart(s, fanart_key))],
    )
}

#[test]
fn html_is_stripped_from_summaries() {
    assert_eq!(
        strip_html("<p><b>Doctor</b> Who &amp; Co.</p>"),
        "Doctor Who & Co."
    );
    assert_eq!(strip_html(""), "");
}

#[test]
fn tvmaze_search_and_episodes() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let p = tvmaze(&s);
    let hits = p.search("Doctor Who", None).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].id, "210");
    assert_eq!(hits[0].year, Some(2005));
    assert_eq!(hits[0].overview, "Doctor Who example summary.");
    assert!(hits[1].poster.is_none());
    assert!(
        p.search("x", Some(MediaKind::Movie)).unwrap().is_empty(),
        "TVmaze has no movies"
    );

    let series = p.series("210").unwrap();
    assert_eq!(series.ids.tvmaze.as_deref(), Some("210"));
    assert_eq!(series.ids.tvdb.as_deref(), Some("78804"));
    let season = p.season("210", 1).unwrap();
    assert_eq!(season.episodes.len(), 4);
    assert_eq!(season.episodes[1].overview, "TVmaze 2 & more.");
    assert_eq!(
        season.episodes[0].still.as_ref().unwrap().kind,
        ImageKind::Still
    );
}

#[test]
fn tvmaze_lookup_by_external_ids() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let ids = ExternalIds {
        tvdb: Some("78804".into()),
        ..Default::default()
    };
    assert_eq!(tvmaze(&s).lookup(&ids).unwrap().as_deref(), Some("210"));
    let none = ExternalIds::default();
    assert_eq!(tvmaze(&s).lookup(&none).unwrap(), None);
}

#[test]
fn fanart_series_and_movie_art() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let ids = ExternalIds {
        tvdb: Some("78804".into()),
        tmdb: Some("57243".into()),
        ..Default::default()
    };
    let art = fanart(&s, "k").series_art(&ids, "de").unwrap();
    let logo = art.iter().find(|i| i.kind == ImageKind::Logo).unwrap();
    assert_eq!(logo.lang.as_deref(), Some("de"), "preferred language first");
    assert!(art.iter().any(|i| i.kind == ImageKind::Banner));
    assert!(art.iter().any(|i| i.kind == ImageKind::ClearArt));
    assert!(logo.preview_url.contains("/preview/"));
    let movie = fanart(&s, "k")
        .movie_art(
            &ExternalIds {
                tmdb: Some("999".into()),
                ..Default::default()
            },
            "de",
        )
        .unwrap();
    assert!(movie.iter().any(|i| i.kind == ImageKind::Logo));
}

#[test]
fn fanart_without_key_is_skipped() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let ids = ExternalIds {
        tvdb: Some("78804".into()),
        ..Default::default()
    };
    assert!(fanart(&s, "").series_art(&ids, "de").unwrap().is_empty());
    assert_eq!(s.requests().len(), 0);
}

#[test]
fn aggregated_season_fills_gaps_from_tvmaze_and_marks_sources() {
    let s = server(true, Arc::new(AtomicBool::new(false)));
    let svc = service(&s, "k", "f");
    let series = svc.series("57243").unwrap();
    assert_eq!(series.series.ids.tvmaze.as_deref(), Some("210"));
    let out = svc.season(&series.series, 1).unwrap();
    let eps = &out.season.episodes;
    // TMDB delivered 1,2 (2 via English fallback); TVmaze adds 3 and 4
    assert_eq!(
        eps.iter().map(|e| e.number).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(eps[2].title, "The Unquiet Dead");
    assert_eq!(eps[0].source, "tmdb");
    assert_eq!(eps[2].source, "tvmaze");
    assert!(out.warnings.is_empty());
}

#[test]
fn aggregated_series_includes_fanart_artwork() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let out = service(&s, "k", "f").series("57243").unwrap();
    assert!(
        out.series
            .extra_images
            .iter()
            .any(|i| i.kind == ImageKind::Logo)
    );
    assert!(out.series.poster.is_some());
}

#[test]
fn failing_secondary_source_only_warns() {
    let down = Arc::new(AtomicBool::new(true));
    let s = server(true, down);
    let svc = service(&s, "k", "f");
    let series = svc.series("57243").unwrap();
    let out = svc.season(&series.series, 1).unwrap();
    assert_eq!(out.season.episodes.len(), 2, "only TMDB episodes");
    assert!(!out.warnings.is_empty());
    assert!(out.warnings[0].contains("TVmaze"));
}

#[test]
fn search_falls_back_to_tvmaze_without_tmdb_key() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let out = service(&s, "", "")
        .search("Doctor Who", Some(MediaKind::Series))
        .unwrap();
    assert!(!out.hits.is_empty());
    assert!(out.hits.iter().all(|h| h.provider == "tvmaze"));
    assert!(out.warnings.iter().any(|w| w.contains("API-Schlüssel")));
}

#[test]
fn movies_get_fanart_too() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let m = service(&s, "k", "f").movie("999").unwrap();
    assert!(
        m.movie
            .extra_images
            .iter()
            .any(|i| i.kind == ImageKind::Banner)
    );
}

#[test]
fn tvmaze_only_series_loads_seasons_without_tmdb_warning() {
    let s = server(false, Arc::new(AtomicBool::new(false)));
    let svc = service(&s, "", "");
    let series = svc.series_from_tvmaze("210").unwrap().series;
    assert!(series.ids.tmdb.is_none());
    let out = svc.season(&series, 1).unwrap();
    assert_eq!(out.season.episodes.len(), 4);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
}

#[test]
fn staffel_meldet_titel_aus_der_ersatzsprache() {
    let s = server(true, Arc::new(AtomicBool::new(false)));
    let svc = service(&s, "k", "f");
    let series = svc.series("57243").unwrap();
    assert!(
        !series.title_fallback,
        "TMDB liefert den deutschen Serientitel"
    );
    let out = svc.season(&series.series, 1).unwrap();
    // 2 per TMDB-Ersatzsprache, 3 und 4 englisch von TVmaze.
    assert_eq!(out.fallback_titles, [2, 3, 4]);
}

#[test]
fn englisch_bevorzugt_meldet_keine_ersatztitel() {
    let s = server(true, Arc::new(AtomicBool::new(false)));
    let svc = MetadataService::new(
        Box::new(tmdb(&s, "k").with_languages("en-US", "de-DE")),
        Some(Box::new(tvmaze(&s))),
        vec![],
    )
    .with_artwork_language("en");
    let series = svc.series("57243").unwrap();
    let out = svc.season(&series.series, 1).unwrap();
    assert_eq!(out.fallback_titles, Vec::<u32>::new());
}
