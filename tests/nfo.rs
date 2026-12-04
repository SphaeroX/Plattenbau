mod common;

use common::http::{Response, TestServer};
use plattenbau_core::metadata::{
    Episode, ExternalIds, HttpClient, HttpConfig, ImageKind, ImageRef, Movie, Season, Series,
};
use plattenbau_core::nfo::{
    ArchiveItem, MetadataInput, SidecarOptions, episode_nfo, movie_nfo, tvshow_nfo,
    write_archive_metadata, write_archive_metadata_with, xml_escape,
};
use plattenbau_core::process::SystemRunner;

fn img(base: &str, name: &str, kind: ImageKind) -> ImageRef {
    ImageRef {
        url: format!("{base}/img/{name}"),
        preview_url: format!("{base}/img/{name}"),
        kind,
        lang: None,
        source: "tmdb".into(),
    }
}

fn ep(n: u32, title: &str, still: Option<ImageRef>) -> Episode {
    Episode {
        season: 1,
        number: n,
        title: title.into(),
        overview: format!("Plot {n} <b>&</b> mehr"),
        air_date: Some("2005-03-26".into()),
        runtime_mins: Some(45),
        still,
        source: "tmdb".into(),
    }
}

fn series(base: &str) -> Series {
    Series {
        ids: ExternalIds {
            tmdb: Some("57243".into()),
            imdb: Some("tt0436992".into()),
            tvdb: Some("78804".into()),
            tvmaze: Some("210".into()),
        },
        title: "Doctor Who".into(),
        original_title: "Doctor Who".into(),
        year: Some(2005),
        first_air_date: Some("2005-03-26".into()),
        overview: "Zeitreisen & Abenteuer".into(),
        genres: vec!["Drama".into(), "Sci-Fi & Fantasy".into()],
        studio: Some("BBC One".into()),
        poster: Some(img(base, "poster.jpg", ImageKind::Poster)),
        fanart: Some(img(base, "fanart.jpg", ImageKind::Fanart)),
        extra_images: vec![
            img(base, "logo.png", ImageKind::Logo),
            img(base, "banner.jpg", ImageKind::Banner),
        ],
        seasons: vec![],
    }
}

fn parse(xml: &str) -> roxmltree::Document<'_> {
    roxmltree::Document::parse(xml).unwrap_or_else(|e| panic!("invalid XML: {e}\n{xml}"))
}

fn text<'a>(doc: &'a roxmltree::Document, tag: &str) -> Option<&'a str> {
    doc.descendants()
        .find(|n| n.has_tag_name(tag))
        .and_then(|n| n.text())
}

#[test]
fn escapes_xml_special_characters() {
    assert_eq!(
        xml_escape("a < b & \"c\" > 'd'"),
        "a &lt; b &amp; &quot;c&quot; &gt; &apos;d&apos;"
    );
}

#[test]
fn tvshow_nfo_contains_ids_genres_and_plot() {
    let xml = tvshow_nfo(&series("http://x"));
    let doc = parse(&xml);
    assert_eq!(doc.root_element().tag_name().name(), "tvshow");
    assert_eq!(text(&doc, "title"), Some("Doctor Who"));
    assert_eq!(text(&doc, "plot"), Some("Zeitreisen & Abenteuer"));
    assert_eq!(text(&doc, "year"), Some("2005"));
    assert_eq!(text(&doc, "studio"), Some("BBC One"));
    let genres: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("genre"))
        .filter_map(|n| n.text())
        .collect();
    assert_eq!(genres, vec!["Drama", "Sci-Fi & Fantasy"]);
    let tmdb = doc
        .descendants()
        .find(|n| n.has_tag_name("uniqueid") && n.attribute("type") == Some("tmdb"))
        .unwrap();
    assert_eq!(tmdb.text(), Some("57243"));
    assert_eq!(tmdb.attribute("default"), Some("true"));
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\""));
}

#[test]
fn episode_nfo_and_double_episodes() {
    let eps = vec![
        ep(4, "Aliens of London", None),
        ep(5, "World War Three", None),
    ];
    let one = episode_nfo("Doctor Who", &eps[..1]);
    let doc = parse(&one);
    assert_eq!(doc.root_element().tag_name().name(), "episodedetails");
    assert_eq!(text(&doc, "season"), Some("1"));
    assert_eq!(text(&doc, "episode"), Some("4"));
    assert_eq!(text(&doc, "aired"), Some("2005-03-26"));
    assert_eq!(text(&doc, "runtime"), Some("45"));
    assert_eq!(text(&doc, "plot"), Some("Plot 4 <b>&</b> mehr"));
    // Kodi convention: multi-episode files hold several <episodedetails> blocks.
    let two = episode_nfo("Doctor Who", &eps);
    assert_eq!(two.matches("<episodedetails>").count(), 2);
}

