//! Reuse an existing series/movie folder in the archive instead of creating
//! a second one (e.g. "Two and a Half Men (2003)" vs. "... (2004)").
mod common;

use std::fs;

use plattenbau_core::matching::{Assignment, PlanItem};
use plattenbau_core::metadata::ExternalIds;
use plattenbau_core::naming::{
    MediaRef, NamingConfig, find_media_folder, item_path_in, resolve_media_folder,
};

fn series(title: &str, year: Option<i32>) -> MediaRef {
    MediaRef::Series {
        title: title.into(),
        year,
    }
}

fn ids(tvmaze: &str) -> ExternalIds {
    ExternalIds {
        tvmaze: Some(tvmaze.into()),
        ..Default::default()
    }
}

fn show(root: &std::path::Path, folder: &str, nfo_ids: &str) {
    let d = root.join("Serien").join(folder);
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("tvshow.nfo"),
        format!("<tvshow><title>x</title>{nfo_ids}</tvshow>"),
    )
    .unwrap();
}

#[test]
fn findet_ordner_ueber_die_id_im_nfo() {
    let root = common::scratch_dir("mf-id");
    show(
        &root,
        "Two and a Half Men (2003)",
        r#"<uniqueid type="tvmaze">130</uniqueid>"#,
    );
    show(
        &root,
        "Andere Serie (2003)",
        r#"<uniqueid type="tvmaze">7</uniqueid>"#,
    );
    let cfg = NamingConfig::default();
    let found = find_media_folder(
        &root,
        &cfg,
        &series("Mein cooler Onkel Charlie", Some(2004)),
        &ids("130"),
    );
    assert_eq!(
        found,
        Some(root.join("Serien").join("Two and a Half Men (2003)"))
    );
}

#[test]
fn findet_ordner_mit_anderem_jahr_ueber_den_namen() {
    let root = common::scratch_dir("mf-name");
    fs::create_dir_all(root.join("Serien").join("Two and a Half Men (2003)")).unwrap();
    let cfg = NamingConfig::default();
    let found = find_media_folder(
        &root,
        &cfg,
        &series("Two and a Half Men", Some(2004)),
        &ExternalIds::default(),
    );
    assert_eq!(
        found,
        Some(root.join("Serien").join("Two and a Half Men (2003)"))
    );
}

#[test]
fn andere_id_schlaegt_gleichen_namen() {
    // Remakes share a name: an NFO with another ID is a different show.
    let root = common::scratch_dir("mf-remake");
    show(
        &root,
        "Doctor Who (1963)",
        r#"<uniqueid type="tvmaze">766</uniqueid>"#,
    );
    let cfg = NamingConfig::default();
    let found = find_media_folder(&root, &cfg, &series("Doctor Who", Some(2005)), &ids("210"));
    assert_eq!(found, None);
}

#[test]
fn ohne_treffer_kein_ordner() {
    let root = common::scratch_dir("mf-none");
    let cfg = NamingConfig::default();
    assert_eq!(
        find_media_folder(&root, &cfg, &series("Lost", Some(2004)), &ids("123")),
        None
    );
}

#[test]
fn eigener_ordner_hat_vorrang() {
    let root = common::scratch_dir("mf-override");
    show(
        &root,
        "Lost (2004)",
        r#"<uniqueid type="tvmaze">123</uniqueid>"#,
    );
    let cfg = NamingConfig::default();
    let media = series("Lost", Some(2004));
    // Name only: below the series folder of the archive.
    assert_eq!(
        resolve_media_folder(&root, &cfg, &media, Some("LOST Komplett")),
        root.join("Serien").join("LOST Komplett")
    );
    // Absolute path: as given.
    let abs = root.join("woanders").join("Lost");
    assert_eq!(
        resolve_media_folder(&root, &cfg, &media, Some(abs.to_str().unwrap())),
        abs
    );
    // None or blank: default naming.
    assert_eq!(
        resolve_media_folder(&root, &cfg, &media, Some("  ")),
        root.join("Serien").join("Lost (2004)")
    );
}

#[test]
fn dateien_landen_im_gewaehlten_ordner() {
    let dir = std::path::PathBuf::from(r"F:\Archiv\Serien\Two and a Half Men (2003)");
    let item = PlanItem {
        title_number: 1,
        part: None,
        range: None,
        duration_secs: 1.0,
        assignment: Assignment::Episodes {
            season: 2,
            numbers: vec![1],
        },
        confidence: 1.0,
        deviation_secs: None,
    };
    let p = item_path_in(
        &dir,
        &NamingConfig::default(),
        &series("Two and a Half Men", Some(2004)),
        &item,
        &[],
        "mkv",
    )
    .unwrap();
    assert!(p.starts_with(dir.join("Season 02")), "{p:?}");
}

#[test]
fn jahr_im_ordnernamen_ist_abschaltbar() {
    let root = std::path::PathBuf::from("R:\\");
    let cfg = NamingConfig {
        folder_year: false,
        ..Default::default()
    };
    let media = series("Lost", Some(2004));
    assert_eq!(
        resolve_media_folder(&root, &cfg, &media, None),
        root.join("Serien").join("Lost")
    );
    assert!(
        NamingConfig::default().folder_year,
        "Standard bleibt mit Jahr"
    );
    // Older settings files without the field keep the year.
    let old: NamingConfig = serde_json::from_str(r#"{"seriesDir":"Serien"}"#).unwrap();
    assert!(old.folder_year);
}
