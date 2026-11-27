mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::http::{Response, TestServer};
use plattenbau_core::metadata::{
    HttpClient, HttpConfig, MetadataError, check_fanart_key, check_tmdb_key,
};
use plattenbau_core::queue::{Job, JobItem, JobStatus};
use plattenbau_core::report::{drive_letter_of, report_text};
use plattenbau_core::settings::Settings;
use plattenbau_core::source::{Title, TitleInput};

#[test]
fn defaults_for_comfort_features_and_profile() {
    let s = Settings::default();
    assert!(s.notify);
    assert!(s.auto_eject);
    assert_eq!(s.flag_rules.min_secs, 120.0);
    assert!(s.default_profile.is_some(), "H.265 recommended by default");
    assert!(s.validate().is_empty());
}

#[test]
fn validation_reports_every_problem_in_german() {
    let mut s = Settings::default();
    s.naming.series_template = "{serie} {kaputt}".into();
    s.parallel_encodes = 9;
    s.tracks.audio_langs = vec!["deutsch".into()];
    s.flag_rules.min_secs = -1.0;
    let errors = s.validate();
    assert_eq!(errors.len(), 4, "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("Platzhalter")));
    assert!(errors.iter().any(|e| e.contains("Parallele")));
    assert!(errors.iter().any(|e| e.contains("Sprachcode")));
    assert!(errors.iter().any(|e| e.contains("Mindestdauer")));
}

#[test]
fn old_settings_files_get_the_new_defaults() {
    let d = common::scratch_dir("settings-migrate");
    let p = d.join("settings.json");
    std::fs::write(&p, r#"{"tmdbApiKey":"k","targetDir":"F:\\Archiv"}"#).unwrap();
    let s = Settings::load(&p).unwrap();
    assert_eq!(s.tmdb_api_key, "k");
    assert!(s.notify && s.auto_eject);
    assert_eq!(s.parallel_encodes, 1);
}

fn http() -> Arc<HttpClient> {
    Arc::new(HttpClient::new(HttpConfig {
        min_interval: Duration::ZERO,
        retry_base: Duration::from_millis(5),
        ..Default::default()
    }))
}

#[test]
fn api_key_checks() {
    let s = TestServer::start(|r| match (r.path.as_str(), r.param("api_key").as_deref()) {
        ("/3/configuration", Some("good")) => Response::json(200, "{}"),
        ("/fanart/v3/tv/78804", Some("good")) => Response::json(200, "{}"),
        _ => Response::json(401, "{}"),
    });
    let h = http();
    assert!(check_tmdb_key(&h, "good", &format!("{}/3", s.base)).is_ok());
    assert!(matches!(
        check_tmdb_key(&h, "bad", &format!("{}/3", s.base)),
        Err(MetadataError::InvalidApiKey(_))
    ));
    assert!(matches!(
        check_tmdb_key(&h, "", &format!("{}/3", s.base)),
        Err(MetadataError::NoApiKey(_))
    ));
    assert!(check_fanart_key(&h, "good", &format!("{}/fanart/v3", s.base)).is_ok());
    assert!(check_fanart_key(&h, "bad", &format!("{}/fanart/v3", s.base)).is_err());
}

fn job(id: u64, status: JobStatus, output: PathBuf) -> Job {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 2700.0;
    let mut j = Job::new(
        id,
        format!("Doctor Who · Disc {id}"),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output,
            episode: None,
        }],
        None,
        None,
    );
    j.status = status;
    j
}

#[test]
fn report_lists_files_with_size_duration_profile_and_warnings() {
    let d = common::scratch_dir("report");
    let f = d.join("S01E01 - Rose.mkv");
    std::fs::write(&f, vec![0u8; 2_500_000]).unwrap();
    let mut done = job(1, JobStatus::Done, f);
    done.warnings.push("Bild nicht geladen".into());
    let mut failed = job(2, JobStatus::Failed, d.join("x.mkv"));
    failed.error = Some("FFmpeg meldet einen Fehler: kaputt".into());
    let text = report_text(&[done, failed]);
    assert!(text.contains("Doctor Who · Disc 1"));
    assert!(text.contains("S01E01 - Rose.mkv"));
    assert!(text.contains("2,5 MB"), "{text}");
    assert!(text.contains("0:45:00"));
    assert!(text.contains("Verlustfrei"));
    assert!(text.contains("Bild nicht geladen"));
    assert!(text.contains("Fehler: FFmpeg meldet einen Fehler: kaputt"));
    assert!(text.contains("1 von 2 Jobs fertig"));
}

#[test]
fn drive_letter_is_derived_from_the_title_input() {
    let t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    assert_eq!(drive_letter_of(&t).as_deref(), Some("E:"));
    let f = Title::empty(
        1,
        TitleInput::File {
            path: PathBuf::from("C:\\x\\y.mkv"),
        },
    );
    assert_eq!(drive_letter_of(&f), None);
    let folder = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("C:\\DVDs\\X"),
            title: 1,
        },
    );
    assert_eq!(
        drive_letter_of(&folder),
        None,
        "a VIDEO_TS folder is not a drive"
    );
}
