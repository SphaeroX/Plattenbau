mod common;

use std::fs;

use plattenbau_core::bluray::keydb::{
    KeydbEntry, lookup, parse_keydb, resolve_keydb_path, summarize,
};

const DISC: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn parses_modern_lines() {
    let text = format!(
        "; comment\n{DISC} = Film | V | 00112233445566778899aabbccddeeff | 11112222333344445555666677778888\n"
    );
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].disc_id, DISC);
    assert!(e[0].has_vuk);
    assert!(e[0].has_unit_keys);
}

#[test]
fn parses_legacy_lines() {
    let text =
        format!("{DISC} = 00112233445566778899aabbccddeeff ; fedcba98765432100123456789abcdef\n");
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
    assert!(e[0].has_vuk);
    assert!(!e[0].has_unit_keys);
}

#[test]
fn skips_comments_and_garbage() {
    let text = format!(
        "# hash comment\n; semicolon\nnonsense\n{DISC} = only title\n{DISC}\n{}= x\n",
        "zz"
    );
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
    assert!(!e[0].has_vuk);
}

#[test]
fn entry_without_vuk_or_keys_is_kept_without_flags() {
    let text = format!("{DISC} = Title | V\n");
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
    assert!(!e[0].has_vuk);
    assert!(!e[0].has_unit_keys);
}

#[test]
fn zero_x_disc_ids_are_understood() {
    // The community database prefixes ids with `0x`; both spellings must work.
    let text = format!(
        "0x{} = Film | V | 00112233445566778899aabbccddeeff\n",
        DISC.to_uppercase()
    );
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1, "0x-Präfix wird ignoriert");
    assert_eq!(e[0].disc_id, DISC);
    assert!(e[0].has_vuk);

    let d = common::scratch_dir("keydb-prefix");
    let p = d.join("KEYDB.cfg");
    fs::write(&p, &text).unwrap();
    assert!(lookup(&p, DISC).is_some());
    assert_eq!(summarize(&p).entries, 1);
}

#[test]
fn parses_real_findvuk_lines_with_prefixed_keys() {
    // FindVUK writes `0x`-prefixed keys, unit keys with a `<count>-` prefix and
    // additional `M`/`I` keys that are not unit keys.
    let text = format!(
        "0x{} = Film | D | 2020-08-22 | M | 0xABEAAAA4FBDF3709B52CF66FCD3B871E | V | 0xF3AFD1274B55EDF29B5C2FC19EC4237B | U | 1-0x4AF74F487CC195518F006AE272AF8A85 ; MKBv68\n",
        DISC.to_uppercase()
    );
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
    assert!(e[0].has_vuk);
    assert!(e[0].has_unit_keys);

    let only_vuk = format!(
        "0x{} = Film | D | 2020-08-22 | M | 0xABEAAAA4FBDF3709B52CF66FCD3B871E | V | 0xF3AFD1274B55EDF29B5C2FC19EC4237B ; MKBv68\n",
        DISC.to_uppercase()
    );
    let e = parse_keydb(&only_vuk);
    assert!(e[0].has_vuk, "M/I keys are not the VUK");
    assert!(!e[0].has_unit_keys, "M/I keys are not unit keys");
}

#[test]
fn invalid_disc_ids_are_ignored() {
    let text = format!("123 = x | V | 00112233445566778899aabbccddeeff\n{DISC} = ok\n");
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
}

#[test]
fn comments_after_values_are_tolerated() {
    let text = format!("{DISC} = Film | V | 00112233445566778899aabbccddeeff ; note\n");
    let e = parse_keydb(&text);
    assert_eq!(e.len(), 1);
    assert!(e[0].has_vuk);
}

#[test]
fn summary_reports_the_age_of_the_file() {
    let d = common::scratch_dir("keydb-age");
    let p = d.join("KEYDB.cfg");
    fs::write(&p, format!("{DISC} = A\n")).unwrap();
    assert_eq!(summarize(&p).age_days, Some(0));
}

