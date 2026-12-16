mod common;

use std::fs;
use std::path::PathBuf;

use std::sync::Mutex;

use plattenbau_core::bluray::bdav;
use plattenbau_core::bluray::makemkv::Backend;
use plattenbau_core::process::{
    CancelToken, CommandSpec, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{
    AnalyzeOptions, FlagRules, SourceError, SourceKind, TitleInput, analyze_source,
    analyze_source_options, detect_source,
};

struct FakeProbe {
    calls: Mutex<Vec<Vec<String>>>,
    duration_secs: f64,
}

impl FakeProbe {
    fn new() -> Self {
        Self::with_duration(12.5)
    }

    fn with_duration(duration_secs: f64) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            duration_secs,
        }
    }

    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn last_input(&self) -> String {
        self.calls
            .lock()
            .unwrap()
            .last()
            .and_then(|a| a.last().cloned())
            .unwrap_or_default()
    }
}

impl ProcessRunner for FakeProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(args.clone());
        let duration = self.duration_secs;
        let json = serde_json::json!({
            "streams": [
                {
                    "index": 0,
                    "codec_name": "h264",
                    "codec_type": "video",
                    "width": 1920,
                    "height": 1080,
                    "sample_aspect_ratio": "1:1",
                    "display_aspect_ratio": "16:9",
                    "field_order": "progressive",
                    "r_frame_rate": "25/1"
                }
            ],
            "chapters": [
                { "id": 0, "start_time": "0.000000", "end_time": format!("{duration:.6}") }
            ],
            "format": { "format_name": "mpegts", "duration": duration.to_string() }
        });
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: json.to_string(),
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

#[test]
fn detects_bdav_root_with_index_bdav() {
    let d = common::scratch_dir("bdav-detect-root");
    fs::create_dir_all(d.join("BDAV")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::Bdav { root: d.clone() }
    );
}

#[test]
fn detects_bdav_with_playlist_and_stream() {
    let d = common::scratch_dir("bdav-detect-playlist-stream");
    fs::create_dir_all(d.join("BDAV/PLAYLIST")).unwrap();
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::Bdav { root: d.clone() }
    );
}

#[test]
fn selecting_bdav_subfolder_uses_parent_as_root() {
    let d = common::scratch_dir("bdav-detect-sub");
    let bdav_dir = d.join("BDAV");
    fs::create_dir_all(&bdav_dir).unwrap();
    fs::write(bdav_dir.join("index.bdav"), b"x").unwrap();
    assert_eq!(
        detect_source(&bdav_dir).unwrap(),
        SourceKind::Bdav { root: d.clone() }
    );
}

#[test]
fn detects_avchd_83_names() {
    let d = common::scratch_dir("avchd-detect-83");
    fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    fs::write(d.join("BDMV/INDEX.BDM"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::Avchd { root: d.clone() }
    );
}

#[test]
fn normal_bdmv_stays_bluray_folder() {
    let d = common::scratch_dir("bdav-detect-bdmv");
    fs::create_dir_all(d.join("BDMV")).unwrap();
    fs::write(d.join("BDMV/index.bdmv"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::BlurayFolder { root: d.clone() }
    );
}

#[test]
fn clips_are_sorted_numerically() {
    let d = common::scratch_dir("bdav-clips-numeric");
    let stream = d.join("BDAV/STREAM");
    fs::create_dir_all(&stream).unwrap();
    for n in ["10.m2ts", "2.m2ts", "1.m2ts", "100000.m2ts"] {
        fs::write(stream.join(n), b"x").unwrap();
    }
    let names: Vec<String> = bdav::clips(&d)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["1.m2ts", "2.m2ts", "10.m2ts", "100000.m2ts"]);
}

#[test]
fn clips_include_avchd_mts() {
    let d = common::scratch_dir("bdav-clips-mts");
    let stream = d.join("BDMV/STREAM");
    fs::create_dir_all(&stream).unwrap();
    fs::write(d.join("BDMV/INDEX.BDM"), b"x").unwrap();
    for n in ["00002.MTS", "00001.mts", "00003.m2ts"] {
        fs::write(stream.join(n), b"x").unwrap();
    }
    let names: Vec<String> = bdav::clips(&d)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["00001.mts", "00002.MTS", "00003.m2ts"]);
}

#[test]
fn clips_ignore_non_numeric_and_other_files() {
    let d = common::scratch_dir("bdav-clips-ignore");
    let stream = d.join("BDAV/STREAM");
    fs::create_dir_all(&stream).unwrap();
    for n in ["00001.m2ts", "notanumber.m2ts", "notes.txt", "00002.MPLS"] {
        fs::write(stream.join(n), b"x").unwrap();
    }
    let names: Vec<String> = bdav::clips(&d)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["00001.m2ts"]);
}

