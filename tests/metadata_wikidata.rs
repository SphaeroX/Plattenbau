mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::http::{Response, TestServer};
use plattenbau_core::metadata::{
    Episode, ExternalIds, HttpClient, HttpConfig, LocalizedEpisode, LocalizedSeries,
    MetadataService, Season, TmdbProvider, TvmazeProvider, WikidataLocalizer,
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

/// TVmaze + Wikidata SPARQL; `wikidata_down` makes Wikidata fail with 500.
fn server(wikidata_down: Arc<AtomicBool>) -> TestServer {
    TestServer::start(move |r| match r.path.as_str() {
        "/sparql" if wikidata_down.load(Ordering::SeqCst) => Response::json(500, "{}"),
        "/sparql" => Response::json(200, fx("wikidata", "series_tvmaze_210_de.json")),
        "/tvmaze/shows/210" => Response::json(200, fx("tvmaze", "show_210.json")),
        "/tvmaze/shows/210/episodes" => Response::json(200, fx("tvmaze", "episodes_210.json")),
        _ => Response::not_found(),
    })
}

fn localizer(s: &TestServer, lang: &str) -> WikidataLocalizer {
    WikidataLocalizer::new(http(), lang).with_base_url(format!("{}/sparql", s.base))
}

fn service(s: &TestServer) -> MetadataService {
    MetadataService::new(
        Box::new(TmdbProvider::new(http(), "").with_base_url(format!("{}/3", s.base))),
        Some(Box::new(
            TvmazeProvider::new(http()).with_base_url(format!("{}/tvmaze", s.base)),
        )),
        vec![],
    )
    .with_localizer(localizer(s, "de"))
}

fn ids() -> ExternalIds {
    ExternalIds {
        tvmaze: Some("210".into()),
        tvdb: Some("78804".into()),
        imdb: Some("tt0436992".into()),
        ..Default::default()
    }
}

fn episode(season: u32, number: u32, title: &str) -> Episode {
    Episode {
        season,
        number,
        title: title.into(),
        overview: String::new(),
        air_date: None,
        runtime_mins: None,
        still: None,
        source: "tvmaze".into(),
    }
}

#[test]
fn localizer_reads_series_and_episode_titles() {
    let s = server(Arc::new(AtomicBool::new(false)));
    let loc = localizer(&s, "de").lookup(&ids()).unwrap().unwrap();
    assert_eq!(loc.title.as_deref(), Some("Doctor Who"));
    let end = loc
        .episodes
        .iter()
        .find(|e| e.original == "The End of the World")
        .unwrap();
    assert_eq!(end.title, "Das Ende der Welt");
    // Wikidata counts Doctor Who seasons together with the classic series.
    assert_eq!((end.season, end.number), (Some(27), Some(2)));
    // No German label → not listed as a translation.
    assert!(
        loc.episodes
            .iter()
            .all(|e| e.original != "Aliens of London")
    );
}

#[test]
fn query_uses_all_known_external_ids_and_language() {
    let s = server(Arc::new(AtomicBool::new(false)));
    localizer(&s, "de").lookup(&ids()).unwrap();
    let req = s
        .requests()
        .into_iter()
        .find(|r| r.path == "/sparql")
        .unwrap();
    let q = urldecode(&req.query);
    for needle in [
        "P8600 \"210\"",
        "P4835 \"78804\"",
        "P345 \"tt0436992\"",
        "\"de\"",
    ] {
        assert!(q.contains(needle), "{needle} fehlt in {q}");
    }
    assert!(q.contains("format=json"));
}

#[test]
fn english_needs_no_lookup() {
    let s = server(Arc::new(AtomicBool::new(false)));
    assert!(localizer(&s, "en").lookup(&ids()).unwrap().is_none());
    assert_eq!(s.count("/sparql"), 0);
}

#[test]
fn series_without_ids_needs_no_lookup() {
    let s = server(Arc::new(AtomicBool::new(false)));
    let none = localizer(&s, "de").lookup(&ExternalIds::default()).unwrap();
    assert!(none.is_none());
    assert_eq!(s.count("/sparql"), 0);
}

#[test]
fn unknown_series_yields_none() {
    let s = TestServer::start(|_| {
        Response::json(
            200,
            r#"{"head":{"vars":["show"]},"results":{"bindings":[]}}"#,
        )
    });
    let loc = localizer(&s, "de").lookup(&ids()).unwrap();
    assert!(loc.is_none());
}

#[test]
fn series_title_falls_back_to_wikipedia_article() {
    // Friends has no German label on Wikidata, only a German Wikipedia article.
    let body = r#"{"head":{"vars":["show","showLabel","article","ep","epLabel","epEn","season","number"]},
      "results":{"bindings":[
        {"show":{"type":"uri","value":"http://www.wikidata.org/entity/Q79784"},
         "article":{"xml:lang":"de","type":"literal","value":"Friends"},
         "ep":{"type":"uri","value":"http://www.wikidata.org/entity/Q1"},
         "epLabel":{"xml:lang":"de","type":"literal","value":"Liebe? Nein, doch nicht!"},
         "epEn":{"xml:lang":"en","type":"literal","value":"The Pilot"},
         "season":{"type":"literal","value":"1"},"number":{"type":"literal","value":"1"}}]}}"#;
    let s = TestServer::start(move |_| Response::json(200, body));
    let loc = localizer(&s, "de").lookup(&ids()).unwrap().unwrap();
    assert_eq!(loc.title.as_deref(), Some("Friends"));
    assert_eq!(loc.episodes[0].title, "Liebe? Nein, doch nicht!");
}

