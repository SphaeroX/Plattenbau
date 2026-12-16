mod common;

use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{
    SourceError, SourceKind, analyze_source, detect_source, read_title_count,
};

const DVD_VR_MESSAGE: &str = "DVD-VR-Aufnahme erkannt (DVD_RTAV/VR_MANGR.IFO). DVD-VR wird noch nicht unterstützt: Titel und Schnitte stehen in der VR-IFO, und CPRM-verschlüsselte Aufnahmen lassen sich nur am Laufwerk entschlüsseln. Bitte die Disc mit einem dafür geeigneten Programm sichern.";

struct CountingRunner {
    calls: AtomicUsize,
    recorded: Mutex<Vec<Vec<String>>>,
}

impl CountingRunner {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
            recorded: Mutex::new(Vec::new()),
        }
    }
}

impl ProcessRunner for CountingRunner {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.recorded.lock().unwrap().push(spec.args_lossy());
        Ok(ProcessOutput::default())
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

fn dvd_vr_dir(name: &str) -> std::path::PathBuf {
    let d = common::scratch_dir(name);
    fs::create_dir_all(d.join("DVD_RTAV")).unwrap();
    fs::write(d.join("DVD_RTAV/VR_MANGR.IFO"), b"").unwrap();
    d
}

fn analyze(
    runner: &dyn ProcessRunner,
    path: &Path,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    analyze_source(
        runner,
        Path::new("ffprobe"),
        path,
        &mut |_, _| {},
        &CancelToken::new(),
    )
}

#[test]
fn detects_folder_containing_video_ts() {
    let d = common::scratch_dir("detect-parent");
    fs::create_dir_all(d.join("VIDEO_TS")).unwrap();
    fs::write(d.join("VIDEO_TS/VIDEO_TS.IFO"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::DvdFolder { root: d.clone() }
    );
}

#[test]
fn detects_video_ts_folder_itself() {
    let d = common::scratch_dir("detect-self");
    let vt = d.join("VIDEO_TS");
    fs::create_dir_all(&vt).unwrap();
    fs::write(vt.join("VIDEO_TS.IFO"), b"x").unwrap();
    assert_eq!(
        detect_source(&vt).unwrap(),
        SourceKind::DvdFolder { root: d.clone() }
    );
}

#[test]
fn detects_iso_file() {
    let d = common::scratch_dir("detect-iso");
    let iso = d.join("DOCTOR_WHO_S1_D1.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[100..108].copy_from_slice(b"VIDEO_TS");
    fs::write(&iso, bytes).unwrap();
    assert_eq!(
        detect_source(&iso).unwrap(),
        SourceKind::DvdIso { path: iso }
    );
}

#[test]
fn detects_media_files_sorted() {
    let d = common::scratch_dir("detect-mkv");
    for n in ["b.mkv", "a.mkv", "notes.txt", "c.MP4"] {
        fs::write(d.join(n), b"x").unwrap();
    }
    match detect_source(&d).unwrap() {
        SourceKind::MediaFiles { files } => {
            let names: Vec<_> = files
                .iter()
                .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, vec!["a.mkv", "b.mkv", "c.MP4"]);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn empty_folder_is_a_clear_error() {
    let d = common::scratch_dir("detect-empty");
    let err = detect_source(&d).unwrap_err();
    assert!(matches!(err, SourceError::Unsupported(_)));
    assert!(err.to_string().contains("Keine DVD"), "{err}");
}

#[test]
fn missing_path_is_a_clear_error() {
    let err = detect_source(std::path::Path::new("Z:/gibt/es/nicht")).unwrap_err();
    assert!(matches!(err, SourceError::NotFound(_)));
}

#[test]
fn reads_title_count_from_video_ts_ifo() {
    let bytes = include_bytes!("fixtures/dvd/vmg_7_titles.ifo");
    assert_eq!(read_title_count(bytes).unwrap(), 7);
}

#[test]
fn rejects_non_ifo_bytes() {
    assert!(read_title_count(b"not an ifo file").is_err());
    let mut bad = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    bad.truncate(100);
    assert!(read_title_count(&bad).is_err());
}

#[test]
fn detects_dvd_vr_folder() {
    let d = dvd_vr_dir("dvdvr-detect");
    let kind = detect_source(&d).unwrap();
    assert_eq!(kind, SourceKind::DvdVr { root: d.clone() });
    assert_eq!(kind.to_string(), "DVD-VR-Aufnahme");
}

#[test]
fn dvd_vr_analysis_is_rejected_with_the_plain_message_and_no_runner_call() {
    let d = dvd_vr_dir("dvdvr-analyze");
    let runner = CountingRunner::new();
    let err = analyze(&runner, &d).unwrap_err();
    assert!(matches!(err, SourceError::DvdVr), "{err:?}");
    assert_eq!(err.to_string(), DVD_VR_MESSAGE);
    assert_eq!(runner.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn dvd_video_wins_over_dvd_vr() {
    let d = dvd_vr_dir("dvdvr-plus-dvd");
    fs::create_dir_all(d.join("VIDEO_TS")).unwrap();
    fs::write(d.join("VIDEO_TS/VIDEO_TS.IFO"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::DvdFolder { root: d.clone() }
    );
}

#[test]
fn dvd_rtav_without_ifo_stays_unsupported() {
    let d = common::scratch_dir("dvdvr-no-ifo");
    fs::create_dir_all(d.join("DVD_RTAV")).unwrap();
    assert!(matches!(
        detect_source(&d).unwrap_err(),
        SourceError::Unsupported(_)
    ));
}

#[test]
fn dvd_vr_names_are_case_insensitive() {
    let d = common::scratch_dir("dvdvr-lowercase");
    fs::create_dir_all(d.join("dvd_rtav")).unwrap();
    fs::write(d.join("dvd_rtav/vr_mangr.ifo"), b"").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::DvdVr { root: d.clone() }
    );
}

#[test]
fn iso_with_dvd_vr_marker_gives_the_same_message_without_runner_call() {
    let iso = common::write_iso_blob("dvdvr-iso", &[b"DVD_RTAV"]);
    assert_eq!(plattenbau_core::bluray::iso_markers(&iso), Some("dvdvr"));
    let runner = CountingRunner::new();
    let err = analyze(&runner, &iso).unwrap_err();
    assert!(matches!(err, SourceError::DvdVr), "{err:?}");
    assert_eq!(err.to_string(), DVD_VR_MESSAGE);
    assert_eq!(runner.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn dvd_marker_wins_over_dvd_vr_on_mixed_iso() {
    let iso = common::write_iso_blob("dvdvr-mixed-iso", &[b"DVD_RTAV", b"VIDEO_TS"]);
    assert_eq!(
        detect_source(&iso).unwrap(),
        SourceKind::DvdIso { path: iso.clone() }
    );
}