#[test]
fn movie_nfo_has_titles_runtime_and_date() {
    let m = Movie {
        ids: ExternalIds {
            tmdb: Some("999".into()),
            imdb: Some("tt0000999".into()),
            ..Default::default()
        },
        title: "Beispielfilm".into(),
        original_title: "Example Movie".into(),
        year: Some(2010),
        release_date: Some("2010-07-15".into()),
        overview: "Ein Film.".into(),
        runtime_mins: Some(148),
        genres: vec!["Action".into()],
        studio: Some("Studio X".into()),
        poster: None,
        fanart: None,
        extra_images: vec![],
    };
    let doc_s = movie_nfo(&m);
    let doc = parse(&doc_s);
    assert_eq!(doc.root_element().tag_name().name(), "movie");
    assert_eq!(text(&doc, "originaltitle"), Some("Example Movie"));
    assert_eq!(text(&doc, "runtime"), Some("148"));
    assert_eq!(text(&doc, "premiered"), Some("2010-07-15"));
}

#[test]
fn writes_nfo_images_and_fallback_thumbnail_next_to_the_video() {
    let server = TestServer::start(|r| {
        if r.path.starts_with("/img/") {
            Response::json(200, format!("BYTES:{}", r.path))
        } else {
            Response::not_found()
        }
    });
    let base = server.base.clone();
    let root = common::scratch_dir("archive-meta");
    let show_dir = root.join("Serien/Doctor Who (2005)");
    let season_dir = show_dir.join("Season 01");
    std::fs::create_dir_all(&season_dir).unwrap();
    let v1 = season_dir.join("Doctor Who (2005) - S01E01 - Rose.mkv");
    let v2 = season_dir.join("Doctor Who (2005) - S01E02 - The End of the World.mkv");
    let fixture = common::generate_video(&common::VideoSpec::default());
    std::fs::copy(&fixture, &v1).unwrap();
    std::fs::copy(&fixture, &v2).unwrap();

    let s = series(&base);
    let season = Season {
        number: 1,
        name: "Staffel 1".into(),
        overview: String::new(),
        poster: Some(img(&base, "s1.jpg", ImageKind::SeasonPoster)),
        episodes: vec![
            ep(1, "Rose", Some(img(&base, "e1.jpg", ImageKind::Still))),
            ep(2, "The End of the World", None),
        ],
    };
    let http = HttpClient::new(HttpConfig {
        min_interval: std::time::Duration::ZERO,
        ..Default::default()
    });
    let input = MetadataInput::Series {
        series: s,
        season: Some(season),
    };
    let items = vec![
        ArchiveItem {
            video: v1.clone(),
            season: 1,
            episodes: vec![1],
        },
        ArchiveItem {
            video: v2.clone(),
            season: 1,
            episodes: vec![2],
        },
    ];
    let warnings = write_archive_metadata(
        &http,
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &input,
        &items,
    );
    assert!(warnings.is_empty(), "{warnings:?}");

    for f in [
        "tvshow.nfo",
        "poster.jpg",
        "fanart.jpg",
        "logo.png",
        "banner.jpg",
        "season01-poster.jpg",
    ] {
        assert!(show_dir.join(f).is_file(), "missing {f}");
    }
    assert!(
        season_dir
            .join("Doctor Who (2005) - S01E01 - Rose.nfo")
            .is_file()
    );
    let thumb1 = season_dir.join("Doctor Who (2005) - S01E01 - Rose-thumb.jpg");
    assert_eq!(
        std::fs::read_to_string(&thumb1).unwrap(),
        "BYTES:/img/e1.jpg"
    );
    // Episode 2 has no still → frame grabbed from the video by FFmpeg (JPEG magic bytes).
    let thumb2 = std::fs::read(
        season_dir.join("Doctor Who (2005) - S01E02 - The End of the World-thumb.jpg"),
    )
    .unwrap();
    assert_eq!(&thumb2[..2], &[0xFF, 0xD8]);

    // Second run: existing images are not downloaded again.
    let before = server.requests().len();
    let again = write_archive_metadata(
        &http,
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &input,
        &items,
    );
    assert!(again.is_empty());
    assert_eq!(server.requests().len(), before);
}

