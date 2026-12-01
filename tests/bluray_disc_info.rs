mod common;

use std::fs;

use plattenbau_core::bluray::{disc_id, inspect, is_bluray_folder};

fn fake_disc(name: &str) -> std::path::PathBuf {
    let d = common::scratch_dir(name);
    fs::create_dir_all(d.join("BDMV")).unwrap();
    fs::write(d.join("BDMV/index.bdmv"), b"x").unwrap();
    d
}

#[test]
fn folder_with_index_is_bluray() {
    let d = fake_disc("bd-folder");
    assert!(is_bluray_folder(&d));
    assert!(!is_bluray_folder(
        &d.join("BDMV").parent().unwrap().join("nope")
    ));
}

#[test]
fn inspect_reads_characteristics_without_keys() {
    let d = fake_disc("bd-inspect");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/MKB_RO.inf"), [0, 0, 0, 0x52]).unwrap();
    fs::write(d.join("AACS/Unit_Key_RO.inf"), b"abc").unwrap();
    fs::create_dir_all(d.join("BDSVM")).unwrap();
    fs::write(d.join("BDSVM/00000.svm"), b"vm").unwrap();
    fs::write(d.join("disc.inf"), b"[disc]\nplaylists=1\n").unwrap();

    let info = inspect(&d);
    assert!(info.has_bdmv);
    assert!(info.aacs);
    assert!(info.bdplus);
    assert_eq!(info.mkb_version, Some(0x52));
    assert!(info.has_disc_inf);
    assert_eq!(
        info.disc_id.as_deref(),
        Some("a9993e364706816aba3e25717850c26c9cd0d89d")
    );
}

#[test]
fn inspect_marks_missing_systems() {
    let d = fake_disc("bd-plain");
    let info = inspect(&d);
    assert!(info.has_bdmv);
    assert!(!info.aacs);
    assert!(!info.bdplus);
    assert_eq!(info.mkb_version, None);
    assert!(!info.has_disc_inf);
    assert_eq!(info.disc_id, None);
}

#[test]
fn disc_id_hashes_unit_key_file() {
    let d = fake_disc("bd-id");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/Unit_Key_RO.inf"), b"abc").unwrap();
    assert_eq!(
        disc_id(&d).map(|b| hex(&b)),
        Some("a9993e364706816aba3e25717850c26c9cd0d89d".to_string())
    );
}

#[test]
fn disc_id_without_file_is_none() {
    let d = fake_disc("bd-id-missing");
    assert_eq!(disc_id(&d), None);
}

fn hex(bytes: &[u8; 20]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
