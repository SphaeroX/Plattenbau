mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::export::{ExportJob, remux_command, run_export};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::source::{AudioTrack, SubtitleTrack, Title, TitleInput, analyze_source};
use plattenbau_core::tracks::{TrackRules, select_tracks};

fn audio(i: u32, lang: &str, title: Option<&str>) -> AudioTrack {
    AudioTrack {
        stream_index: i,
        codec: "ac3".into(),
        lang: lang.into(),
        channels: 2,
        title: title.map(str::to_string),
    }
}
fn sub(i: u32, lang: &str, forced: bool) -> SubtitleTrack {
    SubtitleTrack {
        stream_index: i,
        codec: "dvd_subtitle".into(),
        lang: lang.into(),
        forced,
        title: None,
    }
}

fn title(audio_tracks: Vec<AudioTrack>, subs: Vec<SubtitleTrack>) -> Title {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 100.0;
    t.audio = audio_tracks;
    t.subtitles = subs;
    t
}

#[test]
fn keeps_german_and_english_in_priority_order() {
    let t = title(
        vec![
            audio(1, "eng", None),
            audio(2, "fre", None),
            audio(3, "ger", None),
        ],
        vec![],
    );
    let s = select_tracks(&t, &TrackRules::default());
    assert_eq!(s.audio, vec![3, 1], "German first, French dropped");
    assert_eq!(s.default_audio, Some(3));
}

#[test]
fn falls_back_to_undetermined_or_first_track() {
    let t = title(vec![audio(1, "und", None), audio(2, "fre", None)], vec![]);
    assert_eq!(select_tracks(&t, &TrackRules::default()).audio, vec![1]);
    let t2 = title(vec![audio(1, "fre", None), audio(2, "spa", None)], vec![]);
    let s2 = select_tracks(&t2, &TrackRules::default());
    assert_eq!(s2.audio, vec![1], "never end up without sound");
    assert_eq!(s2.default_audio, Some(1));
}

#[test]
fn commentary_tracks_are_dropped_unless_wanted() {
    let t = title(
        vec![
            audio(1, "eng", None),
            audio(2, "eng", Some("Commentary with the cast")),
            audio(3, "ger", Some("Kommentar")),
        ],
        vec![],
    );
    assert_eq!(select_tracks(&t, &TrackRules::default()).audio, vec![1]);
    let keep = TrackRules {
        drop_commentary: false,
        ..Default::default()
    };
    assert_eq!(select_tracks(&t, &keep).audio, vec![3, 1, 2]);
}

#[test]
fn subtitles_follow_the_filter_and_keep_forced_flags() {
    let t = title(
        vec![audio(1, "ger", None)],
        vec![
            sub(4, "eng", false),
            sub(5, "ger", false),
            sub(6, "fre", false),
            sub(7, "ger", true),
        ],
    );
    let s = select_tracks(&t, &TrackRules::default());
    assert_eq!(s.subtitles, vec![5, 7, 4]);
    assert_eq!(s.forced_subtitles, vec![7]);
}

#[test]
fn remux_maps_selected_streams_with_dispositions() {
    let mut t = title(
        vec![audio(1, "eng", None), audio(2, "ger", None)],
        vec![sub(3, "ger", true), sub(4, "eng", false)],
    );
    t.tracks = Some(select_tracks(&t, &TrackRules::default()));
    let a = remux_command(Path::new("ffmpeg"), &t, Path::new("o.mkv"), None)
        .args_lossy()
        .join(" ");
    assert!(
        a.contains("-map 0:v:0 -map 0:2 -map 0:1 -map 0:3 -map 0:4"),
        "{a}"
    );
    assert!(a.contains("-disposition:a:0 default"), "{a}");
    assert!(a.contains("-disposition:a:1 0"), "{a}");
    assert!(a.contains("-disposition:s:0 forced"), "{a}");
    assert!(a.contains("-disposition:s:1 0"), "{a}");
    assert!(a.contains("-metadata:s:a:0 language=ger"), "{a}");
    assert!(
        !a.contains("0:a?"),
        "no blanket mapping when tracks are chosen"
    );
}

#[test]
fn without_selection_all_streams_are_kept() {
    let t = title(vec![audio(1, "eng", None)], vec![]);
    let a = remux_command(Path::new("ffmpeg"), &t, Path::new("o.mkv"), None)
        .args_lossy()
        .join(" ");
    assert!(a.contains("-map 0:v -map 0:a? -map 0:s?"));
}

#[test]
fn exported_file_contains_exactly_the_filtered_tracks() {
    let src = common::generate_video(&common::VideoSpec {
        audio_langs: vec!["ger", "eng", "fre"],
        sub_langs: vec!["ger", "eng"],
        ..Default::default()
    });
    let probe = common::ffmpeg_paths().ffprobe;
    let mut t = analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0);
    t.tracks = Some(select_tracks(&t, &TrackRules::default()));
    let out = common::scratch_dir("tracks-export").join("o.mkv");
    run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &ExportJob {
            title: t,
            output: out.clone(),
            range: None,
        },
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    let p = common::ffprobe_json(&out);
    assert_eq!(common::stream_langs(&p, "audio"), vec!["ger", "eng"]);
    assert_eq!(common::stream_langs(&p, "subtitle"), vec!["ger", "eng"]);
    let audio: Vec<_> = p["streams"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .collect();
    assert_eq!(audio[0]["disposition"]["default"], 1);
    assert_eq!(audio[1]["disposition"]["default"], 0);
    assert_eq!(p["chapters"].as_array().unwrap().len(), 3);
}
