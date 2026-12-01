//! Chapters of a Blu-ray export. FFmpeg reads a disc through `bluray:` as a
//! bare transport stream without chapters, so the ones from the playlist are
//! handed over as an FFMETADATA file next to the output.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::encode::{OutputProfile, encode_command};
use plattenbau_core::export::{
    ExportJob, chapter_metadata, remux_command, run_export, stage_command,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner, SystemRunner,
};
use plattenbau_core::source::{Chapter, Title, TitleInput};

fn chapters(bounds: &[f64]) -> Vec<Chapter> {
    bounds
        .windows(2)
        .map(|w| Chapter {
            start_secs: w[0],
            end_secs: w[1],
            title: None,
        })
        .collect()
}

fn bluray_title() -> Title {
    let mut t = Title::empty(
        800,
        TitleInput::BlurayTitle {
            path: PathBuf::from("E:\\"),
            playlist: 800,
        },
    );
    t.duration_secs = 5025.0;
    t.chapters = chapters(&[0.0, 600.0, 1200.0, 5025.0]);
    t
}

fn position(args: &[String], needle: &str) -> usize {
    args.iter()
        .position(|a| a == needle)
        .unwrap_or_else(|| panic!("{needle} fehlt in {args:?}"))
}

#[test]
fn metadata_lists_every_chapter_in_milliseconds() {
    let text = chapter_metadata(&bluray_title(), None).unwrap();
    assert!(text.starts_with(";FFMETADATA1\n"), "{text}");
    assert_eq!(text.matches("[CHAPTER]").count(), 3);
    assert!(
        text.contains("TIMEBASE=1/1000\nSTART=0\nEND=600000\n"),
        "{text}"
    );
    assert!(text.contains("START=1200000\nEND=5025000\n"), "{text}");
}

#[test]
fn metadata_of_a_range_is_shifted_and_clipped() {
    // Seconds 500 to 1300 of the title: the cut starts inside chapter 1 and
    // ends inside chapter 3.
    let text = chapter_metadata(&bluray_title(), Some((500.0, 1300.0))).unwrap();
    assert_eq!(text.matches("[CHAPTER]").count(), 3);
    assert!(text.contains("START=0\nEND=100000\n"), "{text}");
    assert!(text.contains("START=100000\nEND=700000\n"), "{text}");
    assert!(text.contains("START=700000\nEND=800000\n"), "{text}");

    // A range that lies in one chapter keeps that one.
    let text = chapter_metadata(&bluray_title(), Some((2000.0, 2100.0))).unwrap();
    assert_eq!(text.matches("[CHAPTER]").count(), 1);
    assert!(text.contains("START=0\nEND=100000\n"), "{text}");
}

#[test]
fn chapter_titles_are_escaped() {
    let mut t = bluray_title();
    t.chapters[0].title = Some("Teil 1 = Anfang; #1\nEnde".into());
    let text = chapter_metadata(&t, None).unwrap();
    assert!(
        text.contains("title=Teil 1 \\= Anfang\\; \\#1\\\nEnde\n"),
        "{text}"
    );
}

#[test]
fn nothing_is_written_without_chapters() {
    let mut t = bluray_title();
    t.chapters.clear();
    assert_eq!(chapter_metadata(&t, None), None);
}

#[test]
fn bluray_commands_read_chapters_from_the_metadata_input() {
    let out = Path::new("out.mkv");
    let t = bluray_title();
    let commands = [
        remux_command(Path::new("ffmpeg"), &t, out, None),
        stage_command(Path::new("ffmpeg"), &t, out, None),
        encode_command(
            Path::new("ffmpeg"),
            &t,
            out,
            None,
            &OutputProfile::default(),
            "libx265",
        ),
    ];
    for command in commands {
        let a = command.args_lossy();
        let joined = a.join(" ");
        assert!(
            joined.contains("-i bluray:E:\\ -f ffmetadata -i out.mkv.chapters.part"),
            "{joined}"
        );
        assert!(joined.contains("-map_chapters 1"), "{joined}");
        assert!(!joined.contains("-map_chapters 0"), "{joined}");
    }
}

