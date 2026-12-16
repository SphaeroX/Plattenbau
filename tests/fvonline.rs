//! Reduced KEYDB sync against the FindVUK online database (Task_43).

mod common;

use std::io::{Cursor, Write};

use common::http::{Response, TestServer};
use plattenbau_core::bluray::fvonline::{
    Fetch, FvOnline, FvState, lookup_line, merge_delta, validate_change_date,
};
use plattenbau_core::bluray::setup::{FvSync, sync_keydb_reduced};

const ID_A: &str = "94f384a15004d819e84d5412c7e29c7e3797aea6";
const ID_B: &str = "0123456789abcdef0123456789abcdef01234567";

fn zip_of(entry: &str, text: &str) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file(entry, zip::write::SimpleFileOptions::default())
        .unwrap();
    w.write_all(text.as_bytes()).unwrap();
    w.finish().unwrap().into_inner()
}

fn redirect(location: &str, date: Option<&str>) -> Response {
    let mut headers = vec![("Location".to_string(), location.to_string())];
    if let Some(d) = date {
        headers.push(("FVDB_ChangeDate_ISO".to_string(), d.to_string()));
    }
    Response {
        status: 302,
        body: Vec::new(),
        headers,
    }
}

#[test]
fn change_dates_and_merge_are_strict() {
    assert!(validate_change_date("20261216T015204Z"));
    assert!(!validate_change_date("20261216"));
    assert!(!validate_change_date("2026-12-16T01:52:04Z"));

    let existing = format!(
        "; header comment\n0x{} = Old | V | 0x{}\n0x{ID_B} = Keep | V | 0x{}\n",
        ID_A.to_uppercase(),
        "11".repeat(16),
        "22".repeat(16)
    );
    let added = "aabbccddeeff00112233445566778899aabbccdd";
    let delta = format!(
        "0x{ID_A} = New | V | 0x{}\n0x{added} = Added | U | 1-0x{}\n",
        "33".repeat(16),
        "44".repeat(16)
    );
    let merged = merge_delta(&existing, &delta);
    assert!(merged.starts_with("; header comment\n"));
    assert!(merged.contains(&format!("0x{ID_A} = New")));
    assert!(!merged.contains("Old"));
    assert!(merged.contains(&format!("0x{ID_B} = Keep")));
    assert!(merged.contains(&format!("0x{added} = Added")));
    assert!(merged.ends_with('\n'));
    // Not duplicated when the same delta is applied twice.
    let twice = merge_delta(&merged, &delta);
    assert_eq!(twice.matches(&format!("0x{ID_A}")).count(), 1);
    assert_eq!(twice.matches("Added").count(), 1);

    assert_eq!(
        lookup_line(&merged, &ID_A.to_uppercase()).as_deref(),
        Some(format!("0x{ID_A} = New | V | 0x{}", "33".repeat(16)).as_str())
    );
    assert!(lookup_line(&merged, "0x1234").is_none());
    assert!(lookup_line(&merged, "zz").is_none());
}

#[test]
fn full_fetch_follows_the_redirect_and_keeps_the_change_date() {
    let body = zip_of(
        "keydb.cfg",
        &format!("0x{ID_A} = Full | V | 0x{}\n", "11".repeat(16)),
    );
    let body = std::sync::Arc::new(body);
    let body2 = body.clone();
    let srv = TestServer::start(move |req| match req.path.as_str() {
        "/fv_download.php" => redirect("./export/keydb_red.zip", Some("20261216T015204Z")),
        "/export/keydb_red.zip" => Response::bytes(200, (*body2).clone()),
        _ => Response::not_found(),
    });
    let fv = FvOnline::new(&srv.base);
    let out = fv.fetch(None).expect("full fetch");
    match out {
        Fetch::Full { change_date, keydb } => {
            assert_eq!(change_date.as_deref(), Some("20261216T015204Z"));
            assert!(keydb.contains("Full"));
        }
        other => panic!("unexpected: {other:?}"),
    }
    let reqs = srv.requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[0].path, "/fv_download.php");
    assert_eq!(reqs[0].query, "reduced");
    assert_eq!(reqs[1].path, "/export/keydb_red.zip");
}

