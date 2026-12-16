mod common;

use std::fs;
use std::path::{Path, PathBuf};

use plattenbau_core::bluray::bdplus::{
    BdPlusState, TableState, VmState, has_bdplus, state, table_state, vm_state,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{
    AnalyzeOptions, BlurayProtectionReason, SourceError, analyze_source_options,
};

const AACS_ERROR: &str = "libbluray: AACS: unit key not found\n";

struct Probe {
    fail: bool,
    calls: std::sync::Mutex<Vec<CommandSpec>>,
}

impl Probe {
    fn new() -> Self {
        Self {
            fail: false,
            calls: std::sync::Mutex::new(Vec::new()),
        }
    }
    fn failing() -> Self {
        Self {
            fail: true,
            calls: std::sync::Mutex::new(Vec::new()),
        }
    }
    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl ProcessRunner for Probe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.calls.lock().unwrap().push(spec.clone());
        if self.fail {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: AACS_ERROR.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: serde_json::json!({
                "streams": [{"index": 0, "codec_name": "h264", "codec_type": "video",
                             "width": 1920, "height": 1080}],
                "format": {"duration": "300.000000"},
                "chapters": []
            })
            .to_string(),
            ..Default::default()
        })
    }

    fn spawn(
        &self,
        _: &CommandSpec,
        _: Box<dyn FnMut(&str) + Send + 'static>,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

fn disc(name: &str, with_key: bool) -> (PathBuf, PathBuf) {
    let d =
        common::fake_bluray_with_playlists(name, &[("00800.mpls", common::mpls_blob(300, &[]))]);
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::create_dir_all(d.join("BDSVM")).unwrap();
    fs::write(d.join("BDSVM/00000.svm"), b"vm").unwrap();
    let unit = b"bdplus unit";
    fs::write(d.join("AACS/Unit_Key_RO.inf"), unit).unwrap();
    let keydb = d.join("KEYDB.cfg");
    let id = {
        use sha1::{Digest, Sha1};
        Sha1::digest(unit)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let line = if with_key {
        format!("0x{id} = Film | V | 0x00112233445566778899aabbccddeeff\n")
    } else {
        "0x0000000000000000000000000000000000000000 = Other | V | 0x00112233445566778899aabbccddeeff\n".into()
    };
    fs::write(&keydb, line).unwrap();
    (d, keydb)
}

fn app_exe(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let d = common::scratch_dir(&format!(
        "bdplus-app-{name}-{}",
        N.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(d.join("libaacs.dll"), b"x").unwrap();
    fs::write(d.join("libbdplus.dll"), b"x").unwrap();
    d.join("ffprobe.exe")
}

fn analyze(
    runner: &Probe,
    root: &Path,
    keydb: Option<&Path>,
    bdplus_dir: &Path,
    allow_risk: bool,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    let exe = app_exe("probe");
    analyze_source_options(
        runner,
        &exe,
        root,
        &mut |_, _| {},
        &CancelToken::new(),
        &Default::default(),
        &AnalyzeOptions {
            keydb: keydb.map(Path::to_path_buf),
            bdplus_dir: Some(bdplus_dir.to_path_buf()),
            allow_bdplus_risk: allow_risk,
            ..Default::default()
        },
    )
}

fn vm_ready(bdplus_dir: &Path) {
    let vm = bdplus_dir.join("vm0");
    fs::create_dir_all(&vm).unwrap();
    fs::write(vm.join("00000.svm"), b"vm").unwrap();
    fs::write(vm.join("BUDA.xml"), b"<buda/>").unwrap();
}

#[test]
fn detection_needs_a_nonempty_svm() {
    let d = common::scratch_dir("bdplus-detect");
    assert!(!has_bdplus(&d));
    fs::create_dir_all(d.join("BDSVM")).unwrap();
    assert!(!has_bdplus(&d), "empty folder is not BD+");
    fs::write(d.join("BDSVM/00000.svm"), b"").unwrap();
    assert!(!has_bdplus(&d), "empty file is not BD+");
    fs::write(d.join("BDSVM/00000.svm"), b"vm").unwrap();
    assert!(has_bdplus(&d));
    fs::write(d.join("BDSVM/readme.txt"), b"x").unwrap();
    assert!(has_bdplus(&d));
}

#[test]
fn vm_states_distinguish_missing_partial_and_ready() {
    let d = common::scratch_dir("bdplus-vm");
    assert_eq!(vm_state(&d), VmState::Missing);
    fs::create_dir_all(d.join("vm0")).unwrap();
    assert_eq!(vm_state(&d), VmState::Partial);
    fs::write(d.join("vm0/00000.svm"), b"").unwrap();
    assert_eq!(vm_state(&d), VmState::Partial);
    fs::write(d.join("vm0/00000.svm"), b"vm").unwrap();
    assert_eq!(vm_state(&d), VmState::Partial, "BUDA.xml is still missing");
    fs::write(d.join("vm0/BUDA.xml"), b"<buda/>").unwrap();
    assert_eq!(vm_state(&d), VmState::Ready);
}

#[test]
fn table_state_counts_bin_files() {
    let d = common::scratch_dir("bdplus-tables");
    assert_eq!(table_state(&d), TableState::Missing);
    fs::create_dir_all(d.join("convtab")).unwrap();
    assert_eq!(table_state(&d), TableState::Missing);
    fs::write(d.join("convtab/abc.bin"), b"t").unwrap();
    fs::write(d.join("convtab/def.txt"), b"t").unwrap();
    assert_eq!(table_state(&d), TableState::Ready(1));
}

#[test]
fn state_matrix_needs_dll_and_material() {
    let d = common::scratch_dir("bdplus-state");
    let disc_root = common::scratch_dir("bdplus-state-disc");
    assert_eq!(state(&disc_root, &d, true), BdPlusState::None);
    fs::create_dir_all(disc_root.join("BDSVM")).unwrap();
    fs::write(disc_root.join("BDSVM/00000.svm"), b"vm").unwrap();
    assert_eq!(
        state(&disc_root, &d, false),
        BdPlusState::NeededButUnavailable
    );
    assert_eq!(
        state(&disc_root, &d, true),
        BdPlusState::NeededButUnavailable
    );
    fs::create_dir_all(d.join("convtab")).unwrap();
    fs::write(d.join("convtab/abc.bin"), b"t").unwrap();
    assert_eq!(state(&disc_root, &d, true), BdPlusState::TablesReady);
    vm_ready(&d);
    assert_eq!(state(&disc_root, &d, true), BdPlusState::VmReady, "VM wins");
}

#[test]
fn missing_material_is_a_warning_and_flags_titles() {
    let (d, keydb) = disc("bdplus-risk", true);
    let appdata = common::scratch_dir("bdplus-risk-appdata");
    let runner = Probe::new();
    let a = analyze(&runner, &d, Some(&keydb), &appdata, true).unwrap();
    assert_eq!(a.titles.len(), 1);
    assert!(a.titles[0].bdplus_risk);
    assert_eq!(a.bdplus, Some(BdPlusState::NeededButUnavailable));
    assert!(
        a.warnings.iter().any(|w| w.contains("BD+")),
        "{:?}",
        a.warnings
    );
    assert_eq!(runner.calls(), 1);
}

#[test]
fn without_risk_setting_the_analysis_fails() {
    let (d, keydb) = disc("bdplus-strict", true);
    let appdata = common::scratch_dir("bdplus-strict-appdata");
    let runner = Probe::new();
    let err = analyze(&runner, &d, Some(&keydb), &appdata, false).unwrap_err();
    assert!(
        matches!(
            err,
            SourceError::BlurayProtected {
                reason: BlurayProtectionReason::BdPlusMissing,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(runner.calls(), 0, "no point probing");
}

#[test]
fn missing_aacs_key_wins_over_missing_bdplus() {
    let (d, keydb) = disc("bdplus-nokey", false);
    let appdata = common::scratch_dir("bdplus-nokey-appdata");
    let runner = Probe::new();
    let err = analyze(&runner, &d, Some(&keydb), &appdata, false).unwrap_err();
    assert!(
        matches!(
            err,
            SourceError::BlurayProtected {
                reason: BlurayProtectionReason::MissingKey,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn ready_material_removes_the_risk_flag() {
    let (d, keydb) = disc("bdplus-ready", true);
    let appdata = common::scratch_dir("bdplus-ready-appdata");
    vm_ready(&appdata);
    let runner = Probe::new();
    let a = analyze(&runner, &d, Some(&keydb), &appdata, false).unwrap();
    assert_eq!(a.titles.len(), 1);
    assert!(!a.titles[0].bdplus_risk);
    assert_eq!(a.bdplus, Some(BdPlusState::VmReady));
}

#[test]
fn probe_errors_still_win_over_bdplus_risk() {
    let (d, keydb) = disc("bdplus-probe-error", true);
    let appdata = common::scratch_dir("bdplus-probe-error-appdata");
    let runner = Probe::failing();
    let err = analyze(&runner, &d, Some(&keydb), &appdata, true).unwrap_err();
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
}

#[test]
fn plain_discs_report_no_bdplus_state() {
    let d = common::fake_bluray_with_playlists(
        "bdplus-plain",
        &[("00800.mpls", common::mpls_blob(300, &[]))],
    );
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/Unit_Key_RO.inf"), vec![0u8; 8]).unwrap();
    let appdata = common::scratch_dir("bdplus-plain-appdata");
    let runner = Probe::new();
    let a = analyze(&runner, &d, None, &appdata, false).unwrap();
    assert_eq!(a.bdplus, Some(BdPlusState::None));
    assert!(!a.titles[0].bdplus_risk);
}

#[test]
fn export_support_prepends_the_app_folder() {
    let exe = app_exe("support");
    let cmd = plattenbau_core::bluray::bdplus::with_support(CommandSpec::new("ffmpeg"), &exe);
    let path = cmd
        .env
        .iter()
        .find(|(k, _)| k == "PATH")
        .map(|(_, v)| v.to_string_lossy().into_owned())
        .expect("PATH");
    assert!(path.starts_with(&*exe.parent().unwrap().to_string_lossy()));
}

fn svm_header(year: u16, month: u8, day: u8) -> Vec<u8> {
    let mut v = vec![0u8; 0x18];
    v[..8].copy_from_slice(b"BDSVM_CC");
    v[0x0d..0x0f].copy_from_slice(&year.to_be_bytes());
    v[0x0f] = month;
    v[0x10] = day;
    v[0x14..0x18].copy_from_slice(&0x18u32.to_be_bytes());
    v
}

#[test]
fn reads_the_bdplus_generation_from_the_svm_header() {
    use plattenbau_core::bluray::bdplus::{generation_note, read_code};
    let dir = common::scratch_dir("bdplus-code");
    // (year, month, day, generation, note expected)
    let cases = [
        (2007, 6, 8, 1, false),
        (2007, 12, 20, 2, false),
        (2008, 4, 14, 3, false),
        (2008, 8, 22, 4, true),
        (2011, 11, 16, 13, true),
        (2013, 1, 25, 15, true),
        (2013, 4, 30, 16, true),
        (2013, 5, 1, 16, true),
        (2007, 6, 7, 0, false),
    ];
    for (i, (y, m, d, generation, note)) in cases.into_iter().enumerate() {
        let p = dir.join(format!("{i}.svm"));
        fs::write(&p, svm_header(y, m, d)).unwrap();
        let code = read_code(&p).expect("header parses");
        assert_eq!(code.generation, generation, "{y}-{m}-{d}");
        assert_eq!((code.year, code.month, code.day), (y, m, d));
        let newer = (y, m, d) > (2013, 4, 30);
        assert_eq!(code.newer_than_table, newer, "{y}-{m}-{d}");
        assert_eq!(code.date, y as u32 * 10_000 + m as u32 * 100 + d as u32);
        assert_eq!(generation_note(&code).is_some(), note, "{y}-{m}-{d}");
    }
    // Gen 16 note mentions the table end for newer dates.
    let code = read_code(&dir.join("7.svm")).unwrap();
    assert!(generation_note(&code).unwrap().contains("2013-04-30"));
    let code = read_code(&dir.join("3.svm")).unwrap();
    assert!(generation_note(&code).unwrap().contains("Generation 4"));

    fs::write(dir.join("month.svm"), svm_header(2010, 13, 1)).unwrap();
    assert!(read_code(&dir.join("month.svm")).is_none());
    fs::write(dir.join("feb.svm"), svm_header(2011, 2, 30)).unwrap();
    assert!(read_code(&dir.join("feb.svm")).is_none());
    fs::write(dir.join("short.svm"), b"BDSVM_CC").unwrap();
    assert!(read_code(&dir.join("short.svm")).is_none());
    let mut no_magic = svm_header(2013, 1, 25);
    no_magic[..8].copy_from_slice(b"XXXXXXXX");
    fs::write(dir.join("nomagic.svm"), no_magic).unwrap();
    assert_eq!(read_code(&dir.join("nomagic.svm")).unwrap().generation, 15);
}

#[test]
fn analysis_reports_the_bdplus_generation() {
    let (d, keydb) = disc("bdplus-gen", true);
    fs::write(d.join("BDSVM/00000.svm"), svm_header(2008, 8, 22)).unwrap();
    let app = common::scratch_dir("bdplus-gen-app");
    vm_ready(&app);
    let a = analyze(&Probe::new(), &d, Some(&keydb), &app, true).unwrap();
    let code = a.bdplus_code.expect("code in analysis");
    assert_eq!(code.generation, 4);
    assert_eq!(code.date, 20_080_822);
    assert!(
        a.warnings
            .iter()
            .any(|w| w.contains("BD+ Generation 4") && w.contains("2008-08-22")),
        "{:?}",
        a.warnings
    );
    // Gen 1–3 need no warning.
    let (d, keydb) = disc("bdplus-gen2", true);
    fs::write(d.join("BDSVM/00000.svm"), svm_header(2007, 12, 20)).unwrap();
    let app = common::scratch_dir("bdplus-gen2-app");
    vm_ready(&app);
    let a = analyze(&Probe::new(), &d, Some(&keydb), &app, true).unwrap();
    assert_eq!(a.bdplus_code.unwrap().generation, 2);
    assert!(!a.warnings.iter().any(|w| w.contains("BD+ Generation")));
}