/// `-t` limits the output only when it follows the last input.
#[test]
fn the_metadata_input_comes_before_the_duration_limit() {
    let a = remux_command(
        Path::new("ffmpeg"),
        &bluray_title(),
        Path::new("out.mkv"),
        Some((500.0, 1300.0)),
    )
    .args_lossy();
    let main = position(&a, "bluray:E:\\");
    let meta = position(&a, "out.mkv.chapters.part");
    assert!(position(&a, "-ss") < main, "{a:?}");
    assert!(main < meta, "{a:?}");
    assert!(meta < position(&a, "-t"), "{a:?}");
}

#[test]
fn other_sources_keep_their_own_chapters() {
    let mut dvd = Title::empty(
        3,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 3,
        },
    );
    dvd.chapters = chapters(&[0.0, 600.0, 1200.0]);
    let mut without = bluray_title();
    without.chapters.clear();
    for t in [dvd, without] {
        let joined = remux_command(Path::new("ffmpeg"), &t, Path::new("out.mkv"), None)
            .args_lossy()
            .join(" ");
        assert!(joined.contains("-map_chapters 0"), "{joined}");
        assert!(!joined.contains("ffmetadata"), "{joined}");
    }
}

/// Notes what the chapter file held while "FFmpeg" ran.
#[derive(Default)]
struct Recorder {
    seen: Mutex<Option<String>>,
}

impl ProcessRunner for Recorder {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        _: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        let meta = a
            .iter()
            .find(|x| x.ends_with(".chapters.part"))
            .expect("metadata input");
        *self.seen.lock().unwrap() = std::fs::read_to_string(meta).ok();
        std::fs::write(a.last().unwrap(), b"mkv").unwrap();
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

#[test]
fn the_chapter_file_exists_only_while_ffmpeg_runs() {
    let dir = common::scratch_dir("bd-chapters-run");
    let job = ExportJob {
        title: bluray_title(),
        output: dir.join("Film.mkv"),
        range: None,
    };
    let runner = Recorder::default();
    run_export(
        &runner,
        Path::new("ffmpeg"),
        &job,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    let seen = runner.seen.lock().unwrap().clone().expect("file was there");
    assert_eq!(seen.matches("[CHAPTER]").count(), 3);
    let left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, vec!["Film.mkv".to_string()]);
}

/// The real FFmpeg must accept the file and write the chapters into the MKV.
#[test]
fn real_ffmpeg_writes_the_chapters_into_the_mkv() {
    let src = common::generate_video(&common::VideoSpec {
        chapters: 0,
        ..Default::default()
    });
    let mut t = bluray_title();
    t.chapters = chapters(&[0.0, 1.5, 4.0, 6.0]);
    t.chapters[1].title = Some("Zwei = B; #2".into());
    let dir = common::scratch_dir("bd-chapters-real");
    let meta = dir.join("chapters.txt");
    std::fs::write(&meta, chapter_metadata(&t, None).unwrap()).unwrap();
    let out = dir.join("out.mkv");
    let run = SystemRunner
        .run(
            &CommandSpec::new(common::ffmpeg_paths().ffmpeg)
                .args(["-hide_banner", "-y", "-loglevel", "error", "-i"])
                .arg(src.as_os_str())
                .args(["-f", "ffmetadata", "-i"])
                .arg(meta.as_os_str())
                .args(["-map", "0", "-map_chapters", "1", "-c", "copy"])
                .arg(out.as_os_str()),
        )
        .unwrap();
    assert!(run.success(), "{}", run.stderr);

    let probe = common::ffprobe_json(&out);
    let found = probe["chapters"].as_array().unwrap();
    assert_eq!(found.len(), 3, "{probe}");
    let start = |i: usize| {
        found[i]["start_time"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    assert!((start(1) - 1.5).abs() < 0.01 && (start(2) - 4.0).abs() < 0.01);
    assert_eq!(found[1]["tags"]["title"], "Zwei = B; #2");
}
