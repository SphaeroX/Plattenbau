mod common;

use std::sync::Arc;
use std::time::Duration;

use common::http::{Response, TestServer};
use plattenbau_core::metadata::{
    HttpClient, HttpConfig, MediaKind, MetadataError, MetadataProvider, TmdbProvider,
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(common::repo_root().join("tests/fixtures/tmdb").join(name)).unwrap()
}

/// Routes like the real TMDB v3 API.
fn tmdb_server() -> TestServer {
    TestServer::start(|r| {
        let lang = r.param("language").unwrap_or_default();
        match r.path.as_str() {
            "/3/search/tv" => Response::json(200, fixture("search_tv.json")),
            "/3/search/movie" => Response::json(200, fixture("search_movie.json")),
            "/3/tv/57243" => Response::json(200, fixture("tv_57243_de.json")),
            "/3/tv/57243/season/1" if lang == "en-US" => {
                Response::json(200, fixture("tv_57243_s1_en.json"))
            }
            "/3/tv/57243/season/1" => Response::json(200, fixture("tv_57243_s1_de.json")),
            "/3/movie/999" => Response::json(200, fixture("movie_999_de.json")),
            _ => Response::not_found(),
        }
    })
}

fn http(cache: Option<std::path::PathBuf>) -> Arc<HttpClient> {
    Arc::new(HttpClient::new(HttpConfig {
        cache_dir: cache,
        ttl: Duration::from_secs(3600),
        min_interval: Duration::ZERO,
        retry_base: Duration::from_millis(10),
        timeout: Duration::from_secs(5),
    }))
}

fn provider(server: &TestServer, key: &str) -> TmdbProvider {
    TmdbProvider::new(http(None), key).with_base_url(format!("{}/3", server.base))
}

#[test]
fn search_returns_series_with_year_and_poster() {
    let s = tmdb_server();
    let hits = provider(&s, "k")
        .search("Doctor Who", Some(MediaKind::Series))
        .unwrap();
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0].id, "57243");
    assert_eq!(hits[0].year, Some(2005));
    assert_eq!(hits[1].year, Some(1963));
    assert_eq!(hits[2].year, None);
    assert_eq!(hits[0].kind, MediaKind::Series);
    let poster = hits[0].poster.as_ref().unwrap();
    assert!(poster.url.ends_with("/original/p2005.jpg"), "archive size");
    assert!(
        poster.preview_url.ends_with("/w342/p2005.jpg"),
        "GUI preview size"
    );
    assert!(hits[2].poster.is_none());
    let req = &s.requests()[0];
    assert_eq!(req.param("query").as_deref(), Some("Doctor Who"));
    assert_eq!(req.param("language").as_deref(), Some("de-DE"));
}

#[test]
fn search_without_kind_queries_series_and_movies() {
    let s = tmdb_server();
    let hits = provider(&s, "k").search("Doctor Who", None).unwrap();
    assert!(
        hits.iter()
            .any(|h| h.kind == MediaKind::Movie && h.title == "Beispielfilm")
    );
    assert!(hits.iter().any(|h| h.kind == MediaKind::Series));
}

#[test]
fn series_details_include_ids_genres_and_seasons() {
    let s = tmdb_server();
    let series = provider(&s, "k").series("57243").unwrap();
    assert_eq!(series.title, "Doctor Who");
    assert_eq!(series.year, Some(2005));
    assert_eq!(series.ids.tmdb.as_deref(), Some("57243"));
    assert_eq!(series.ids.imdb.as_deref(), Some("tt0436992"));
    assert_eq!(series.ids.tvdb.as_deref(), Some("78804"));
    assert_eq!(series.genres, vec!["Sci-Fi & Fantasy", "Drama"]);
    assert_eq!(series.studio.as_deref(), Some("BBC One"));
    assert_eq!(series.seasons.len(), 2);
    assert_eq!(series.seasons[1].episode_count, 3);
    assert!(series.fanart.is_some());
    assert!(
        s.requests()[0]
            .param("append_to_response")
            .unwrap()
            .contains("external_ids")
    );
}

#[test]
fn season_uses_german_and_falls_back_to_english_per_field() {
    let s = tmdb_server();
    let season = provider(&s, "k").season("57243", 1).unwrap();
    assert_eq!(season.episodes.len(), 3);
    let e1 = &season.episodes[0];
    assert_eq!((e1.season, e1.number), (1, 1));
    assert_eq!(e1.title, "Rose");
    assert_eq!(e1.overview, "Deutsche Beschreibung 1.");
    assert_eq!(e1.runtime_mins, Some(45));
    assert_eq!(e1.air_date.as_deref(), Some("2005-03-26"));
    let e2 = &season.episodes[1];
    assert_eq!(
        e2.title, "The End of the World",
        "empty German title → English"
    );
    assert_eq!(e2.overview, "English overview 2.");
    assert_eq!(
        season.episodes[2].runtime_mins,
        Some(45),
        "missing runtime → English value"
    );
    assert_eq!(season.overview, "English season text.");
}