#[test]
fn apply_matches_by_title_ignoring_punctuation_and_case() {
    let loc = LocalizedSeries {
        title: None,
        episodes: vec![LocalizedEpisode {
            season: Some(1),
            number: Some(2),
            original: "Cat's in the Bag...".into(),
            title: "Die Katze ist im Sack …".into(),
        }],
    };
    let mut season = Season {
        number: 1,
        name: "Season 1".into(),
        overview: String::new(),
        poster: None,
        episodes: vec![episode(1, 2, "Cat’s In The Bag…"), episode(1, 3, "Other")],
    };
    loc.apply_to_season(&mut season);
    assert_eq!(season.episodes[0].title, "Die Katze ist im Sack …");
    assert_eq!(season.episodes[1].title, "Other");
}

#[test]
fn apply_uses_numbers_only_without_english_title() {
    let loc = LocalizedSeries {
        title: None,
        episodes: vec![
            LocalizedEpisode {
                season: Some(1),
                number: Some(1),
                original: String::new(),
                title: "Der Einstieg".into(),
            },
            // Has an English title that does not match → never used by number.
            LocalizedEpisode {
                season: Some(1),
                number: Some(2),
                original: "Something Else".into(),
                title: "Falsch".into(),
            },
        ],
    };
    let mut season = Season {
        number: 1,
        name: String::new(),
        overview: String::new(),
        poster: None,
        episodes: vec![episode(1, 1, "Pilot"), episode(1, 2, "Cat's in the Bag")],
    };
    loc.apply_to_season(&mut season);
    assert_eq!(season.episodes[0].title, "Der Einstieg");
    assert_eq!(season.episodes[1].title, "Cat's in the Bag");
}

#[test]
fn ambiguous_english_titles_are_not_translated() {
    let ep = |n, t: &str| LocalizedEpisode {
        season: Some(1),
        number: Some(n),
        original: "Pilot".into(),
        title: t.into(),
    };
    let loc = LocalizedSeries {
        title: None,
        episodes: vec![ep(1, "Pilot A"), ep(9, "Pilot B")],
    };
    let mut season = Season {
        number: 1,
        name: String::new(),
        overview: String::new(),
        poster: None,
        episodes: vec![episode(1, 1, "Pilot")],
    };
    loc.apply_to_season(&mut season);
    // Two candidates: the one with matching season/number wins.
    assert_eq!(season.episodes[0].title, "Pilot A");

    let loc = LocalizedSeries {
        title: None,
        episodes: vec![ep(4, "Pilot A"), ep(9, "Pilot B")],
    };
    season.episodes = vec![episode(1, 1, "Pilot")];
    loc.apply_to_season(&mut season);
    // Two candidates, none at this position: keep the English title.
    assert_eq!(season.episodes[0].title, "Pilot");
}

#[test]
fn service_localizes_tvmaze_series_and_episodes() {
    let s = server(Arc::new(AtomicBool::new(false)));
    let svc = service(&s);
    let out = svc.series_from_tvmaze("210").unwrap();
    assert_eq!(out.series.title, "Doctor Who");
    assert_eq!(out.series.original_title, "Doctor Who");
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);

    let season = svc.season(&out.series, 1).unwrap();
    let titles: Vec<&str> = season
        .season
        .episodes
        .iter()
        .map(|e| e.title.as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Rose",
            "Das Ende der Welt",
            "Die rastlosen Toten",
            "Aliens of London"
        ]
    );
    assert!(season.warnings.is_empty(), "{:?}", season.warnings);
    // Translated episodes name their source.
    assert_eq!(season.season.episodes[1].source, "tvmaze+wikidata");
    assert_eq!(season.season.episodes[3].source, "tvmaze");
}

#[test]
fn wikidata_failure_only_warns() {
    let down = Arc::new(AtomicBool::new(true));
    let s = server(down);
    let svc = service(&s);
    let out = svc.series_from_tvmaze("210").unwrap();
    assert!(out.warnings.iter().any(|w| w.starts_with("Wikidata")));
    let season = svc.season(&out.series, 1).unwrap();
    assert_eq!(season.season.episodes[1].title, "The End of the World");
    assert!(season.warnings.iter().any(|w| w.starts_with("Wikidata")));
}

fn urldecode(s: &str) -> String {
    let bytes = s.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
            out.push(u8::from_str_radix(hex, 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn wikipedia_disambiguation_is_dropped_from_series_title() {
    let body = r#"{"results":{"bindings":[
        {"show":{"type":"uri","value":"http://www.wikidata.org/entity/Q23567"},
         "article":{"xml:lang":"de","type":"literal","value":"Lost (Fernsehserie)"}}]}}"#;
    let s = TestServer::start(move |_| Response::json(200, body));
    let loc = localizer(&s, "de").lookup(&ids()).unwrap().unwrap();
    assert_eq!(loc.title.as_deref(), Some("Lost"));
}

#[test]
fn uebersetzte_titel_gelten_nicht_als_ersatz() {
    let s = server(Arc::new(AtomicBool::new(false)));
    let svc = service(&s);
    let out = svc.series_from_tvmaze("210").unwrap();
    assert!(!out.title_fallback);
    let season = svc.season(&out.series, 1).unwrap();
    // „Rose“ heißt auf Deutsch genauso; nur Folge 4 fehlt bei Wikidata.
    assert_eq!(season.fallback_titles, [4]);
}

#[test]
fn ohne_wikidata_bleiben_englische_titel_markiert() {
    let s = server(Arc::new(AtomicBool::new(true)));
    let svc = service(&s);
    let out = svc.series_from_tvmaze("210").unwrap();
    assert!(out.title_fallback, "englischer TVmaze-Serientitel");
    let season = svc.season(&out.series, 1).unwrap();
    assert_eq!(season.fallback_titles, [1, 2, 3, 4]);
}
