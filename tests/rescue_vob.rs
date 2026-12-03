//! Task_34: a rescued DVD title is a plain VOB (MPEG-PS). Its streams come in
//! another order than from the `dvdvideo` demuxer, so tracks are addressed by
//! their MPEG stream id (`-map 0:i:0x80`), which both demuxers share.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::export::{remux_command, stage_command};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner, SystemRunner,
};
use plattenbau_core::source::{AudioTrack, SubtitleTrack, Title, TitleInput, analyze_source};
use plattenbau_core::tracks::TrackSelection;

const JSON: &str = r#"{
  "format": {"duration": "1500.000000"},
  "chapters": [],
  "streams": [
    {"index": 0, "id": "0x1e0", "codec_type": "video", "codec_name": "mpeg2video", "width": 720, "height": 576, "avg_frame_rate": "25/1"},
    {"index": 1, "id": "0x80", "codec_type": "audio", "codec_name": "ac3", "channels": 6, "tags": {"language": "de"}},
    {"index": 2, "id": "0x81", "codec_type": "audio", "codec_name": "ac3", "channels": 2, "tags": {"language": "en"}},
    {"index": 3, "id": "0x20", "codec_type": "subtitle", "codec_name": "dvd_subtitle", "tags": {"language": "de"}}
  ]
}"#;

struct Probe;

