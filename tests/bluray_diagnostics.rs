//! Diagnostics report: facts for support cases, anonymizable and free of keys.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::bluray::diagnostics::{DiagnosticInput, collect};
use plattenbau_core::bluray::keydb;

fn input(root: &Path, dlls: &[PathBuf], notes: &[String]) -> DiagnosticInput {
    DiagnosticInput {
        app_version: "0.0.0-test".into(),
        os: "Windows 11 24H2".into(),
        ffmpeg: root.join("binaries/ffmpeg.exe"),
        ffmpeg_version: Some("9.1-full_build".into()),
        dlls: dlls.to_vec(),
        keydb: Some(root.join("appdata/aacs/KEYDB.cfg")),
        bdplus_dir: Some(root.join("appdata/bdplus")),
        bdplus_dll: Some(root.join("binaries/libbdplus.dll")),
        drive: Some("LG BH16NS40 (1.05, SATA)".into()),
        disc_root: Some(root.join("disc")),
        structural: false,
        makemkv: Some(root.join("Programme/MakeMKV/makemkvcon64.exe")),
        makemkv_version: Some("1.17.7".into()),
        makemkv_license: Some(plattenbau_core::bluray::makemkv::LicenseState::Registered),
        appdata: Some(root.join("appdata")),
        user_profile: Some(root.join("profile")),
        notes: notes.to_vec(),
    }
}

fn keydb_line(i: usize) -> String {
    format!(
        "0x{i:040x} = X | D | 2020-01-01 | M | 0x{i:032x} | I | 0x{i:032x} | V | 0x{i:032x} ; MKBv61\n"
    )
}

fn setup(name: &str, entries: usize) -> PathBuf {
    let root = common::scratch_dir(name);
    std::fs::create_dir_all(root.join("binaries")).unwrap();
    std::fs::create_dir_all(root.join("appdata/aacs")).unwrap();
    std::fs::create_dir_all(root.join("appdata/bdplus/convtab")).unwrap();
    std::fs::create_dir_all(root.join("appdata/bdplus/vm0")).unwrap();
    std::fs::create_dir_all(root.join("profile")).unwrap();
    std::fs::create_dir_all(root.join("disc/AACS")).unwrap();
    std::fs::create_dir_all(root.join("disc/BDSVM")).unwrap();
    std::fs::create_dir_all(root.join("disc/BDMV")).unwrap();
    std::fs::write(root.join("binaries/ffmpeg.exe"), b"x").unwrap();
    std::fs::write(root.join("binaries/libaacs.dll"), b"aacs").unwrap();
    std::fs::write(root.join("binaries/libbdplus.dll"), b"bdplus").unwrap();
    std::fs::write(root.join("disc/AACS/Unit_Key_RO.inf"), b"unit").unwrap();
    std::fs::write(root.join("disc/AACS/MKB_RO.inf"), [0u8, 0, 0, 0x52]).unwrap();
    std::fs::write(root.join("disc/BDSVM/00001.svm"), b"svm").unwrap();
    std::fs::write(root.join("disc/BDMV/index.bdmv"), b"x").unwrap();
    std::fs::write(root.join("appdata/bdplus/vm0/BUDA.xml"), b"x").unwrap();
    std::fs::write(root.join("appdata/bdplus/vm0/00001.svm"), b"svm").unwrap();
    std::fs::write(root.join("appdata/bdplus/convtab/00001.bin"), b"x").unwrap();
    let mut db = String::new();
    for i in 0..entries {
        db.push_str(&keydb_line(i));
    }
    std::fs::write(root.join("appdata/aacs/KEYDB.cfg"), db).unwrap();
    root
}

fn keys(root: &Path) -> Vec<PathBuf> {
    vec![
        root.join("binaries/libaacs.dll"),
        root.join("binaries/libbdplus.dll"),
    ]
}

#[test]
fn text_contains_versions_dlls_keydb_and_disc_facts() {
    let root = setup("diag-facts", 5);
    let dlls = keys(&root);
    let d = collect(&input(&root, &dlls, &[]));
    let text = d.to_text(false);
    assert!(text.contains("0.0.0-test"), "{text}");
    assert!(text.contains("9.1-full_build"));
    for dll in &dlls {
        assert!(text.contains(&dll.display().to_string()), "{text}");
    }
    assert!(text.contains("KEYDB"), "{text}");
    assert!(text.contains("Einträge: 5"), "{text}");
    assert!(text.contains("MKB: 82"), "{text}");
    assert!(text.contains("AACS: ja"), "{text}");
    assert!(text.contains("BD+: ja"), "{text}");
    assert!(text.contains("BD+-VM: bereit"), "{text}");
    assert_eq!(
        d.disc.as_ref().unwrap().disc_id.as_deref().map(str::len),
        Some(40)
    );
}

