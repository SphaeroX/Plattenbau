mod common;

use std::fs;
use std::path::PathBuf;

use plattenbau_core::bluray::keydb::KeydbSummary;
use plattenbau_core::bluray::{BlurayCapability, BlurayLevel, find_dll, with_bluray_path};
use plattenbau_core::ffmpeg::{Capabilities, parse_protocols};
use plattenbau_core::process::CommandSpec;

const VERSION: &str = include_str!("fixtures/ffmpeg/version.txt");
const DEMUXERS: &str = include_str!("fixtures/ffmpeg/demuxers.txt");
const PROTOCOLS: &str = include_str!("fixtures/ffmpeg/protocols.txt");
const ENCODERS: &str = include_str!("fixtures/ffmpeg/encoders.txt");
const HWACCELS: &str = include_str!("fixtures/ffmpeg/hwaccels.txt");

fn cap(lib: bool, aacs: bool, bdplus: bool, vm: bool, tables: u32) -> BlurayCapability {
    BlurayCapability {
        libbluray: lib,
        aacs_dll: aacs.then(|| PathBuf::from("libaacs.dll")),
        bdplus_dll: bdplus.then(|| PathBuf::from("libbdplus.dll")),
        keydb: KeydbSummary::default(),
        bdplus_vm: vm,
        bdplus_tables: tables,
    }
}

#[test]
fn level_without_libbluray_is_none() {
    assert_eq!(cap(false, true, true, true, 1).level(), BlurayLevel::None);
}

#[test]
fn level_without_aacs_is_metadata_only() {
    assert_eq!(
        cap(true, false, true, true, 1).level(),
        BlurayLevel::MetadataOnly
    );
}

#[test]
fn level_never_claims_more_than_installed() {
    assert_eq!(cap(true, true, false, false, 0).level(), BlurayLevel::Aacs);
    assert_eq!(
        cap(true, true, true, false, 0).level(),
        BlurayLevel::AacsBdPlus
    );
    assert_eq!(cap(true, true, true, true, 0).level(), BlurayLevel::Full);
    assert_eq!(cap(true, true, true, false, 2).level(), BlurayLevel::Full);
}

#[test]
fn uhd_level_needs_libredrive_or_unit_keys() {
    use plattenbau_core::bluray::uhd::{LibreDriveState, UhdInfo};
    let uhd = |libredrive, keys| UhdInfo {
        mkb_version: Some(82),
        bus_encryption_risk: false,
        unit_keys_known: keys,
        bus_encryption_enabled: None,
        read_data_key_cached: false,
        bus_encryption_capable: None,
        libredrive,
        hdr: None,
    };
    let full = cap(true, true, true, true, 1);
    assert_eq!(
        full.level_with(Some(&uhd(LibreDriveState::Enabled, false))),
        BlurayLevel::Uhd
    );
    assert_eq!(
        full.level_with(Some(&uhd(LibreDriveState::PossibleNotEnabled, false))),
        BlurayLevel::Full
    );
    assert_eq!(
        full.level_with(Some(&uhd(LibreDriveState::PossiblePatchedFirmware, false))),
        BlurayLevel::Full
    );
    assert_eq!(
        full.level_with(Some(&uhd(LibreDriveState::Unavailable, false))),
        BlurayLevel::Full
    );
    assert_eq!(
        full.level_with(Some(&uhd(LibreDriveState::Unknown, true))),
        BlurayLevel::Uhd
    );
    assert_eq!(
        full.level_with(Some(&uhd(LibreDriveState::Unknown, false))),
        BlurayLevel::Full
    );
    assert_eq!(full.level_with(None), BlurayLevel::Full);
}

#[test]
fn protocol_listing_is_parsed() {
    let p = parse_protocols(PROTOCOLS);
    assert!(p.contains("bluray"));
    assert!(p.contains("http"));
    assert!(!p.contains("=  "));
}

#[test]
fn ffmpeg_capability_requires_protocol_and_marker() {
    let caps =
        Capabilities::from_outputs(VERSION, DEMUXERS, PROTOCOLS, ENCODERS, HWACCELS).expect("caps");
    assert!(caps.bluray);
    assert!(!caps.bluray_marker);
}