#[test]
fn clips_without_stream_folder_is_empty() {
    let d = common::scratch_dir("bdav-clips-empty");
    assert!(bdav::clips(&d).is_empty());
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    assert!(bdav::clips(&d).is_empty());
}

#[test]
fn concat_list_escapes_quotes_spaces_and_unicode() {
    // Plattformunabhängig absolute Basis (unter Windows ist `/tmp` nicht absolut).
    let base = std::env::temp_dir();
    let clips = vec![
        base.join("Mein 'Clip' 1 – Über.m2ts"),
        base.join("zweiter Clip.m2ts"),
    ];
    let list = bdav::concat_list(&clips);
    let b = base.to_string_lossy();
    assert_eq!(
        list,
        format!(
            "file '{}'\nfile '{}'\n",
            base.join("Mein '\\''Clip'\\'' 1 – Über.m2ts")
                .to_string_lossy(),
            base.join("zweiter Clip.m2ts").to_string_lossy()
        )
    );
    assert!(list.contains(b.as_ref()), "{list}");
}

#[test]
fn concat_list_uses_absolute_paths() {
    let list = bdav::concat_list(&[PathBuf::from("rel clip.m2ts")]);
    let line = list.lines().next().unwrap();
    let path = line
        .strip_prefix("file '")
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or_else(|| panic!("{line}"));
    assert!(std::path::Path::new(path).is_absolute(), "{line}");
    let cwd = std::env::current_dir().unwrap().display().to_string();
    assert!(line.contains(&cwd), "{line}");
}

#[test]
fn is_encrypted_detects_each_marker() {
    let d = common::scratch_dir("bdav-enc-mkb");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/MKB_RW.inf"), b"x").unwrap();
    assert!(bdav::is_encrypted(&d));

    let d = common::scratch_dir("bdav-enc-unit");
    fs::create_dir_all(d.join("AACS/AACS_av")).unwrap();
    fs::write(d.join("AACS/AACS_av/Unit_Key_RW.inf"), b"x").unwrap();
    assert!(bdav::is_encrypted(&d));

    let d = common::scratch_dir("bdav-enc-aacs-av-dir");
    fs::create_dir_all(d.join("AACS/AACS_av")).unwrap();
    assert!(bdav::is_encrypted(&d));

    let d = common::scratch_dir("bdav-enc-root-aacs-av");
    fs::create_dir_all(d.join("AACS_av")).unwrap();
    fs::write(d.join("AACS_av/Unit_Key_RW.inf"), b"x").unwrap();
    assert!(bdav::is_encrypted(&d));

    let d = common::scratch_dir("bdav-enc-cci");
    fs::create_dir_all(d.join("BDAV")).unwrap();
    fs::write(d.join("BDAV/CPSUnit00001.cci"), b"x").unwrap();
    assert!(bdav::is_encrypted(&d));

    let d = common::scratch_dir("bdav-enc-none");
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    assert!(!bdav::is_encrypted(&d));
}

#[test]
fn warning_texts_are_plain_german() {
    assert!(bdav::BDAV_WARNING.contains("BDAV (Recorder-Aufnahme) erkannt"));
    assert!(bdav::BDAV_WARNING.contains("Clipfolge"));
    assert!(bdav::BDAV_ENCRYPTED_WARNING.contains("AACS-recordable"));
    assert!(bdav::BDAV_ENCRYPTED_WARNING.contains("MakeMKV"));
}

#[test]
fn unencrypted_bdav_becomes_one_title_with_clip_sequence() {
    let d = common::scratch_dir("bdav-analyze-ok");
    let stream = d.join("BDAV/STREAM");
    fs::create_dir_all(&stream).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    for n in ["10.m2ts", "2.m2ts", "1.m2ts", "notes.txt"] {
        fs::write(stream.join(n), b"x").unwrap();
    }
    let runner = FakeProbe::new();
    let a = analyze_source(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.kind, "bdav");
    assert_eq!(a.path, d);
    assert_eq!(a.titles.len(), 1);
    let title = &a.titles[0];
    assert_eq!(title.number, 1);
    assert!((title.duration_secs - 12.5).abs() < 1e-6);
    assert!(title.chapters.is_empty(), "BDAV has no chapters");
    assert_eq!(title.video.as_ref().unwrap().width, 1920);
    let expected: Vec<PathBuf> = ["1.m2ts", "2.m2ts", "10.m2ts"]
        .iter()
        .map(|n| stream.join(n))
        .collect();
    assert_eq!(title.input, TitleInput::BluraySegments { files: expected });
    assert!(
        a.warnings
            .iter()
            .filter(|w| w.as_str() == bdav::BDAV_WARNING)
            .count()
            == 1,
        "{:?}",
        a.warnings
    );
    let input = runner.last_input();
    assert!(input.starts_with("concat:"), "{input}");
    let pos1 = input.find("1.m2ts").unwrap();
    let pos2 = input.find("2.m2ts").unwrap();
    let pos10 = input.find("10.m2ts").unwrap();
    assert!(pos1 < pos2 && pos2 < pos10, "{input}");
}