#[test]
fn movie_details() {
    let s = tmdb_server();
    let m = provider(&s, "k").movie("999").unwrap();
    assert_eq!(m.title, "Beispielfilm");
    assert_eq!(m.original_title, "Example Movie");
    assert_eq!(m.year, Some(2010));
    assert_eq!(m.runtime_mins, Some(148));
    assert_eq!(m.ids.imdb.as_deref(), Some("tt0000999"));
}

#[test]
fn responses_are_cached_on_disk() {
    let s = tmdb_server();
    let dir = common::scratch_dir("tmdb-cache");
    let p = TmdbProvider::new(http(Some(dir.clone())), "secret-key")
        .with_base_url(format!("{}/3", s.base));
    p.series("57243").unwrap();
    p.series("57243").unwrap();
    assert_eq!(s.count("/3/tv/57243"), 1);
    // the API key must never end up in the cache files
    for f in std::fs::read_dir(&dir).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        assert!(!text.contains("secret-key"));
    }
}

#[test]
fn expired_cache_entries_are_refetched() {
    let s = tmdb_server();
    let dir = common::scratch_dir("tmdb-cache-ttl");
    let client = Arc::new(HttpClient::new(HttpConfig {
        cache_dir: Some(dir),
        ttl: Duration::ZERO,
        min_interval: Duration::ZERO,
        retry_base: Duration::from_millis(10),
        timeout: Duration::from_secs(5),
    }));
    let p = TmdbProvider::new(client, "k").with_base_url(format!("{}/3", s.base));
    p.series("57243").unwrap();
    p.series("57243").unwrap();
    assert_eq!(s.count("/3/tv/57243"), 2);
}

#[test]
fn missing_api_key_is_reported() {
    let s = tmdb_server();
    let err = provider(&s, "").series("57243").unwrap_err();
    assert!(matches!(err, MetadataError::NoApiKey(_)));
    assert!(err.to_string().contains("API-Schlüssel"));
    assert_eq!(s.requests().len(), 0);
}

#[test]
fn invalid_api_key_is_reported() {
    let s = TestServer::start(|_| {
        Response::json(
            401,
            r#"{"status_code":7,"status_message":"Invalid API key"}"#,
        )
    });
    let err = provider(&s, "wrong").series("57243").unwrap_err();
    assert!(matches!(err, MetadataError::InvalidApiKey(_)), "{err:?}");
    assert!(err.to_string().contains("ungültig"));
}

#[test]
fn not_found_is_reported() {
    let s = tmdb_server();
    let err = provider(&s, "k").series("1").unwrap_err();
    assert!(matches!(err, MetadataError::NotFound(_)));
}

#[test]
fn rate_limit_is_retried() {
    let s = TestServer::start(|r| {
        if r.nth == 0 {
            Response {
                status: 429,
                body: "{}".into(),
                headers: vec![("Retry-After".into(), "0".into())],
            }
        } else {
            Response::json(200, fixture("tv_57243_de.json"))
        }
    });
    let series = provider(&s, "k").series("57243").unwrap();
    assert_eq!(series.title, "Doctor Who");
    assert_eq!(s.count("/3/tv/57243"), 2);
}

#[test]
fn network_errors_are_reported() {
    // Nothing listens on this port.
    let p = TmdbProvider::new(http(None), "k").with_base_url("http://127.0.0.1:9/3");
    let err = p.series("57243").unwrap_err();
    assert!(matches!(err, MetadataError::Network(_)), "{err:?}");
}

#[test]
fn v4_tokens_are_sent_as_bearer_and_v3_keys_as_parameter() {
    let s = tmdb_server();
    provider(&s, "abc123").series("57243").unwrap();
    let token = format!("eyJ{}", "x".repeat(60));
    provider(&s, &token).season("57243", 1).unwrap();
    let reqs = s.requests();
    assert_eq!(reqs[0].param("api_key").as_deref(), Some("abc123"));
    assert!(reqs[0].header("Authorization").is_none());
    let bearer = reqs.iter().find(|r| r.path.contains("season")).unwrap();
    assert_eq!(
        bearer.header("Authorization"),
        Some(format!("Bearer {token}").as_str())
    );
    assert!(bearer.param("api_key").is_none());
}

#[test]
fn platzhaltertitel_kommen_aus_der_ersatzsprache_und_werden_gemeldet() {
    let s = tmdb_server();
    let (season, fallback) = provider(&s, "k").localized_season("57243", 1).unwrap();
    let titles: Vec<&str> = season.episodes.iter().map(|e| e.title.as_str()).collect();
    // „Episode 3“ ist TMDBs Platzhalter für eine fehlende Übersetzung.
    assert_eq!(titles, ["Rose", "The End of the World", "The Unquiet Dead"]);
    assert_eq!(fallback, [2, 3]);
}

#[test]
fn platzhalter_werden_in_mehreren_sprachen_erkannt() {
    use plattenbau_core::metadata::is_placeholder_title;
    for t in [
        "Episode 3",
        "Folge 12",
        "Épisode 4",
        "Episodio 7",
        "episode 1",
    ] {
        assert!(is_placeholder_title(t), "{t}");
    }
    for t in ["Rose", "Episode", "Folge 3: Der Anfang", "3", "Episode III"] {
        assert!(!is_placeholder_title(t), "{t}");
    }
}
