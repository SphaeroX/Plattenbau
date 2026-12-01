mod common;

use plattenbau_core::settings::Settings;

#[test]
fn missing_file_gives_defaults() {
    let dir = common::scratch_dir("settings-missing");
    let s = Settings::load(&dir.join("settings.json")).unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(s.metadata_language, "de-DE");
    assert_eq!(s.fallback_language, "en-US");
    assert!(s.tmdb_api_key.is_empty());
}

#[test]
fn save_and_load_roundtrip() {
    let dir = common::scratch_dir("settings-roundtrip");
    let path = dir.join("sub/settings.json");
    let s = Settings {
        tmdb_api_key: "abc".into(),
        target_dir: "F:\\Archiv".into(),
        ..Default::default()
    };
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), s);
}

#[test]
fn bluray_legal_ack_roundtrips_without_touching_other_fields() {
    let dir = common::scratch_dir("settings-legal-ack");
    let path = dir.join("settings.json");
    let s = Settings {
        target_dir: "F:\\Archiv".into(),
        bluray_legal_ack: true,
        ..Default::default()
    };
    s.save(&path).unwrap();
    let loaded = Settings::load(&path).unwrap();
    assert!(loaded.bluray_legal_ack);
    assert_eq!(loaded.target_dir, "F:\\Archiv");
    assert_eq!(loaded, s);
}

#[test]
fn unknown_and_missing_fields_are_tolerated() {
    let dir = common::scratch_dir("settings-partial");
    let path = dir.join("settings.json");
    std::fs::write(&path, r#"{"tmdbApiKey":"k","somethingNew":1}"#).unwrap();
    let s = Settings::load(&path).unwrap();
    assert_eq!(s.tmdb_api_key, "k");
    assert_eq!(s.metadata_language, "de-DE");
}

#[test]
fn broken_file_is_an_error_not_a_silent_reset() {
    let dir = common::scratch_dir("settings-broken");
    let path = dir.join("settings.json");
    std::fs::write(&path, "{ kaputt").unwrap();
    let err = Settings::load(&path).unwrap_err();
    assert!(err.to_string().contains("Einstellungen"));
}

#[test]
fn environment_overrides_api_keys() {
    let s = Settings::default().with_env_overrides(|k| match k {
        "PLATTENBAU_TMDB_KEY" => Some("from-env".into()),
        _ => None,
    });
    assert_eq!(s.tmdb_api_key, "from-env");
    assert!(s.fanart_api_key.is_empty());
}

#[test]
fn debug_output_hides_api_keys() {
    let s = Settings {
        tmdb_api_key: "super-secret".into(),
        fanart_api_key: "also-secret".into(),
        ..Default::default()
    };
    let dbg = format!("{s:?}");
    assert!(!dbg.contains("super-secret"));
    assert!(!dbg.contains("also-secret"));
}