#[test]
fn failed_downloads_only_warn() {
    let server = TestServer::start(|_| Response::not_found());
    let root = common::scratch_dir("archive-meta-fail");
    let dir = root.join("Serien/Doctor Who (2005)/Season 01");
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("x.mkv");
    std::fs::write(&video, b"not a video").unwrap();
    let http = HttpClient::new(HttpConfig {
        min_interval: std::time::Duration::ZERO,
        ..Default::default()
    });
    let input = MetadataInput::Series {
        series: series(&server.base),
        season: None,
    };
    let items = vec![ArchiveItem {
        video,
        season: 1,
        episodes: vec![1],
    }];
    let warnings = write_archive_metadata(
        &http,
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &input,
        &items,
    );
    assert!(!warnings.is_empty());
    assert!(
        root.join("Serien/Doctor Who (2005)/tvshow.nfo").is_file(),
        "NFO is still written"
    );
}

#[test]
fn episode_nfo_and_thumbnail_can_be_switched_off() {
    let server = TestServer::start(|r| {
        if r.path.starts_with("/img/") {
            Response::json(200, format!("BYTES:{}", r.path))
        } else {
            Response::not_found()
        }
    });
    let base = server.base.clone();
    let root = common::scratch_dir("archive-meta-sidecars-off");
    let show_dir = root.join("Serien/Doctor Who (2005)");
    let season_dir = show_dir.join("Season 01");
    std::fs::create_dir_all(&season_dir).unwrap();
    let video = season_dir.join("Doctor Who (2005) - S01E01 - Rose.mkv");
    std::fs::write(&video, b"not a video").unwrap();
    let http = HttpClient::new(HttpConfig {
        min_interval: std::time::Duration::ZERO,
        ..Default::default()
    });
    let input = MetadataInput::Series {
        series: series(&base),
        season: Some(Season {
            number: 1,
            name: "Staffel 1".into(),
            overview: String::new(),
            poster: None,
            episodes: vec![ep(1, "Rose", Some(img(&base, "e1.jpg", ImageKind::Still)))],
        }),
    };
    let items = vec![ArchiveItem {
        video,
        season: 1,
        episodes: vec![1],
    }];
    let off = SidecarOptions {
        episode_nfo: false,
        episode_thumbs: false,
    };
    let warnings = write_archive_metadata_with(
        &http,
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &input,
        &items,
        &off,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let names: Vec<String> = std::fs::read_dir(&season_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["Doctor Who (2005) - S01E01 - Rose.mkv"]);
    // The series folder keeps its NFO: it identifies the folder for later discs.
    assert!(show_dir.join("tvshow.nfo").is_file());
    assert!(show_dir.join("poster.jpg").is_file());
    assert!(
        !server.requests().iter().any(|r| r.path.ends_with("e1.jpg")),
        "no still downloaded"
    );
}

#[test]
fn only_the_thumbnail_switched_off_keeps_the_episode_nfo() {
    let server = TestServer::start(|_| Response::not_found());
    let root = common::scratch_dir("archive-meta-thumb-off");
    let dir = root.join("Serien/Doctor Who (2005)/Season 01");
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("x.mkv");
    std::fs::write(&video, b"not a video").unwrap();
    let http = HttpClient::new(HttpConfig {
        min_interval: std::time::Duration::ZERO,
        ..Default::default()
    });
    let input = MetadataInput::Series {
        series: series(&server.base),
        season: None,
    };
    let items = vec![ArchiveItem {
        video,
        season: 1,
        episodes: vec![1],
    }];
    let opts = SidecarOptions {
        episode_nfo: true,
        episode_thumbs: false,
    };
    let warnings = write_archive_metadata_with(
        &http,
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &input,
        &items,
        &opts,
    );
    assert!(dir.join("x.nfo").is_file());
    assert!(!dir.join("x-thumb.jpg").exists());
    assert!(
        !warnings.iter().any(|w| w.contains("Vorschaubild")),
        "{warnings:?}"
    );
}

#[test]
fn sidecars_are_written_by_default() {
    let d = SidecarOptions::default();
    assert!(d.episode_nfo && d.episode_thumbs);
}
