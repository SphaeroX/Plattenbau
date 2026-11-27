mod common;

use std::path::{Path, PathBuf};

use common::{VideoSpec, duration_secs, ffprobe_json, generate_video, stream_langs, video_args};

#[test]
fn args_map_every_audio_track_with_language() {
    let spec = VideoSpec {
        audio_langs: vec!["ger", "eng", "fre"],
        ..Default::default()
    };
    let c = video_args(
        Path::new("ffmpeg"),
        &spec,
        Path::new("m.ffmeta"),
        &[],
        Path::new("o.mkv"),
    );
    let a = c.args_lossy();
    assert!(a.contains(&"language=fre".to_string()));
    assert_eq!(a.iter().filter(|x| x.as_str() == "-map").count(), 4);
    assert_eq!(a.last().unwrap(), "o.mkv");
}

#[test]
fn args_include_subtitles_and_interlacing() {
    let spec = VideoSpec {
        sub_langs: vec!["ger"],
        interlaced: true,
        ..Default::default()
    };
    let subs = vec![PathBuf::from("s.srt")];
    let a = video_args(
        Path::new("ffmpeg"),
        &spec,
        Path::new("m"),
        &subs,
        Path::new("o.mkv"),
    )
    .args_lossy();
    assert!(a.contains(&"-c:s".to_string()));
    assert!(a.contains(&"+ildct+ilme".to_string()));
}

#[test]
fn generated_video_has_expected_streams_duration_and_chapters() {
    let spec = VideoSpec {
        sub_langs: vec!["ger"],
        ..Default::default()
    };
    let path = generate_video(&spec);
    let probe = ffprobe_json(&path);
    assert!((duration_secs(&probe) - 6.0).abs() < 0.5);
    assert_eq!(stream_langs(&probe, "audio"), vec!["ger", "eng"]);
    assert_eq!(stream_langs(&probe, "subtitle"), vec!["ger"]);
    assert_eq!(probe["chapters"].as_array().unwrap().len(), 3);
}
