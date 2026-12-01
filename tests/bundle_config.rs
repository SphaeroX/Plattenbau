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
fn sha1_dependency_is_declared_for_disc_ids() {
    let cargo = fs::read_to_string("Cargo.toml").unwrap();
    assert!(
        cargo.lines().any(|l| l.starts_with("sha1 = ")),
        "disc ids need sha1"
    );
}

const FETCH_BLURAY: &str = include_str!("../scripts/fetch-bluray.ps1");
const FETCH_KEYDB: &str = include_str!("../scripts/fetch-keydb.ps1");
const FETCH_BDPLUS: &str = include_str!("../scripts/fetch-bdplus.ps1");
const DIAG: &str = include_str!("../scripts/bluray-diagnostics.ps1");

fn resources() -> serde_json::Map<String, serde_json::Value> {
    config()["bundle"]["resources"].as_object().unwrap().clone()
}

#[test]
fn aacs_and_bdplus_dlls_are_bundled_next_to_the_app() {
    let r = resources();
    assert_eq!(
        r.get("binaries/libaacs.dll").and_then(|v| v.as_str()),
        Some("libaacs.dll")
    );
    assert_eq!(
        r.get("binaries/libbdplus.dll").and_then(|v| v.as_str()),
        Some("libbdplus.dll")
    );
}

#[test]
fn aacs_and_bdplus_licenses_ship() {
    let r = resources();
    for key in ["binaries/AACS-LICENSE.txt", "binaries/BDPLUS-LICENSE.txt"] {
        let target = r.get(key).and_then(|v| v.as_str()).unwrap_or("");
        assert!(target.starts_with("licenses/"), "{key} -> {target}");
    }
}

#[test]
fn bluray_fetch_script_pins_and_verifies_both_dlls() {
    for needle in [
        "libaacs.dll",
        "libbdplus.dll",
        "Get-FileHash",
        "src-tauri\\binaries",
        "aacs_info.exe",
    ] {
        assert!(FETCH_BLURAY.contains(needle), "{needle} fehlt");
    }
    assert!(FETCH_BLURAY.contains("https://"));
}

#[test]
fn keydb_fetch_script_is_careful() {
    for needle in [
        "fvonline-db.bplaced.net",
        "bluray.beandog.org",
        "IfStaleDays",
        ".part",
        ".bak",
        "KEYDB.cfg",
    ] {
        assert!(FETCH_KEYDB.contains(needle), "{needle} fehlt");
    }
}

#[test]
fn bdplus_fetch_script_extracts_vm_and_tables() {
    for needle in [
        "VmArchive",
        "TableArchive",
        "BUDA.xml",
        "vm0",
        "convtab",
        "%APPDATA%",
        "Get-FileHash",
        "Move-Item",
    ] {
        assert!(FETCH_BDPLUS.contains(needle), "{needle} fehlt");
    }
}

#[test]
fn bundle_check_expects_bluray_files() {
    for needle in [
        "libaacs.dll",
        "libbdplus.dll",
        "AACS-LICENSE.txt",
        "BDPLUS-LICENSE.txt",
    ] {
        assert!(VERIFY.contains(needle), "{needle} fehlt");
    }
}

#[test]
fn third_party_licenses_name_aacs_and_bdplus() {
    let text = fs::read_to_string("scripts/third-party-licenses.mjs").unwrap();
    assert!(
        text.contains("libaacs") && text.contains("libbdplus"),
        "{text}"
    );
    assert!(text.contains("LGPL"), "license not named");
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

#[test]
fn diagnostics_script_collects_facts_without_decrypting() {
    for needle in [
        "-protocols",
        "Get-FileHash",
        "Win32_CDROMDrive",
        "makemkvcon",
        "KEYDB",
    ] {
        assert!(DIAG.contains(needle), "{needle} fehlt");
    }
}

const FETCH_SCRIPTS: [(&str, &str); 2] = [
    ("fetch-ffmpeg.ps1", FETCH),
    ("fetch-bluray.ps1", FETCH_BLURAY),
];

fn workflows() -> [(&'static str, &'static str); 2] {
    [
        ("ci.yml", include_str!("../.github/workflows/ci.yml")),
        (
            "release.yml",
            include_str!("../.github/workflows/release.yml"),
        ),
    ]
}

/// tauri-build refuses to compile when a bundle resource is missing, so every
/// file below `binaries/` needs a fetch script that both workflows really run.
#[test]
fn workflows_fetch_every_bundled_binary() {
    for key in resources().keys().filter(|k| k.starts_with("binaries/")) {
        let file = key.trim_start_matches("binaries/");
        let (script, _) = FETCH_SCRIPTS
            .iter()
            .find(|(_, text)| text.contains(file))
            .unwrap_or_else(|| panic!("kein Fetch-Skript legt {file} ab"));
        for (name, workflow) in workflows() {
            assert!(
                workflow.contains(&format!("run: ./scripts/{script}")),
                "{name} führt {script} nicht aus, {file} fehlt dann im Build"
            );
        }
    }
}

#[test]
fn workflow_cache_key_covers_every_fetch_script() {
    for (name, workflow) in workflows() {
        let key = workflow
            .lines()
            .find(|l| l.trim_start().starts_with("key:"))
            .unwrap_or_else(|| panic!("{name} hat keinen Cache-Schlüssel"));
        for (script, _) in FETCH_SCRIPTS {
            assert!(
                key.contains(script),
                "{name}: Cache-Schlüssel ignoriert {script}"
            );
        }
    }
}

/// GitHub's pwsh wrapper ends a step with the last native exit code. The load
/// check with `aacs_info.exe` is informational and must not fail the step.
#[test]
fn bluray_fetch_script_does_not_leak_the_load_check_exit_code() {
    let call = FETCH_BLURAY
        .find("& $info.FullName")
        .expect("Ladeprüfung mit aacs_info.exe fehlt");
    assert!(
        FETCH_BLURAY[call..].contains("$global:LASTEXITCODE = 0"),
        "Exitcode der Ladeprüfung wird nicht zurückgesetzt"
    );
}