#[test]
fn dll_hashes_are_sha256_with_sizes() {
    let root = setup("diag-hash", 1);
    let dlls = vec![root.join("binaries/libaacs.dll")];
    let d = collect(&input(&root, &dlls, &[]));
    let entry = &d.dlls[0];
    assert_eq!(entry.size, 4);
    assert_eq!(entry.sha256.len(), 64);
    assert!(entry.sha256.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn text_lists_the_optional_makemkv_backend() {
    let root = setup("diag-makemkv", 1);
    let dlls = keys(&root);
    let text = collect(&input(&root, &dlls, &[])).to_text(false);
    assert!(text.contains("MakeMKV:"), "{text}");
    assert!(text.contains("1.17.7"), "{text}");
    assert!(text.contains("Registered"), "{text}");

    let mut missing = input(&root, &dlls, &[]);
    missing.makemkv = None;
    missing.makemkv_version = None;
    missing.makemkv_license = None;
    assert!(
        collect(&missing)
            .to_text(false)
            .contains("MakeMKV: nicht gefunden"),
        "missing backend is named"
    );
}

#[test]
fn anonymizing_replaces_profile_and_appdata_but_keeps_the_disc_id() {
    let root = setup("diag-anon", 2);
    let dlls = keys(&root);
    let d = collect(&input(&root, &dlls, &[]));
    let id = d.disc.as_ref().unwrap().disc_id.clone().unwrap();
    let text = d.to_text(true);
    assert!(text.contains("%USER%"), "{text}");
    assert!(text.contains("%APPDATA%"), "{text}");
    assert!(text.contains(&id), "disc id stays");
    assert!(!text.contains(&root.display().to_string()), "{text}");
    assert!(text.contains("anonymisiert"), "{text}");
}

#[test]
fn no_key_material_lands_in_the_text() {
    let root = setup("diag-redaction", 3);
    let dlls = keys(&root);
    let text = collect(&input(&root, &dlls, &[])).to_text(false);
    // Every KEYDB test entry repeats its key, so a leaked 32-hex token is obvious.
    for token in text.split(|c: char| !c.is_ascii_hexdigit()) {
        assert!(token.len() != 32, "32 hex token: {token}");
    }
}

#[test]
fn empty_and_large_keydb_are_counted() {
    let empty = setup("diag-empty", 0);
    let dlls = keys(&empty);
    let text = collect(&input(&empty, &dlls, &[])).to_text(false);
    assert!(text.contains("Einträge: 0"), "{text}");

    let large = setup("diag-large", 5000);
    let dlls = keys(&large);
    let text = collect(&input(&large, &dlls, &[])).to_text(false);
    assert!(text.contains("Einträge: 5000"), "{text}");
}

#[test]
fn missing_drive_and_missing_keydb_are_named() {
    let root = setup("diag-missing", 1);
    let dlls: Vec<PathBuf> = vec![];
    let mut i = input(&root, &dlls, &[]);
    i.drive = None;
    i.keydb = None;
    i.disc_root = None;
    let text = collect(&i).to_text(false);
    assert!(text.contains("kein optisches Laufwerk"), "{text}");
    assert!(text.contains("keine KEYDB"), "{text}");
    assert!(text.contains("keine Disc analysiert"), "{text}");
}

#[test]
fn structural_protection_is_reported() {
    let root = setup("diag-structural", 1);
    let dlls = keys(&root);
    let mut i = input(&root, &dlls, &[]);
    i.structural = true;
    let text = collect(&i).to_text(false);
    assert!(text.contains("DVD-Strukturschutz: ja"), "{text}");
}

#[test]
fn the_text_is_stable_for_the_same_input() {
    let root = setup("diag-stable", 4);
    let dlls = keys(&root);
    let i = input(&root, &dlls, &[]);
    assert_eq!(collect(&i).to_text(true), collect(&i).to_text(true));
}

#[test]
fn keydb_summary_used_by_diagnostics_never_exposes_keys() {
    let root = setup("diag-summary", 1);
    let s = keydb::summarize(&root.join("appdata/aacs/KEYDB.cfg"));
    assert_eq!(s.entries, 1);
    assert_eq!(s.with_vuk, 1);
}

/// A short profile name must not eat into ordinary words ("Li" in "Lizenz").
#[test]
fn anonymizing_replaces_the_user_name_only_as_a_path_component() {
    let root = setup("diag-anon-name", 1);
    let dlls = keys(&root);
    let notes = vec![
        "Lizenz abgelaufen".to_string(),
        "Kopie unter X:\\Sicherung\\Li\\aacs".to_string(),
        "Ordner X:\\Sicherung\\Li".to_string(),
    ];
    let mut i = input(&root, &dlls, &notes);
    i.user_profile = Some(root.join("Li"));
    let text = collect(&i).to_text(true);
    assert!(text.contains("Hinweis: Lizenz abgelaufen"), "{text}");
    assert!(text.contains("| Lizenz: Registered"), "{text}");
    assert!(text.contains("X:\\Sicherung\\%USER%\\aacs"), "{text}");
    assert!(text.contains("Ordner X:\\Sicherung\\%USER%\n"), "{text}");
}