#[test]
fn encrypted_bdav_is_rejected_with_makemkv_hint() {
    let d = common::scratch_dir("bdav-analyze-encrypted");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/MKB_RW.inf"), b"x").unwrap();
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    fs::write(d.join("BDAV/STREAM/00001.m2ts"), b"x").unwrap();
    let runner = FakeProbe::new();
    let err = analyze_source(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("MakeMKV"), "{err}");
    assert!(matches!(err, SourceError::BdavEncrypted));
    assert_eq!(runner.calls(), 0, "no decryption attempt");
}

#[test]
fn empty_bdav_stream_is_a_clear_error() {
    let d = common::scratch_dir("bdav-analyze-empty");
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    let runner = FakeProbe::new();
    let err = analyze_source(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap_err();
    let text = err.to_string().to_lowercase();
    assert!(text.contains("clipdateien"), "{err}");
    assert!(text.contains("stream"), "{err}");
    assert!(matches!(err, SourceError::BdavNoClips));
    assert_eq!(runner.calls(), 0);
}

const MAKEMKV_ROBOT: &str = "DRV:0,2,999,1,\"HL-DT-ST BD-RE WH16NS40\",\"E:\",\"\"\n\
TINFO:0,2,0,\"Recorder\"\n\
TINFO:0,9,0,\"0:30:00\"\n\
TINFO:0,10,0,\"1000\"\n";

struct FakeMakemkv {
    calls: Mutex<Vec<Vec<String>>>,
    probe_calls: Mutex<u32>,
}

impl FakeMakemkv {
    fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            probe_calls: Mutex::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl ProcessRunner for FakeMakemkv {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.calls.lock().unwrap().push(spec.args_lossy());
        if spec.program.to_string_lossy().contains("ffprobe") {
            *self.probe_calls.lock().unwrap() += 1;
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "ffprobe should not be used".into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: MAKEMKV_ROBOT.into(),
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

fn avchd_root(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    fs::create_dir_all(d.join("BDMV/STREAM")).unwrap();
    fs::write(d.join("BDMV/INDEX.BDM"), b"x").unwrap();
    d
}

#[test]
fn avchd_short_clips_fall_back_to_clip_sequence_with_warning() {
    let d = avchd_root("avchd-short");
    fs::write(
        d.join("BDMV/PLAYLIST/00800.MPL"),
        common::mpls_blob(60, &[]),
    )
    .unwrap();
    for n in ["00010.MTS", "00002.mts"] {
        fs::write(d.join("BDMV/STREAM").join(n), b"x").unwrap();
    }
    let runner = FakeProbe::new();
    let a = analyze_source(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.kind, "avchd");
    assert_eq!(a.titles.len(), 1);
    let title = &a.titles[0];
    assert!(title.chapters.is_empty(), "clip sequence has no chapters");
    let expected: Vec<PathBuf> = ["00002.mts", "00010.MTS"]
        .iter()
        .map(|n| d.join("BDMV/STREAM").join(n))
        .collect();
    assert_eq!(title.input, TitleInput::BluraySegments { files: expected });
    assert!(
        a.warnings.iter().any(|w| w == bdav::AVCHD_WARNING),
        "{:?}",
        a.warnings
    );
    let input = runner.last_input();
    assert!(input.starts_with("concat:"), "{input}");
    let pos2 = input.find("00002.mts").unwrap();
    let pos10 = input.find("00010.MTS").unwrap();
    assert!(pos2 < pos10, "{input}");
}

#[test]
fn avchd_long_clips_use_the_normal_bluray_path_without_clip_warning() {
    let d = avchd_root("avchd-long");
    fs::write(
        d.join("BDMV/PLAYLIST/00800.MPL"),
        common::mpls_blob(300, &[]),
    )
    .unwrap();
    let runner = FakeProbe::with_duration(300.0);
    let a = analyze_source(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.kind, "avchd");
    assert_eq!(a.titles.len(), 1);
    assert!(
        matches!(a.titles[0].input, TitleInput::BlurayTitle { .. }),
        "{:?}",
        a.titles[0].input
    );
    assert!(a.titles[0].duration_secs >= 180.0);
    assert!(
        !a.warnings.iter().any(|w| w.contains("AVCHD-Kurzclips")),
        "{:?}",
        a.warnings
    );
    let input = runner.last_input();
    assert!(input.starts_with("bluray:"), "{input}");
}

#[test]
fn avchd_without_clips_is_a_clear_error() {
    let d = common::scratch_dir("avchd-no-clips");
    fs::create_dir_all(d.join("BDMV")).unwrap();
    fs::write(d.join("BDMV/INDEX.BDM"), b"x").unwrap();
    let runner = FakeProbe::new();
    let err = analyze_source(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap_err();
    let text = err.to_string().to_lowercase();
    assert!(text.contains("clipdateien"), "{err}");
    assert!(text.contains("stream"), "{err}");
    assert!(matches!(err, SourceError::BdavNoClips));
    assert_eq!(runner.calls(), 0);
}

#[test]
fn encrypted_bdav_with_makemkv_backend_uses_makemkv() {
    let d = common::scratch_dir("bdav-makemkv-backend");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/MKB_RW.inf"), b"x").unwrap();
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    fs::write(d.join("BDAV/STREAM/00001.m2ts"), b"x").unwrap();
    let exe_dir = common::scratch_dir("bdav-makemkv-bin");
    let exe = exe_dir.join("makemkvcon64.exe");
    fs::write(&exe, b"x").unwrap();
    let runner = FakeMakemkv::new();
    let options = AnalyzeOptions {
        backend: Backend::Makemkv,
        makemkv_exe: Some(exe),
        ..Default::default()
    };
    let a = analyze_source_options(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap();
    assert_eq!(a.kind, "bdav");
    assert_eq!(a.titles.len(), 1);
    assert!(matches!(a.titles[0].input, TitleInput::MakeMkvTitle { .. }));
    assert!(
        a.warnings.iter().any(|w| w.contains("BDAV über MakeMKV")),
        "{:?}",
        a.warnings
    );
    assert_eq!(*runner.probe_calls.lock().unwrap(), 0);
}

#[test]
fn makemkv_backend_without_binary_warns_and_keeps_normal_bdav_handling() {
    let d = common::scratch_dir("bdav-makemkv-missing");
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    fs::write(d.join("BDAV/STREAM/00001.m2ts"), b"x").unwrap();
    let runner = FakeProbe::new();
    let options = AnalyzeOptions {
        backend: Backend::Makemkv,
        makemkv_exe: None,
        ..Default::default()
    };
    let a = analyze_source_options(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap();
    assert_eq!(a.kind, "bdav");
    assert_eq!(a.titles.len(), 1);
    assert!(matches!(
        a.titles[0].input,
        TitleInput::BluraySegments { .. }
    ));
    assert!(
        a.warnings
            .iter()
            .any(|w| w.contains("MakeMKV nicht gefunden")),
        "{:?}",
        a.warnings
    );
    assert!(
        a.warnings.iter().any(|w| w == bdav::BDAV_WARNING),
        "{:?}",
        a.warnings
    );
}

#[test]
fn encrypted_bdav_with_makemkv_backend_without_binary_stays_rejected() {
    let d = common::scratch_dir("bdav-makemkv-missing-enc");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/MKB_RW.inf"), b"x").unwrap();
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    fs::write(d.join("BDAV/STREAM/00001.m2ts"), b"x").unwrap();
    let runner = FakeProbe::new();
    let options = AnalyzeOptions {
        backend: Backend::Makemkv,
        makemkv_exe: None,
        ..Default::default()
    };
    let err = analyze_source_options(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap_err();
    assert!(matches!(err, SourceError::BdavEncrypted));
    assert_eq!(runner.calls(), 0);
}

#[test]
fn auto_backend_does_not_try_makemkv_for_bdav() {
    let d = common::scratch_dir("bdav-auto-no-makemkv");
    fs::create_dir_all(d.join("AACS")).unwrap();
    fs::write(d.join("AACS/MKB_RW.inf"), b"x").unwrap();
    fs::create_dir_all(d.join("BDAV/STREAM")).unwrap();
    fs::write(d.join("BDAV/index.bdav"), b"x").unwrap();
    fs::write(d.join("BDAV/STREAM/00001.m2ts"), b"x").unwrap();
    let exe_dir = common::scratch_dir("bdav-auto-bin");
    let exe = exe_dir.join("makemkvcon64.exe");
    fs::write(&exe, b"x").unwrap();
    let runner = FakeMakemkv::new();
    let options = AnalyzeOptions {
        backend: Backend::Auto,
        makemkv_exe: Some(exe),
        ..Default::default()
    };
    let err = analyze_source_options(
        &runner,
        std::path::Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
        &FlagRules::default(),
        &options,
    )
    .unwrap_err();
    assert!(matches!(err, SourceError::BdavEncrypted));
    assert_eq!(runner.calls(), 0, "no silent MakeMKV attempt");
}
