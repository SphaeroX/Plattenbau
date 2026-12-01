mod common;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use common::http::{Response, TestServer};
use plattenbau_core::bluray::setup::{
    KeydbUpdate, SetupError, SetupPaths, download_keydb, install_keydb, is_stale, keydb_text,
};
use plattenbau_core::metadata::{HttpClient, HttpConfig};

const DISC: &str = "0123456789abcdef0123456789abcdef01234567";

fn line(title: &str) -> String {
    format!("{DISC} = {title} | V | 00112233445566778899aabbccddeeff\n")
}

fn paths(name: &str) -> SetupPaths {
    let d = common::scratch_dir(name);
    SetupPaths::new(d.join("appdata"), Some(d.join("programdata")), None)
}

fn client() -> HttpClient {
    HttpClient::new(HttpConfig {
        cache_dir: None,
        min_interval: Duration::ZERO,
        retry_base: Duration::from_millis(1),
        timeout: Duration::from_secs(5),
        ..Default::default()
    })
}

fn zip_with(entries: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in entries {
        w.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(content.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn override_path_wins_over_appdata_and_programdata() {
    let d = common::scratch_dir("setup-paths");
    let appdata = d.join("appdata");
    let programdata = d.join("programdata");
    let override_path = d.join("eigene.cfg");
    fs::create_dir_all(appdata.join("aacs")).unwrap();
    fs::create_dir_all(programdata.join("aacs")).unwrap();
    fs::write(appdata.join("aacs/KEYDB.cfg"), b"x").unwrap();
    fs::write(&override_path, b"x").unwrap();

    let p = SetupPaths::new(
        appdata.clone(),
        Some(programdata.clone()),
        Some(override_path.clone()),
    );
    assert_eq!(p.keydb_path(), Some(override_path));
    let p = SetupPaths::new(appdata.clone(), Some(programdata), None);
    assert_eq!(p.keydb_path(), Some(appdata.join("aacs/KEYDB.cfg")));
}

#[test]
fn ensure_dirs_creates_aacs_and_bdplus_folders() {
    let p = paths("setup-dirs");
    p.ensure_dirs().unwrap();
    assert!(p.aacs_dir().is_dir());
    assert!(p.vm_dir().is_dir());
    assert!(p.convtab_dir().is_dir());
    p.ensure_dirs().unwrap();
}

#[test]
fn install_is_atomic_and_keeps_a_backup() {
    let d = common::scratch_dir("setup-install");
    let p = d.join("KEYDB.cfg");
    fs::write(&p, line("Alt")).unwrap();
    let entries = install_keydb(line("Neu").as_bytes(), &p).unwrap();
    assert_eq!(entries, 1);
    assert!(fs::read_to_string(&p).unwrap().contains("Neu"));
    let bak = PathBuf::from(format!("{}.bak", p.display()));
    assert!(fs::read_to_string(&bak).unwrap().contains("Alt"));
}

#[test]
fn invalid_install_keeps_the_old_file() {
    let d = common::scratch_dir("setup-install-bad");
    let p = d.join("KEYDB.cfg");
    fs::write(&p, line("Alt")).unwrap();
    let err = install_keydb(b"<html>Fehler</html>", &p).unwrap_err();
    assert!(matches!(err, SetupError::Format(_)), "{err:?}");
    assert!(fs::read_to_string(&p).unwrap().contains("Alt"));
    assert!(!PathBuf::from(format!("{}.part", p.display())).exists());
}

#[test]
fn too_large_payload_is_rejected() {
    let d = common::scratch_dir("setup-install-big");
    let p = d.join("KEYDB.cfg");
    let too_big = vec![b';'; plattenbau_core::bluray::setup::MAX_KEYDB_BYTES + 1];
    assert!(matches!(
        install_keydb(&too_big, &p).unwrap_err(),
        SetupError::TooLarge
    ));
}

#[test]
fn zip_payload_is_unpacked() {
    let zip = zip_with(&[("keydb_eng.zip/KEYDB.cfg", &line("Zip"))]);
    let text = keydb_text(&zip).unwrap();
    assert!(String::from_utf8_lossy(&text).contains("Zip"));
}

#[test]
fn zip_without_keydb_is_rejected() {
    let zip = zip_with(&[("readme.txt", "hallo")]);
    assert!(matches!(
        keydb_text(&zip).unwrap_err(),
        SetupError::Format(_)
    ));
}

#[test]
fn plain_text_payload_is_accepted() {
    let text = keydb_text(line("Flach").as_bytes()).unwrap();
    assert!(String::from_utf8_lossy(&text).contains("Flach"));
}

#[test]
fn html_error_page_is_rejected() {
    assert!(keydb_text(b"<!DOCTYPE html><html>503</html>").is_err());
}

#[test]
fn is_stale_compares_age() {
    let now = SystemTime::now();
    assert!(!is_stale(now, now, 14));
    let old = now - Duration::from_secs(15 * 24 * 3600);
    assert!(is_stale(old, now, 14));
    assert!(is_stale(old, now, 0), "0 days always refreshes");
}

#[test]
fn fresh_file_skips_the_download() {
    let p = paths("setup-fresh");
    p.ensure_dirs().unwrap();
    let keydb = p.target_keydb_path();
    fs::write(&keydb, line("Alt")).unwrap();
    let server = TestServer::start(|_| Response::json(500, "kaputt"));
    let status = download_keydb(&client(), &server.base, 14, &keydb);
    assert!(matches!(status, KeydbUpdate::Fresh { .. }), "{status:?}");
    assert_eq!(server.requests().len(), 0);
}

#[test]
fn download_installs_and_reports_entries() {
    let p = paths("setup-download");
    p.ensure_dirs().unwrap();
    let keydb = p.target_keydb_path();
    fs::write(&keydb, line("Alt")).unwrap();
    let body = zip_with(&[("KEYDB.cfg", &line("Neu"))]);
    let server = TestServer::start(move |_| Response::bytes(200, body.clone()));
    let status = download_keydb(&client(), &server.base, 0, &keydb);
    assert!(
        matches!(status, KeydbUpdate::Updated { entries: 1 }),
        "{status:?}"
    );
    assert!(fs::read_to_string(&keydb).unwrap().contains("Neu"));
}

#[test]
fn offline_download_reports_and_keeps_the_old_file() {
    let p = paths("setup-offline");
    p.ensure_dirs().unwrap();
    let keydb = p.target_keydb_path();
    fs::write(&keydb, line("Alt")).unwrap();
    let status = download_keydb(&client(), "http://127.0.0.1:9/nope", 0, &keydb);
    assert!(matches!(status, KeydbUpdate::Failed(_)), "{status:?}");
    assert!(fs::read_to_string(&keydb).unwrap().contains("Alt"));
}

#[test]
fn download_failure_keeps_the_old_file() {
    let p = paths("setup-download-fail");
    p.ensure_dirs().unwrap();
    let keydb = p.target_keydb_path();
    fs::write(&keydb, line("Alt")).unwrap();
    let server = TestServer::start(|_| {
        let mut r = Response::json(503, "überlastet");
        r.headers.push(("Retry-After".into(), "0".into()));
        r
    });
    let status = download_keydb(&client(), &server.base, 0, &keydb);
    let KeydbUpdate::Failed(msg) = status else {
        panic!("{status:?}");
    };
    assert!(msg.contains("503"), "{msg}");
    assert!(fs::read_to_string(&keydb).unwrap().contains("Alt"));
}

/// The community database is tens of MiB from a slow host; the short timeout
/// for metadata requests must not apply to it.
#[test]
fn slow_download_is_not_cut_off_by_the_metadata_timeout() {
    let p = paths("setup-download-slow");
    p.ensure_dirs().unwrap();
    let keydb = p.target_keydb_path();
    let body = zip_with(&[("KEYDB.cfg", &line("Langsam"))]);
    let server = TestServer::start(move |_| {
        std::thread::sleep(Duration::from_millis(700));
        Response::bytes(200, body.clone())
    });
    let impatient = HttpClient::new(HttpConfig {
        cache_dir: None,
        min_interval: Duration::ZERO,
        retry_base: Duration::from_millis(1),
        timeout: Duration::from_millis(150),
        ..Default::default()
    });
    let status = download_keydb(&impatient, &server.base, 0, &keydb);
    assert!(
        matches!(status, KeydbUpdate::Updated { entries: 1 }),
        "{status:?}"
    );
}