#[test]
fn delta_fetch_is_recognised_by_the_entry_name() {
    let delta = std::sync::Arc::new(zip_of(
        "keydb_delta_reduced.cfg",
        &format!("0x{ID_A} = ? | V | 0x{}\n", "33".repeat(16)),
    ));
    let d2 = delta.clone();
    let srv = TestServer::start(move |req| {
        if req.path == "/fv_download.php" && req.query.contains("deltadate=20261214T235959Z") {
            Response {
                status: 200,
                body: (*d2).clone(),
                headers: vec![(
                    "FVDB_ChangeDate_ISO".to_string(),
                    "20261216T015204Z".to_string(),
                )],
            }
        } else if req.path == "/fv_download.php" {
            // delta request answered with the full database
            Response::bytes(
                200,
                zip_of(
                    "keydb.cfg",
                    &format!("0x{ID_A} = ? | V | 0x{}\n", "33".repeat(16)),
                ),
            )
        } else {
            Response::not_found()
        }
    });
    let fv = FvOnline::new(&srv.base);
    let out = fv.fetch(Some("20261214T235959Z")).expect("delta fetch");
    match out {
        Fetch::Delta { change_date, keydb } => {
            assert_eq!(change_date.as_deref(), Some("20261216T015204Z"));
            assert!(keydb.contains("? | V"));
        }
        other => panic!("unexpected: {other:?}"),
    }
    // A full database in answer to a delta request is a full fetch.
    let out = fv.fetch(Some("20250101T000000Z")).expect("full as delta");
    assert!(matches!(out, Fetch::Full { .. }), "unexpected: {out:?}");
    let reqs = srv.requests();
    assert!(reqs[0].query.contains("reduced"));
    assert!(reqs[0].query.contains("deltadate=20261214T235959Z"));
}

#[test]
fn not_modified_and_errors_are_reported() {
    let srv = TestServer::start(|req| match req.query.as_str() {
        "reduced&deltadate=20261216T015204Z" => Response::bytes(204, Vec::new()),
        "reduced" => redirect("/export/keydb_red.zip", Some("2026-12-16")),
        "reduced&deltadate=20261201T000000Z" => Response::bytes(500, b"boom".to_vec()),
        "reduced&deltadate=20261202T000000Z" => Response::bytes(200, b"no zip".to_vec()),
        _ => Response::not_found(),
    });
    let fv = FvOnline::new(&srv.base);
    assert_eq!(
        fv.fetch(Some("20261216T015204Z")).unwrap(),
        Fetch::UpToDate {
            change_date: Some("20261216T015204Z".into())
        }
    );
    assert!(fv.fetch(None).is_err(), "invalid change date header");
    assert_eq!(
        fv.fetch(Some("20261201T000000Z")).unwrap_err().to_string(),
        "Unerwartete Antwort (HTTP 500)"
    );
    assert!(fv.fetch(Some("20261202T000000Z")).is_err(), "not a zip");
    // An invalid `since` is never sent.
    let _ = fv.fetch(Some("not-a-date"));
    let reqs = srv.requests();
    assert!(reqs.iter().all(|r| !r.query.contains("not-a-date")));
}