#[test]
fn summary_counts_entries_and_keys() {
    let d = common::scratch_dir("keydb-summary");
    let p = d.join("KEYDB.cfg");
    fs::write(
        &p,
        format!(
            "{DISC} = A | V | 00112233445566778899aabbccddeeff\n{} = B\n",
            "ffffffffffffffffffffffffffffffffffffffff"
        ),
    )
    .unwrap();
    let s = summarize(&p);
    assert_eq!(s.entries, 2);
    assert_eq!(s.with_vuk, 1);
    assert_eq!(s.with_unit_keys, 0);
}

#[test]
fn summary_counts_unit_keys() {
    let d = common::scratch_dir("keydb-unit-keys");
    let p = d.join("KEYDB.cfg");
    fs::write(
        &p,
        format!(
            "{DISC} = A | V | 00112233445566778899aabbccddeeff | 11112222333344445555666677778888\n"
        ),
    )
    .unwrap();
    let s = summarize(&p);
    assert_eq!(s.with_unit_keys, 1);
}

#[test]
fn lookup_finds_only_the_requested_disc() {
    let d = common::scratch_dir("keydb-lookup");
    let p = d.join("KEYDB.cfg");
    fs::write(
        &p,
        format!("{DISC} = A | V | 00112233445566778899aabbccddeeff\n"),
    )
    .unwrap();
    assert_eq!(
        lookup(&p, DISC),
        Some(KeydbEntry {
            disc_id: DISC.into(),
            has_vuk: true,
            has_unit_keys: false,
        })
    );
    assert_eq!(lookup(&p, &"0".repeat(40)), None);
}

#[test]
fn summary_is_cached_until_file_changes() {
    let d = common::scratch_dir("keydb-cache");
    let p = d.join("KEYDB.cfg");
    fs::write(&p, format!("{DISC} = A\n")).unwrap();
    assert_eq!(summarize(&p).entries, 1);
    fs::write(&p, format!("{DISC} = A\n{DISC} = B\n")).unwrap();
    // Force a different modification time on coarse file systems.
    filetime_bump(&p);
    assert_eq!(summarize(&p).entries, 2);
}

fn filetime_bump(p: &std::path::Path) {
    let f = fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_len(fs::metadata(p).unwrap().len()).unwrap();
    drop(f);
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(p, fs::read_to_string(p).unwrap()).unwrap();
}

#[test]
fn resolves_override_before_appdata_before_programdata() {
    let d = common::scratch_dir("keydb-paths");
    let override_path = d.join("override.cfg");
    let appdata = d.join("appdata");
    let programdata = d.join("programdata");
    fs::create_dir_all(appdata.join("aacs")).unwrap();
    fs::create_dir_all(programdata.join("aacs")).unwrap();
    fs::write(appdata.join("aacs/KEYDB.cfg"), b"x").unwrap();
    fs::write(programdata.join("aacs/KEYDB.cfg"), b"x").unwrap();
    fs::write(&override_path, b"x").unwrap();

    assert_eq!(
        resolve_keydb_path(Some(&override_path), Some(&appdata), Some(&programdata)),
        Some(override_path.clone())
    );
    assert_eq!(
        resolve_keydb_path(None, Some(&appdata), Some(&programdata)),
        Some(appdata.join("aacs/KEYDB.cfg"))
    );
    assert_eq!(
        resolve_keydb_path(None, None, Some(&programdata)),
        Some(programdata.join("aacs/KEYDB.cfg"))
    );
    assert_eq!(resolve_keydb_path(None, None, None), None);
}

#[test]
fn missing_file_summary_is_empty() {
    let d = common::scratch_dir("keydb-missing");
    let s = summarize(&d.join("KEYDB.cfg"));
    assert_eq!(s.entries, 0);
    assert!(!s.exists);
}
