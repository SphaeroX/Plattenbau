//! Guards the bundling of FFmpeg plus libdvdcss (Task_17): the installed app must
//! be able to decrypt CSS-protected DVDs out of the box.

use std::fs;

const FETCH: &str = include_str!("../scripts/fetch-ffmpeg.ps1");
const VERIFY: &str = include_str!("../scripts/verify-bundle.ps1");

fn config() -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string("src-tauri/tauri.conf.json").unwrap()).unwrap()
}

#[test]
fn libdvdcss_dll_is_bundled_next_to_the_app() {
    let resources = config()["bundle"]["resources"].as_object().unwrap().clone();
    let target = resources
        .get("binaries/libdvdcss-2.dll")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert_eq!(target, "libdvdcss-2.dll");
}

#[test]
fn libdvdcss_license_ships_in_the_bundle() {
    let resources = config()["bundle"]["resources"].as_object().unwrap().clone();
    let target = resources
        .get("binaries/DVDCSS-LICENSE.txt")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(target.contains("license"), "{target}");
}

#[test]
fn fetch_script_pins_and_verifies_the_libdvdcss_archive() {
    assert!(FETCH.contains("libdvdcss-2.dll"), "DLL not extracted");
    assert!(
        FETCH.contains("repo.msys2.org") && FETCH.contains("Get-FileHash"),
        "archive not pinned/verified"
    );
}

#[test]
fn bundle_check_expects_the_dll() {
    assert!(VERIFY.contains("libdvdcss-2.dll"));
}

#[test]
fn app_description_names_decryption() {
    let text = config()["bundle"]["longDescription"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(text.contains("Kopierschutz"), "{text}");
    assert!(!text.contains("nicht umgangen"), "{text}");
}
