mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::matching::{Assignment, ExtraKind, PlanItem};
use plattenbau_core::metadata::Episode;
use plattenbau_core::naming::{
    Collision, MediaRef, NamingConfig, item_path, render_template, resolve_collision,
    sanitize_file_name, validate_template,
};

fn ep(season: u32, n: u32, title: &str) -> Episode {
    Episode {
        season,
        number: n,
        title: title.into(),
        overview: String::new(),
        air_date: None,
        runtime_mins: Some(45),
        still: None,
        source: "tmdb".into(),
    }
}

fn item(a: Assignment) -> PlanItem {
    PlanItem {
        title_number: 1,
        part: None,
        range: None,
        duration_secs: 1.0,
        assignment: a,
        confidence: 1.0,
        deviation_secs: None,
    }
}

fn dw() -> MediaRef {
    MediaRef::Series {
        title: "Doctor Who".into(),
        year: Some(2005),
    }
}

fn rel(p: &Path, root: &Path) -> String {
    p.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn acceptance_example_rose() {
    let root = PathBuf::from("F:\\Archiv");
    let eps = vec![ep(1, 1, "Rose")];
    let p = item_path(
        &root,
        &NamingConfig::default(),
        &dw(),
        &item(Assignment::Episodes {
            season: 1,
            numbers: vec![1],
        }),
        &eps,
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&p, &root),
        "Serien/Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv"
    );
}

#[test]
fn double_episode_special_movie_and_extras() {
    let root = PathBuf::from("R:\\");
    let cfg = NamingConfig::default();
    let eps = vec![
        ep(1, 4, "Aliens of London"),
        ep(1, 5, "World War Three"),
        ep(0, 1, "The Christmas Invasion"),
    ];
    let double = item_path(
        &root,
        &cfg,
        &dw(),
        &item(Assignment::Episodes {
            season: 1,
            numbers: vec![4, 5],
        }),
        &eps,
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&double, &root),
        "Serien/Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E04-E05 - Aliens of London & World War Three.mkv"
    );
    let special = item_path(
        &root,
        &cfg,
        &dw(),
        &item(Assignment::Episodes {
            season: 0,
            numbers: vec![1],
        }),
        &eps,
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&special, &root),
        "Serien/Doctor Who (2005)/Season 00/Doctor Who (2005) - S00E01 - The Christmas Invasion.mkv"
    );
    let extra = item_path(
        &root,
        &cfg,
        &dw(),
        &item(Assignment::Extra {
            extra: ExtraKind::BehindTheScenes,
            name: "Making of".into(),
        }),
        &eps,
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&extra, &root),
        "Serien/Doctor Who (2005)/behind the scenes/Making of.mkv"
    );
    let movie = MediaRef::Movie {
        title: "Beispielfilm".into(),
        year: Some(2010),
    };
    let m = item_path(&root, &cfg, &movie, &item(Assignment::Movie), &[], "mp4").unwrap();
    assert_eq!(
        rel(&m, &root),
        "Filme/Beispielfilm (2010)/Beispielfilm (2010).mp4"
    );
    let trailer = item_path(
        &root,
        &cfg,
        &movie,
        &item(Assignment::Extra {
            extra: ExtraKind::Trailer,
            name: "Trailer 1".into(),
        }),
        &[],
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&trailer, &root),
        "Filme/Beispielfilm (2010)/trailers/Trailer 1.mkv"
    );
    assert!(item_path(&root, &cfg, &movie, &item(Assignment::Ignore), &[], "mkv").is_none());
}

#[test]
fn missing_year_and_missing_episode_title_are_handled() {
    let root = PathBuf::from("R:\\");
    let show = MediaRef::Series {
        title: "Sherlock".into(),
        year: None,
    };
    let p = item_path(
        &root,
        &NamingConfig::default(),
        &show,
        &item(Assignment::Episodes {
            season: 2,
            numbers: vec![3],
        }),
        &[],
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&p, &root),
        "Serien/Sherlock/Season 02/Sherlock - S02E03.mkv"
    );
}

#[test]
fn special_characters_become_windows_safe() {
    assert_eq!(
        sanitize_file_name("Doctor Who: The Day of the Doctor"),
        "Doctor Who - The Day of the Doctor"
    );
    assert_eq!(
        sanitize_file_name("What? Why*Not/Now\\ <Ok> \"x\" |y|"),
        "What Why Not-Now- Ok x y"
    );
    assert_eq!(sanitize_file_name("Ende..."), "Ende");
    assert_eq!(sanitize_file_name("Grüße – Straße"), "Grüße – Straße");
    assert_eq!(sanitize_file_name("CON"), "CON_");
    assert_eq!(sanitize_file_name("nul.txt"), "nul_.txt");
    assert_eq!(sanitize_file_name("   "), "_");
}

#[test]
fn no_generated_name_contains_invalid_characters() {
    for c in 0u8..128 {
        let s = format!("A{}B", c as char);
        let out = sanitize_file_name(&s);
        assert!(
            !out.chars()
                .any(|ch| "<>:\"/\\|?*".contains(ch) || ch.is_control()),
            "{c}: {out:?}"
        );
    }
}

#[test]
fn overlong_paths_are_shortened() {
    let root = PathBuf::from("F:\\Archiv");
    let long = "Sehr langer Episodentitel ".repeat(20);
    let eps = vec![ep(1, 1, &long)];
    let p = item_path(
        &root,
        &NamingConfig::default(),
        &dw(),
        &item(Assignment::Episodes {
            season: 1,
            numbers: vec![1],
        }),
        &eps,
        "mkv",
    )
    .unwrap();
    assert!(
        p.to_string_lossy().chars().count() <= 240,
        "{}",
        p.display()
    );
    assert!(p.to_string_lossy().ends_with(".mkv"));
}

#[test]
fn templates_are_configurable_and_validated() {
    let cfg = NamingConfig {
        series_template: "{serie} S{staffel:02}E{episode:02} {titel}".into(),
        series_dir: "TV".into(),
        ..Default::default()
    };
    let root = PathBuf::from("R:\\");
    let p = item_path(
        &root,
        &cfg,
        &dw(),
        &item(Assignment::Episodes {
            season: 1,
            numbers: vec![1],
        }),
        &[ep(1, 1, "Rose")],
        "mkv",
    )
    .unwrap();
    assert_eq!(
        rel(&p, &root),
        "TV/Doctor Who (2005)/Season 01/Doctor Who S01E01 Rose.mkv"
    );
    assert_eq!(
        render_template("{serie} ({jahr})", "Doctor Who", None, 1, &[1], ""),
        "Doctor Who"
    );
    assert!(validate_template("{serie} {unbekannt}").is_err());
    assert!(validate_template("{serie} - S{staffel:02}E{episode:02}").is_ok());
    assert!(validate_template("").is_err());
}

#[test]
fn collisions_are_detected_and_resolved() {
    let d = common::scratch_dir("collision");
    let f = d.join("a.mkv");
    std::fs::write(&f, b"x").unwrap();
    std::fs::write(d.join("a (2).mkv"), b"x").unwrap();
    assert_eq!(resolve_collision(&f, Collision::Skip), None);
    assert_eq!(resolve_collision(&f, Collision::Overwrite), Some(f.clone()));
    assert_eq!(
        resolve_collision(&f, Collision::Rename),
        Some(d.join("a (3).mkv"))
    );
    let free = d.join("b.mkv");
    assert_eq!(
        resolve_collision(&free, Collision::Skip),
        Some(free.clone())
    );
}