#[test]
fn sync_writes_cache_state_and_merges_the_database() {
    let dir = common::scratch_dir("fv-sync");
    let keydb = dir.join("KEYDB.cfg");
    std::fs::write(
        &keydb,
        format!("0x{ID_B} = Keep | V | 0x{}\n", "22".repeat(16)),
    )
    .unwrap();
    let state_path = dir.join("fvonline.json");
    let cache_path = dir.join("fvonline_reduced.cfg");

    let full = zip_of(
        "keydb.cfg",
        &format!("0x{ID_A} = Full | V | 0x{}\n", "11".repeat(16)),
    );
    let delta = zip_of(
        "keydb_delta_reduced.cfg",
        &format!("0x{ID_A} = Delta | V | 0x{}\n", "33".repeat(16)),
    );
    let delta = std::sync::Arc::new(delta);
    let d2 = delta.clone();
    let full = std::sync::Arc::new(full);
    let f2 = full.clone();
    let srv = TestServer::start(move |req| match (req.path.as_str(), req.query.as_str()) {
        ("/fv_download.php", "reduced") => Response {
            status: 302,
            body: Vec::new(),
            headers: vec![
                ("Location".into(), "/export/keydb_red.zip".into()),
                ("FVDB_ChangeDate_ISO".into(), "20261214T235959Z".into()),
            ],
        },
        ("/export/keydb_red.zip", _) => Response::bytes(200, (*f2).clone()),
        ("/fv_download.php", "reduced&deltadate=20261214T235959Z") => Response {
            status: 200,
            body: (*d2).clone(),
            headers: vec![("FVDB_ChangeDate_ISO".into(), "20261216T015204Z".into())],
        },
        ("/fv_download.php", "reduced&deltadate=20261216T015204Z") => {
            Response::bytes(204, Vec::new())
        }
        _ => Response::not_found(),
    });
    let fv = FvOnline::new(&srv.base);
    let mut state = FvState::default();

    let first = sync_keydb_reduced(&fv, &mut state, &state_path, &cache_path, &keydb);
    assert_eq!(
        first,
        FvSync::Updated {
            entries: 2,
            delta: false
        }
    );
    assert_eq!(state.change_date.as_deref(), Some("20261214T235959Z"));
    let text = std::fs::read_to_string(&keydb).unwrap();
    assert!(text.contains("Keep") && text.contains("Full"));
    assert!(
        keydb.with_extension("cfg.bak").exists() || std::fs::read_dir(&dir).unwrap().count() > 3
    );

    let second = sync_keydb_reduced(&fv, &mut state, &state_path, &cache_path, &keydb);
    assert_eq!(
        second,
        FvSync::Updated {
            entries: 2,
            delta: true
        }
    );
    assert_eq!(state.change_date.as_deref(), Some("20261216T015204Z"));
    let text = std::fs::read_to_string(&keydb).unwrap();
    assert!(text.contains("Delta") && !text.contains("Full") && text.contains("Keep"));

    let third = sync_keydb_reduced(&fv, &mut state, &state_path, &cache_path, &keydb);
    assert_eq!(third, FvSync::UpToDate);

    // A broken state file falls back to a full fetch instead of failing.
    std::fs::write(&state_path, "{not json").unwrap();
    let mut broken = FvState::load(&state_path);
    assert!(broken.change_date.is_none());
    let _ = &mut broken;
}

/// Processing Keys, Device Keys und Host-Zertifikat stehen nicht unter einer
/// Disc-ID, libaacs braucht sie trotzdem: sie dürfen beim Abgleich nicht wegfallen.
#[test]
fn merge_keeps_key_lines_without_disc_id_exactly_once() {
    use plattenbau_core::bluray::fvonline::merge_delta;
    let id = "0123456789abcdef0123456789abcdef01234567";
    let download = format!(
        "; KEYDB\n| PK | 0x0102030405060708090A0B0C0D0E0F10\n| HC | HOST_PRIV_KEY 0x01 | HOST_CERT 0x02\n0x{id} = Film | V | 0x00\n"
    );
    let merged = merge_delta("", &download);
    assert!(
        merged.contains("| PK | 0x0102030405060708090A0B0C0D0E0F10"),
        "{merged}"
    );
    assert!(merged.contains("| HC | HOST_PRIV_KEY"), "{merged}");
    assert!(merged.contains(id), "{merged}");
    let again = merge_delta(&merged, &download);
    assert_eq!(again.matches("| PK |").count(), 1, "{again}");
    assert_eq!(again.matches("| HC |").count(), 1, "{again}");
}
