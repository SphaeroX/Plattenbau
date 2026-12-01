mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::bluray::aacs::{DiscKeyState, prepare, prepare_with};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{
    AnalyzeOptions, BlurayProtectionReason, SourceError, analyze_source_options,
};

const AACS_ERROR: &str = "libbluray: AACS: unit key not found\n\
[aacs] no matching VUK for this disc\n";

/// Answers ffprobe for Blu-ray playlists; records every call.
struct BdProbe {
    /// Playlists that always fail with an AACS error.
    broken: Vec<u32>,
    /// Playlists that fail once, then succeed.
    flaky: Vec<u32>,
    /// Playlists whose probe never succeeds.
    silent: Vec<u32>,
    calls: Mutex<Vec<CommandSpec>>,
}

impl BdProbe {
    fn new() -> Self {
        Self {
            broken: Vec::new(),
            flaky: Vec::new(),
            silent: Vec::new(),
            calls: Mutex::new(Vec::new()),
        }
    }
    fn broken(mut self, p: &[u32]) -> Self {
        self.broken = p.to_vec();
        self
    }
    fn flaky(mut self, p: &[u32]) -> Self {
        self.flaky = p.to_vec();
        self
    }
    fn silent(mut self, p: &[u32]) -> Self {
        self.silent = p.to_vec();
        self
    }
    fn calls(&self) -> Vec<CommandSpec> {
        self.calls.lock().unwrap().clone()
    }
}

fn playlist_of(args: &[String]) -> u32 {
    args.windows(2)
        .find(|w| w[0] == "-playlist")
        .map(|w| w[1].parse().unwrap())
        .unwrap_or(0)
}