#[test]
fn dll_is_found_beside_app_or_ffmpeg() {
    let d = common::scratch_dir("bd-dll");
    let app = d.join("app");
    let ff = d.join("ff");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&ff).unwrap();
    fs::write(ff.join("libaacs.dll"), b"x").unwrap();
    assert_eq!(
        find_dll(&["libaacs.dll"], &[&app, &ff]),
        Some(ff.join("libaacs.dll"))
    );
    fs::write(app.join("libaacs.dll"), b"x").unwrap();
    assert_eq!(
        find_dll(&["libaacs.dll"], &[&app, &ff]),
        Some(app.join("libaacs.dll"))
    );
}

#[test]
fn path_helper_prepends_app_folder() {
    let d = common::scratch_dir("bd-path");
    let cmd = with_bluray_path(CommandSpec::new("ffmpeg"), &d);
    let (key, value) = cmd.env.iter().find(|(k, _)| k == "PATH").expect("PATH");
    assert_eq!(key, "PATH");
    let v = value.to_string_lossy();
    assert!(v.starts_with(&*d.to_string_lossy()), "{v}");
}

#[test]
fn status_serializes_camel_case_and_hints() {
    let d = common::scratch_dir("bd-status");
    let appdata = d.join("appdata");
    fs::create_dir_all(appdata.join("aacs")).unwrap();
    let st =
        plattenbau_core::bluray::BlurayStatus::from_capability(cap(true, true, true, false, 0));
    let json = serde_json::to_value(&st).unwrap();
    assert!(json.get("level").is_some());
    assert!(json.get("aacsDll").is_some());
    assert!(json.get("bdplusTables").is_some());
    assert!(json.get("keydb").is_some());
    assert!(json.get("hints").is_some());
    assert!(st.hints.iter().any(|h| h.contains("KEYDB")));
}

#[test]
fn capability_finds_both_dlls_and_missing_bdplus_lowers_level() {
    let d = common::scratch_dir("bd-cap-both");
    let ff = d.join("ff");
    let app = d.join("app");
    let appdata = d.join("appdata");
    fs::create_dir_all(&ff).unwrap();
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(appdata.join("bdplus/vm0")).unwrap();
    fs::create_dir_all(appdata.join("bdplus/convtab")).unwrap();
    let exe = ff.join("ffmpeg.exe");
    fs::write(&exe, b"xxlibblurayxx").unwrap();
    fs::write(ff.join("libaacs.dll"), b"x").unwrap();
    let c = plattenbau_core::bluray::capability_with(&exe, Some(&app), None, Some(&appdata), None);
    assert!(c.aacs_dll.is_some(), "{c:?}");
    assert!(c.bdplus_dll.is_none(), "{c:?}");
    assert_eq!(c.level(), BlurayLevel::Aacs);

    fs::write(app.join("libbdplus.dll"), b"x").unwrap();
    let c = plattenbau_core::bluray::capability_with(&exe, Some(&app), None, Some(&appdata), None);
    assert_eq!(c.bdplus_dll, Some(app.join("libbdplus.dll")));
    assert_eq!(c.level(), BlurayLevel::Full);
}

#[test]
fn capability_reads_dlls_and_keydb_from_env() {
    let d = common::scratch_dir("bd-cap");
    let ff = d.join("ff");
    let appdata = d.join("appdata");
    fs::create_dir_all(&ff).unwrap();
    fs::create_dir_all(appdata.join("aacs")).unwrap();
    fs::write(appdata.join("aacs/KEYDB.cfg"), b"; empty\n").unwrap();
    fs::write(ff.join("libaacs.dll"), b"x").unwrap();
    let exe = ff.join("ffmpeg.exe");
    fs::write(&exe, b"xxlibblurayxx").unwrap();
    let c = plattenbau_core::bluray::capability_with(&exe, None, None, Some(&appdata), None);
    assert!(c.aacs_dll.is_some(), "{c:?}");
    assert!(c.libbluray);
    assert!(c.keydb.exists);
    assert!(c.keydb.entries == 0);
}
