mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner, SystemRunner,
};
use plattenbau_core::source::{
    TitleInput, analyze_source, normalize_lang, parse_probe, probe_command,
};

const DVD_JSON: &str = include_str!("fixtures/ffprobe/dvd_title.json");
const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");

#[test]
fn parses_dvd_title_probe() {
    let p = parse_probe(DVD_JSON).unwrap();
    assert!((p.duration_secs - 2688.48).abs() < 0.01);
    assert_eq!(p.chapters.len(), 3);
    assert!((p.chapters[1].start_secs - 420.0).abs() < 0.01);
    let v = p.video.unwrap();
    assert_eq!((v.width, v.height), (720, 576));
    assert_eq!(v.display_aspect.as_deref(), Some("16:9"));
    assert_eq!(v.interlaced, Some(true));
    assert!((v.fps - 25.0).abs() < 0.01);
    assert_eq!(p.audio.len(), 2);
    assert_eq!(p.audio[0].lang, "ger");
    assert_eq!(p.audio[1].channels, 6);
    assert_eq!(p.audio[1].stream_index, 2);
    assert_eq!(p.subtitles.len(), 2);
    assert_eq!(p.subtitles[0].codec, "dvd_subtitle");
    assert!(p.subtitles[1].forced);
}

#[test]
fn parses_mkv_probe_and_normalizes_languages() {
    let p = parse_probe(MKV_JSON).unwrap();
    assert!((p.duration_secs - 1500.5).abs() < 0.01);
    assert_eq!(p.video.as_ref().unwrap().interlaced, Some(false));
    assert!((p.video.as_ref().unwrap().fps - 23.976).abs() < 0.01);
    assert_eq!(p.audio[0].lang, "ger");
    assert_eq!(p.audio[0].title.as_deref(), Some("Deutsch"));
    assert_eq!(p.audio[1].lang, "und");
    assert_eq!(p.subtitles[0].lang, "eng");
}

#[test]
fn invalid_json_is_an_error() {
    assert!(parse_probe("{ nope").is_err());
}

#[test]
fn language_normalization() {
    assert_eq!(normalize_lang(Some("de")), "ger");
    assert_eq!(normalize_lang(Some("deu")), "ger");
    assert_eq!(normalize_lang(Some("EN")), "eng");
    assert_eq!(normalize_lang(Some("fra")), "fre");
    assert_eq!(normalize_lang(None), "und");
    assert_eq!(normalize_lang(Some("")), "und");
    assert_eq!(normalize_lang(Some("jpn")), "jpn");
}

#[test]
fn probe_command_for_dvd_title_uses_dvdvideo_demuxer() {
    let input = TitleInput::DvdTitle {
        path: PathBuf::from("E:\\"),
        title: 3,
    };
    let a = probe_command(Path::new("ffprobe"), &input).args_lossy();
    let pos = a.iter().position(|x| x == "-f").unwrap();
    assert_eq!(a[pos + 1], "dvdvideo");
    assert!(a.windows(2).any(|w| w[0] == "-title" && w[1] == "3"));
    assert_eq!(a.last().unwrap(), "E:\\");
}

/// Fake ffprobe answering DVD title probes; titles above `count` fail like the real demuxer.
struct FakeProbe {
    durations: Vec<f64>,
    calls: Mutex<u32>,
}

impl ProcessRunner for FakeProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        *self.calls.lock().unwrap() += 1;
        let a = spec.args_lossy();
        let t: usize = a
            .windows(2)
            .find(|w| w[0] == "-title")
            .map(|w| w[1].parse().unwrap())
            .unwrap();
        if t == 0 || t > self.durations.len() {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "Title not found".into(),
                ..Default::default()
            });
        }
        let json = DVD_JSON.replace("2688.480000", &format!("{:.6}", self.durations[t - 1]));
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: json,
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

#[test]
fn analyzes_dvd_folder_using_ifo_title_count_and_reports_progress() {
    let d = common::scratch_dir("analyze-dvd");
    let disc = d.join("DOCTOR_WHO_S1_D1");
    std::fs::create_dir_all(disc.join("VIDEO_TS")).unwrap();
    let mut ifo = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    ifo[2049] = 3; // three titles
    std::fs::write(disc.join("VIDEO_TS/VIDEO_TS.IFO"), ifo).unwrap();
    let runner = FakeProbe {
        durations: vec![2688.0, 2671.0, 12.0],
        calls: Mutex::new(0),
    };
    let mut progress = vec![];
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |done, total| progress.push((done, total)),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.name, "DOCTOR_WHO_S1_D1");
    assert_eq!(a.titles.len(), 3);
    assert_eq!(a.titles[2].number, 3);
    assert!(matches!(
        a.titles[0].input,
        TitleInput::DvdTitle { title: 1, .. }
    ));
    assert_eq!(*runner.calls.lock().unwrap(), 3);
    assert_eq!(progress.last(), Some(&(3, 3)));
    // the 12-second title is flagged and not selected
    assert!(!a.titles[2].selected);
    assert!(a.titles[0].selected);
}

#[test]
fn analyzes_iso_by_probing_until_a_title_is_missing() {
    let d = common::scratch_dir("analyze-iso");
    let iso = d.join("DISC.iso");
    std::fs::write(&iso, b"x").unwrap();
    let runner = FakeProbe {
        durations: vec![100.0, 200.0],
        calls: Mutex::new(0),
    };
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &iso,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.titles.len(), 2);
    assert_eq!(*runner.calls.lock().unwrap(), 3);
}

#[test]
fn cancelled_analysis_stops() {
    let d = common::scratch_dir("analyze-cancel");
    let iso = d.join("DISC.iso");
    std::fs::write(&iso, b"x").unwrap();
    let runner = FakeProbe {
        durations: vec![100.0; 10],
        calls: Mutex::new(0),
    };
    let token = CancelToken::new();
    token.cancel();
    let err =
        analyze_source(&runner, Path::new("ffprobe"), &iso, &mut |_, _| {}, &token).unwrap_err();
    assert!(err.to_string().contains("abgebrochen"));
}

#[test]
fn analyzes_real_mkv_folder_with_ffprobe() {
    let d = common::scratch_dir("analyze-mkv");
    let a = common::generate_video(&common::VideoSpec {
        sub_langs: vec!["ger", "eng"],
        ..Default::default()
    });
    let b = common::generate_video(&common::VideoSpec {
        audio_langs: vec!["eng"],
        chapters: 0,
        ..Default::default()
    });
    std::fs::copy(&a, d.join("01.mkv")).unwrap();
    std::fs::copy(&b, d.join("02.mkv")).unwrap();
    let probe = common::ffmpeg_paths().ffprobe;
    let r = analyze_source(
        &SystemRunner,
        &probe,
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(r.titles.len(), 2);
    let t1 = &r.titles[0];
    assert!((t1.duration_secs - 6.0).abs() < 0.5);
    assert_eq!(t1.chapters.len(), 3);
    assert_eq!(
        t1.audio.iter().map(|x| x.lang.as_str()).collect::<Vec<_>>(),
        vec!["ger", "eng"]
    );
    assert_eq!(t1.subtitles.len(), 2);
    assert_eq!(r.titles[1].audio.len(), 1);
    assert!(matches!(&r.titles[1].input, TitleInput::File { path } if path.ends_with("02.mkv")));
}