impl ProcessRunner for Probe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        let t = a
            .windows(2)
            .find(|w| w[0] == "-title")
            .map(|w| w[1].clone());
        if t.as_deref() != Some("1") {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: "Title not found".into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: JSON.into(),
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
fn analyse_merkt_sich_die_stream_ids() {
    let d = common::scratch_dir("rescue-vob-analyze");
    std::fs::create_dir_all(d.join("VIDEO_TS")).unwrap();
    let mut ifo = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    ifo[2049] = 1;
    std::fs::write(d.join("VIDEO_TS/VIDEO_TS.IFO"), ifo).unwrap();
    let a = analyze_source(
        &Probe,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        a.titles[0].stream_ids,
        vec![(0, 0x1e0), (1, 0x80), (2, 0x81), (3, 0x20)]
    );
}

fn rescued(path: &Path) -> Title {
    let mut t = Title::empty(
        4,
        TitleInput::RescuedVob {
            path: path.to_path_buf(),
            ids: vec![(0, 0x1e0), (1, 0x80), (2, 0x81), (3, 0x20)],
        },
    );
    t.duration_secs = 100.0;
    t.audio = vec![
        AudioTrack {
            stream_index: 1,
            codec: "ac3".into(),
            lang: "ger".into(),
            channels: 6,
            title: None,
        },
        AudioTrack {
            stream_index: 2,
            codec: "ac3".into(),
            lang: "eng".into(),
            channels: 2,
            title: None,
        },
    ];
    t.subtitles = vec![SubtitleTrack {
        stream_index: 3,
        codec: "dvd_subtitle".into(),
        lang: "ger".into(),
        forced: false,
        title: None,
    }];
    t
}

fn pairs(a: &[String], flag: &str) -> Vec<String> {
    a.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect()
}

#[test]
fn eingabe_ist_mpeg_ps_mit_genuegend_analyse() {
    let t = rescued(Path::new("C:\\w\\item-0.vob"));
    let a: Vec<String> = t
        .input
        .input_args(true)
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    let i = a.iter().position(|x| x == "-i").unwrap();
    assert_eq!(a[i + 1], "C:\\w\\item-0.vob");
    assert_eq!(pairs(&a, "-f"), vec!["mpeg"]);
    assert_eq!(pairs(&a, "-fflags"), vec!["+genpts"]);
    assert!(a.iter().any(|x| x == "-probesize"));
    assert!(a.iter().any(|x| x == "-analyzeduration"));
}

#[test]
fn verlustfreier_export_waehlt_spuren_ueber_ids() {
    let mut t = rescued(Path::new("x.vob"));
    t.tracks = Some(TrackSelection {
        audio: vec![2],
        subtitles: vec![3],
        default_audio: Some(2),
        ..Default::default()
    });
    let a = remux_command(Path::new("ffmpeg"), &t, Path::new("o.mkv"), None).args_lossy();
    assert_eq!(pairs(&a, "-map"), vec!["0:v:0", "0:i:0x81?", "0:i:0x20?"]);
    assert!(
        a.windows(2)
            .any(|w| w[0] == "-metadata:s:a:0" && w[1] == "language=eng")
    );

    t.tracks = None;
    let a = remux_command(Path::new("ffmpeg"), &t, Path::new("o.mkv"), None).args_lossy();
    assert_eq!(
        pairs(&a, "-map"),
        vec!["0:v:0", "0:i:0x80?", "0:i:0x81?", "0:i:0x20?"]
    );
}

#[test]
fn einlesen_behaelt_die_reihenfolge_der_disc() {
    let t = rescued(Path::new("x.vob"));
    let a = stage_command(Path::new("ffmpeg"), &t, Path::new("o.mkv"), None).args_lossy();
    assert_eq!(
        pairs(&a, "-map"),
        vec!["0:i:0x1e0?", "0:i:0x80?", "0:i:0x81?", "0:i:0x20?"]
    );
}

/// Real FFmpeg: a VOB written by the DVD muxer carries the same ids the
/// `dvdvideo` demuxer reports, and the id mapping picks the right track.
#[test]
fn echtes_ffmpeg_findet_die_spuren_der_vob() {
    let paths = common::ffmpeg_paths();
    let d = common::scratch_dir("rescue-vob-real");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let vob = d.join("item-0.vob");
    let out = SystemRunner
        .run(
            &CommandSpec::new(&paths.ffmpeg)
                .args([
                    "-hide_banner",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=duration=4:size=720x576:rate=25",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=4",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=880:duration=4",
                    "-map",
                    "0",
                    "-map",
                    "1",
                    "-map",
                    "2",
                    "-c:v",
                    "mpeg2video",
                    "-c:a",
                    "ac3",
                    "-f",
                    "vob",
                ])
                .arg(&vob),
        )
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    let probe = common::ffprobe_json(&vob);
    let ids: Vec<String> = probe["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap_or("").to_lowercase())
        .collect();
    assert!(ids.contains(&"0x1e0".to_string()), "{ids:?}");
    assert!(
        ids.contains(&"0x80".to_string()) && ids.contains(&"0x81".to_string()),
        "{ids:?}"
    );

    let mut t = Title::empty(
        1,
        TitleInput::RescuedVob {
            path: vob.clone(),
            ids: vec![(0, 0x1e0), (1, 0x80), (2, 0x81)],
        },
    );
    t.duration_secs = 4.0;
    t.audio = vec![
        AudioTrack {
            stream_index: 1,
            codec: "ac3".into(),
            lang: "ger".into(),
            channels: 1,
            title: None,
        },
        AudioTrack {
            stream_index: 2,
            codec: "ac3".into(),
            lang: "eng".into(),
            channels: 1,
            title: None,
        },
    ];
    t.tracks = Some(TrackSelection {
        audio: vec![2],
        default_audio: Some(2),
        ..Default::default()
    });
    let mkv: PathBuf = d.join("out.mkv");
    let out = SystemRunner
        .run(&remux_command(&paths.ffmpeg, &t, &mkv, None))
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    let p = common::ffprobe_json(&mkv);
    assert_eq!(common::stream_langs(&p, "audio"), vec!["eng"]);
    assert!(common::duration_secs(&p) > 3.0);

    let staged = d.join("staged.mkv");
    let out = SystemRunner
        .run(&stage_command(&paths.ffmpeg, &t, &staged, None))
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    let p = common::ffprobe_json(&staged);
    assert_eq!(p["streams"].as_array().unwrap().len(), 3);
}
