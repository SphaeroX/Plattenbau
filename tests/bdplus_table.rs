//! BD+ conversion tables by disc id (Task_44).

mod common;

use common::http::{Response, TestServer};
use plattenbau_core::bluray::bdplus::{TableState, install_table, table_state};
use plattenbau_core::bluray::fvonline::FvOnline;

const ID: &str = "0123456789abcdef0123456789abcdef01234567";
const NAME: &str = "98a87950d323b12a1d8e9d5475d90959_SIMPSONS_MOVIE_F2.bin";

fn table_bytes() -> Vec<u8> {
    let mut v = vec![0u8; 2 * 1024 * 1024];
    v[..5].copy_from_slice(b"SEGK0");
    v
}

fn disposition(name: &str) -> Response {
    Response {
        status: 200,
        body: table_bytes(),
        headers: vec![(
            "Content-Disposition".to_string(),
            format!("attachment; filename=\"{name}\""),
        )],
    }
}

#[test]
fn fetches_the_table_with_the_server_file_name() {
    let body = std::sync::Arc::new(table_bytes());
    let b2 = body.clone();
    let srv = TestServer::start(move |req| {
        if req.path == "/fv_bdplus.php" && req.query == format!("discid={ID}") {
            let mut r = disposition(NAME);
            r.body = (*b2).clone();
            r
        } else {
            Response::not_found()
        }
    });
    let fv = FvOnline::new(&srv.base);
    let got = fv.fetch_bdplus_table(ID).expect("table");
    assert_eq!(got.file_name, NAME);
    assert_eq!(got.bytes.len(), body.len());
    assert_eq!(&got.bytes[..5], b"SEGK0");
    // Upper-case id and a 0x prefix are accepted.
    assert!(
        fv.fetch_bdplus_table(&format!("0x{}", ID.to_uppercase()))
            .is_ok()
    );
    assert_eq!(srv.count("/fv_bdplus.php"), 2);
}

#[test]
fn unsafe_names_and_bad_sizes_are_rejected() {
    let cases = [
        "../evil.bin",
        "sub/evil.bin",
        "sub\\evil.bin",
        "..\\evil.bin",
        "short.bin",
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz_name.bin",
        "98a87950d323b12a1d8e9d5475d90959_SIMPSONS_MOVIE_F2.dat",
        "98a87950d323b12a1d8e9d5475d9095.bin",
    ];
    for case in cases {
        let srv = TestServer::start(move |_| disposition(case));
        let fv = FvOnline::new(&srv.base);
        let err = fv.fetch_bdplus_table(ID).expect_err(case);
        assert!(
            err.to_string().contains("Dateiname") || err.to_string().contains("Tabelle"),
            "{case}: {err}"
        );
    }
    // 1 byte body
    let srv = TestServer::start(|_| Response {
        status: 200,
        body: vec![0u8],
        headers: vec![(
            "Content-Disposition".to_string(),
            format!("attachment; filename=\"{NAME}\""),
        )],
    });
    assert!(FvOnline::new(&srv.base).fetch_bdplus_table(ID).is_err());
    // Too large body
    let srv = TestServer::start(|_| Response {
        status: 200,
        body: vec![0u8; 4 * 1024 * 1024 + 1],
        headers: vec![(
            "Content-Disposition".to_string(),
            format!("attachment; filename=\"{NAME}\""),
        )],
    });
    assert!(FvOnline::new(&srv.base).fetch_bdplus_table(ID).is_err());
    // Header without a file name
    let srv = TestServer::start(|_| Response::bytes(200, table_bytes()));
    assert!(FvOnline::new(&srv.base).fetch_bdplus_table(ID).is_err());
}

#[test]
fn missing_tables_and_http_errors_are_reported() {
    let srv = TestServer::start(|req| match req.query.as_str() {
        "discid=4000000000000000000000000000000000000000" => Response::bytes(400, Vec::new()),
        "discid=5000000000000000000000000000000000000000" => Response::bytes(500, Vec::new()),
        _ => Response::not_found(),
    });
    let fv = FvOnline::new(&srv.base);
    let missing = fv.fetch_bdplus_table(ID).unwrap_err().to_string();
    assert!(missing.contains("keine Tabelle"), "{missing}");
    assert_eq!(
        fv.fetch_bdplus_table("4000000000000000000000000000000000000000")
            .unwrap_err()
            .to_string(),
        "Unerwartete Antwort (HTTP 400)"
    );
    assert!(
        fv.fetch_bdplus_table("5000000000000000000000000000000000000000")
            .is_err()
    );
    assert!(fv.fetch_bdplus_table("not-a-disc-id").is_err());
}

#[test]
fn install_table_is_atomic_and_keeps_existing_files() {
    let dir = common::scratch_dir("bdplus-install");
    let convtab = dir.join("convtab");
    let path = install_table(&convtab, NAME, &table_bytes()).expect("install");
    assert_eq!(path.file_name().unwrap().to_str(), Some(NAME));
    assert!(matches!(table_state(&dir), TableState::Ready(1)));
    assert!(!dir.join("convtab").join(format!("{NAME}.part")).exists());

    // Existing file is never overwritten.
    let other = vec![9u8; 4096];
    let again = install_table(&convtab, NAME, &other).expect("second install");
    assert_eq!(again, path);
    assert_eq!(std::fs::read(&path).unwrap().len(), table_bytes().len());

    // Invalid names or sizes never touch the folder.
    let bad_dir = common::scratch_dir("bdplus-install-bad");
    let bad = bad_dir.join("convtab");
    assert!(install_table(&bad, "../x.bin", &table_bytes()).is_err());
    assert!(install_table(&bad, NAME, &[0u8]).is_err());
    assert!(!bad.exists());
}

#[test]
fn table_names_with_colons_or_multibyte_chars_are_refused_without_panic() {
    use plattenbau_core::bluray::fvonline::valid_table_name;
    let hex = "0123456789abcdef0123456789abcdef";
    assert!(valid_table_name(&format!("{hex}_x.bin")));
    // Unter Windows wäre das ein Alternate Data Stream.
    assert!(!valid_table_name(&format!("{hex}:ads.bin")));
    // Multibyte-Zeichen vor Byte 32 dürfen nicht panicen.
    assert!(!valid_table_name(&format!("ä{}.bin", &hex[..31])));
}
