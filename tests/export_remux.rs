mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use plattenbau_core::export::{
    ExportError, ExportJob, ProgressParser, ProgressUpdate, default_file_name, remux_command,
    run_export, summarize_ffmpeg_error,
};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::source::{Title, TitleInput, analyze_source};

fn dvd_title() -> Title {
    let mut t = Title::empty(
        3,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 3,
        },
    );
    t.duration_secs = 2688.0;
    t
}

#[test]
fn remux_command_copies_all_streams_and_chapters() {
    let a = remux_command(
        Path::new("ffmpeg"),
        &dvd_title(),
        Path::new("out.mkv"),
        None,
    )
    .args_lossy();
    let joined = a.join(" ");
    assert!(joined.contains("-f dvdvideo -title 3 -i E:\\"), "{joined}");
    assert!(joined.contains("-map 0:v -map 0:a? -map 0:s?"), "{joined}");
    assert!(joined.contains("-c copy"));
    assert!(joined.contains("-map_chapters 0"));
    assert!(joined.contains("-progress pipe:1"));
    assert!(joined.contains("-f matroska"));
    assert_eq!(a.last().unwrap(), "out.mkv");
}

#[test]
fn remux_command_with_range_seeks_and_limits() {
    let a = remux_command(
        Path::new("ffmpeg"),
        &dvd_title(),
        Path::new("o.mkv"),
        Some((60.0, 120.5)),
    )
    .args_lossy();
    let ss = a.iter().position(|x| x == "-ss").unwrap();
    let i = a.iter().position(|x| x == "-i").unwrap();
    assert!(ss < i, "-ss must be an input option");
    assert_eq!(a[ss + 1], "60.000");
    assert!(a.windows(2).any(|w| w[0] == "-t" && w[1] == "60.500"));
}

#[test]
fn progress_parser_reports_percent_speed_and_eta() {
    let mut p = ProgressParser::new(6.0);
    let mut updates: Vec<ProgressUpdate> = vec![];
    for line in include_str!("fixtures/ffmpeg/progress.txt").lines() {
        if let Some(u) = p.feed(line) {
            updates.push(u);
        }
    }
    assert_eq!(updates.len(), 2);
    assert!((updates[0].percent - 33.33).abs() < 0.1);
    assert!((updates[0].speed.unwrap() - 2.0).abs() < 0.01);
    assert!(
        (updates[0].eta_secs.unwrap() - 2.0).abs() < 0.01,
        "4s remaining at 2x = 2s"
    );
    assert!(updates[1].done);
    assert!((updates[1].percent - 100.0).abs() < 0.01);
}

#[test]
fn progress_parser_ignores_garbage_and_na_values() {
    let mut p = ProgressParser::new(100.0);
    assert!(p.feed("out_time_us=N/A").is_none());
    assert!(p.feed("nonsense").is_none());
    assert!(p.feed("").is_none());
    let u = p.feed("progress=continue").unwrap();
    assert_eq!(u.percent, 0.0);
    assert!(u.eta_secs.is_none());
}

#[test]
fn percent_never_exceeds_100() {
    let mut p = ProgressParser::new(5.0);
    p.feed("out_time_us=9000000");
    assert_eq!(p.feed("progress=continue").unwrap().percent, 100.0);
}

#[test]
fn ffmpeg_errors_are_summarized_in_german() {
    assert!(
        summarize_ffmpeg_error("blah\nav_interleaved_write_frame(): No space left on device\n")
            .contains("voll")
    );
    assert!(summarize_ffmpeg_error("x: Permission denied").contains("nicht beschreibbar"));
    assert_eq!(
        summarize_ffmpeg_error("\n  first\nlast line  \n\n"),
        "last line"
    );
}

#[test]
fn default_file_name_is_windows_safe() {
    assert_eq!(
        default_file_name("DOCTOR_WHO_S1_D1", 3),
        "DOCTOR_WHO_S1_D1_title03.mkv"
    );
    assert_eq!(default_file_name("a:b?c", 12), "a_b_c_title12.mkv");
}

fn exported_title() -> Title {
    let src = common::generate_video(&common::VideoSpec {
        sub_langs: vec!["ger"],
        ..Default::default()
    });
    let probe = common::ffmpeg_paths().ffprobe;
    analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0)
}

#[test]
fn exports_fixture_losslessly_with_all_streams_and_chapters() {
    let title = exported_title();
    let out = common::scratch_dir("export-ok").join("out.mkv");
    let updates = Arc::new(Mutex::new(vec![]));
    let sink = updates.clone();
    let job = ExportJob {
        title: title.clone(),
        output: out.clone(),
        range: None,
    };
    run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &job,
        Box::new(move |u| sink.lock().unwrap().push(u)),
        CancelToken::new(),
    )
    .unwrap();

    let probe = common::ffprobe_json(&out);
    assert!((common::duration_secs(&probe) - title.duration_secs).abs() < 0.5);
    assert_eq!(common::stream_langs(&probe, "audio"), vec!["ger", "eng"]);
    assert_eq!(common::stream_langs(&probe, "subtitle"), vec!["ger"]);
    assert_eq!(probe["chapters"].as_array().unwrap().len(), 3);
    let last = updates.lock().unwrap().last().cloned().unwrap();
    assert!(last.done);
    assert!((last.percent - 100.0).abs() < 0.01);
}

#[test]
fn exports_a_time_range() {
    let title = exported_title();
    let out = common::scratch_dir("export-range").join("part.mkv");
    let job = ExportJob {
        title,
        output: out.clone(),
        range: Some((2.0, 4.0)),
    };
    run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &job,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    let d = common::duration_secs(&common::ffprobe_json(&out));
    assert!((d - 2.0).abs() < 0.6, "duration {d}");
}

#[test]
fn cancelled_export_leaves_no_file() {
    let src = common::generate_video(&common::VideoSpec {
        duration_secs: 120,
        width: 720,
        height: 576,
        ..Default::default()
    });
    let probe = common::ffmpeg_paths().ffprobe;
    let title = analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0);
    let out = common::scratch_dir("export-cancel").join("cancel.mkv");
    let token = CancelToken::new();
    token.cancel();
    let job = ExportJob {
        title,
        output: out.clone(),
        range: None,
    };
    let err = run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &job,
        Box::new(|_| {}),
        token,
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Cancelled));
    assert!(!out.exists());
}

#[test]
fn unwritable_target_is_reported() {
    let title = exported_title();
    let job = ExportJob {
        title,
        output: PathBuf::from("Q:/gibt/es/nicht/out.mkv"),
        range: None,
    };
    let err = run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &job,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Target(_)), "{err:?}");
}