impl ProcessRunner for BdProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(spec.clone());
        let p = playlist_of(&args);
        if self.silent.contains(&p) {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: String::new(),
                ..Default::default()
            });
        }
        if self.broken.contains(&p) {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: AACS_ERROR.into(),
                ..Default::default()
            });
        }
        if self.flaky.contains(&p) {
            let seen = self
                .calls
                .lock()
                .unwrap()
                .iter()
                .filter(|c| playlist_of(&c.args_lossy()) == p)
                .count();
            if seen == 1 {
                return Ok(ProcessOutput {
                    exit_code: Some(1),
                    stderr: AACS_ERROR.into(),
                    ..Default::default()
                });
            }
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: probe_json(300.0),
            ..Default::default()
        })
    }

    fn spawn(
        &self,
        _: &CommandSpec,
        _: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

fn probe_json(duration: f64) -> String {
    serde_json::json!({
        "streams": [
            {"index": 0, "codec_name": "h264", "codec_type": "video", "width": 1920, "height": 1080},
            {"index": 1, "codec_name": "ac3", "codec_type": "audio", "channels": 6,
             "tags": {"language": "eng"}},
            {"index": 2, "codec_name": "hdmv_pgs_subtitle", "codec_type": "subtitle",
             "tags": {"language": "ger"}}
        ],
        "format": {"duration": format!("{duration:.6}")},
        "chapters": [
            {"id": 0, "start_time": "0.000000", "end_time": "120.000000"},
            {"id": 1, "start_time": "120.000000", "end_time": "300.000000"}
        ]
    })
    .to_string()
}

fn disc_id_of(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Fake encrypted disc with one playlist and a KEYDB holding its VUK.
fn disc_with_key(name: &str, keydb_text: &str) -> (PathBuf, PathBuf) {
    let d =
        common::fake_bluray_with_playlists(name, &[("00800.mpls", common::mpls_blob(300, &[]))]);
    fs::create_dir_all(d.join("AACS")).unwrap();
    let unit = b"bluray unit key file";
    fs::write(d.join("AACS/Unit_Key_RO.inf"), unit).unwrap();
    let keydb = d.join("KEYDB.cfg");
    let text = keydb_text.replace("{ID}", &disc_id_of(unit));
    fs::write(&keydb, text).unwrap();
    (d, keydb)
}

fn vuk_line(id: &str) -> String {
    format!("0x{id} = Film | D | 2020-01-01 | V | 0x00112233445566778899aabbccddeeff\n")
}

fn app_exe(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d = common::scratch_dir(&format!("{name}-{n}"));
    fs::write(d.join("libaacs.dll"), b"x").unwrap();
    d.join("ffprobe.exe")
}

fn analyze(
    runner: &BdProbe,
    path: &Path,
    keydb: Option<&Path>,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    analyze_with(runner, path, keydb, &app_exe("aacs-app"))
}

fn analyze_with(
    runner: &BdProbe,
    path: &Path,
    keydb: Option<&Path>,
    ffprobe: &Path,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    let opts = AnalyzeOptions {
        keydb: keydb.map(Path::to_path_buf),
        ..Default::default()
    };
    analyze_source_options(
        runner,
        ffprobe,
        path,
        &mut |_, _| {},
        &CancelToken::new(),
        &Default::default(),
        &opts,
    )
}

#[test]
fn known_key_probes_with_playlist_and_app_path() {
    let (d, keydb) = disc_with_key("aacs-key", &vuk_line("{ID}"));
    let runner = BdProbe::new();
    let exe = app_exe("aacs-key-app");
    let a = analyze_with(&runner, &d, Some(&keydb), &exe).unwrap();
    assert_eq!(a.titles.len(), 1);
    let t = &a.titles[0];
    assert_eq!(t.audio.len(), 1);
    assert_eq!(t.subtitles.len(), 1);
    assert_eq!(t.bluray.as_ref().unwrap().playlist, 800);
    assert!(!a.needs_key, "{:?}", a.warnings);

    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    let spec = &calls[0];
    let args = spec.args_lossy();
    assert!(
        args.windows(2).any(|w| w == ["-playlist", "800"]),
        "{args:?}"
    );
    assert!(
        args.iter()
            .any(|a| a.starts_with("bluray:") && a.len() > "bluray:".len()),
        "{args:?}"
    );
    let path_env = spec
        .env
        .iter()
        .find(|(k, _)| k == "PATH")
        .map(|(_, v)| v.to_string_lossy().into_owned())
        .expect("PATH");
    let app_dir = exe.parent().unwrap().to_string_lossy().into_owned();
    assert!(path_env.starts_with(&app_dir), "{path_env}");
}

#[test]
fn missing_key_skips_the_probe_and_names_the_disc_id() {
    let foreign = "0".repeat(40);
    let (d, keydb) = disc_with_key("aacs-missing", &vuk_line(&foreign));
    let runner = BdProbe::new();
    let err = analyze(&runner, &d, Some(&keydb)).unwrap_err();
    let SourceError::BlurayProtected { disc_id, reason } = &err else {
        panic!("{err:?}");
    };
    assert_eq!(*reason, BlurayProtectionReason::MissingKey);
    let id = disc_id.clone().expect("disc id");
    assert!(disc_id_of(b"bluray unit key file") == id);
    assert!(err.to_string().contains(&id), "{err}");
    assert!(runner.calls().is_empty(), "no probe without a key");
}

#[test]
fn unencrypted_disc_is_probed_without_any_keydb() {
    let d = common::fake_bluray_with_playlists(
        "aacs-clear",
        &[("00800.mpls", common::mpls_blob(300, &[]))],
    );
    fs::create_dir_all(d.join("AACS")).unwrap();
    // A nulled key file marks an unencrypted disc; the id itself is irrelevant.
    fs::write(d.join("AACS/Unit_Key_RO.inf"), vec![0u8; 64]).unwrap();
    let runner = BdProbe::new();
    let a = analyze(&runner, &d, None).unwrap();
    assert_eq!(a.titles.len(), 1);
    assert!(!a.needs_key);
    assert!(a.unreadable.is_empty());
    assert_eq!(runner.calls().len(), 1);
}

#[test]
fn missing_dll_and_missing_keydb_are_distinguished() {
    let d = common::fake_bluray_dir("aacs-nokeydb", true);
    let ff = Path::new("C:\\nirgends\\ffprobe.exe");
    assert_eq!(
        prepare_with(&d, ff, None, None, None).state,
        DiscKeyState::AacsUnavailable
    );
    let ff = common::scratch_dir("aacs-ff");
    fs::write(ff.join("libaacs.dll"), b"x").unwrap();
    let exe = ff.join("ffprobe.exe");
    assert_eq!(
        prepare_with(&d, &exe, None, None, None).state,
        DiscKeyState::NoKeydb
    );
    let keydb = d.join("KEYDB.cfg");
    fs::write(&keydb, b"; leer\n").unwrap();
    assert_eq!(
        prepare_with(&d, &exe, Some(&keydb), None, None).state,
        DiscKeyState::KeyMissing
    );
}

#[test]
fn key_present_reports_unit_keys() {
    let (d, keydb) = disc_with_key(
        "aacs-present",
        "0x{ID} = Film | V | 0x00112233445566778899aabbccddeeff | 0x11112222333344445555666677778888\n",
    );
    let ff = common::scratch_dir("aacs-ff-present");
    fs::write(ff.join("libaacs.dll"), b"x").unwrap();
    let p = prepare(&d, &ff.join("ffprobe.exe"), Some(&keydb));
    assert_eq!(p.state, DiscKeyState::KeyPresent { unit_keys: true });
    assert!(p.disc_id.is_some());
}

#[test]
fn aacs_error_is_retried_exactly_once() {
    let (d, keydb) = disc_with_key("aacs-flaky", &vuk_line("{ID}"));
    let runner = BdProbe::new().flaky(&[800]);
    let a = analyze(&runner, &d, Some(&keydb)).unwrap();
    assert_eq!(a.titles.len(), 1);
    assert_eq!(runner.calls().len(), 2, "one retry, not a loop");
}

#[test]
fn two_aacs_errors_end_with_protection_error() {
    let (d, keydb) = disc_with_key("aacs-broken", &vuk_line("{ID}"));
    let runner = BdProbe::new().broken(&[800]);
    let err = analyze(&runner, &d, Some(&keydb)).unwrap_err();
    assert!(
        matches!(
            err,
            SourceError::BlurayProtected {
                reason: BlurayProtectionReason::Generic,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(runner.calls().len(), 2);
}

#[test]
fn partial_failure_keeps_readable_titles() {
    let d = common::fake_bluray_with_playlists(
        "aacs-partial",
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("00801.mpls", common::mpls_blob(300, &[])),
        ],
    );
    fs::create_dir_all(d.join("AACS")).unwrap();
    let unit = b"partial unit";
    fs::write(d.join("AACS/Unit_Key_RO.inf"), unit).unwrap();
    let keydb = d.join("KEYDB.cfg");
    fs::write(&keydb, vuk_line(&disc_id_of(unit))).unwrap();

    let runner = BdProbe::new().broken(&[801]);
    let a = analyze(&runner, &d, Some(&keydb)).unwrap();
    assert_eq!(a.titles.len(), 1);
    assert_eq!(a.titles[0].number, 800);
    assert_eq!(a.unreadable.len(), 1);
    assert_eq!(a.unreadable[0].number, 801);
    assert!(
        a.warnings.iter().any(|w| w.contains("801")),
        "{:?}",
        a.warnings
    );
}

#[test]
fn silent_probe_failure_becomes_a_generic_protection_error() {
    let (d, keydb) = disc_with_key("aacs-silent", &vuk_line("{ID}"));
    let runner = BdProbe::new().silent(&[800]);
    let err = analyze(&runner, &d, Some(&keydb)).unwrap_err();
    assert!(
        matches!(
            err,
            SourceError::BlurayProtected {
                reason: BlurayProtectionReason::Generic,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(runner.calls().len(), 1, "no retry without an AACS hint");
}

#[test]
fn short_playlist_flag_uses_the_probed_duration() {
    use plattenbau_core::source::TitleFlag;

    let d = common::fake_bluray_with_playlists(
        "aacs-flag",
        &[
            ("00800.mpls", common::mpls_blob(3000, &[])),
            ("00801.mpls", common::mpls_blob(3000, &[])),
        ],
    );
    fs::create_dir_all(d.join("AACS")).unwrap();
    let nulled = vec![0u8; 8];
    fs::write(d.join("AACS/Unit_Key_RO.inf"), &nulled).unwrap();
    // The playlist says 3000 s, the probe only 300 s; the probe must win.
    let runner = BdProbe::new();
    let a = analyze(&runner, &d, None).unwrap();
    assert_eq!(a.titles[0].duration_secs, 300.0);
    assert!(a.titles[0].flags.is_empty(), "{:?}", a.titles[0].flags);
    assert_eq!(
        a.titles[1].flags,
        vec![TitleFlag::Duplicate { of: 800 }],
        "duplicates are computed from probed durations too"
    );
}
