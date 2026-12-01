mod common;

use std::sync::Mutex;

use plattenbau_core::encode::{Codec, Container, EncoderChoice, OutputProfile, Quality};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::queue::{FfmpegExecutor, Job, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::analyze_source;

fn title(spec: common::VideoSpec) -> plattenbau_core::source::Title {
    let src = common::generate_video(&spec);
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
fn two_sources_are_archived_one_after_another() {
    let root = common::scratch_dir("queue-run");
    let work = root.join("work");
    // Job 1: "disc" with compression → staged read, then H.264 encode of a 6 s part (range).
    let t1 = title(common::VideoSpec {
        duration_secs: 12,
        chapters: 4,
        ..Default::default()
    });
    let out1 = root.join("Serien/A/Season 01/A - S01E01.mp4");
    let job1 = Job::new(
        1,
        "Disc 1".into(),
        true,
        vec![JobItem {
            title: t1,
            range: Some((0.0, 6.0)),
            output: out1.clone(),
            episode: None,
        }],
        Some(OutputProfile {
            codec: Codec::H264,
            container: Container::Mp4,
            quality: Quality::Small,
            encoder: EncoderChoice::Cpu,
            ..Default::default()
        }),
        None,
    );
    // Job 2: folder source, lossless remux with only German audio.
    let mut t2 = title(common::VideoSpec::default());
    t2.tracks = Some(plattenbau_core::tracks::select_tracks(
        &t2,
        &plattenbau_core::tracks::TrackRules {
            audio_langs: vec!["ger".into()],
            ..Default::default()
        },
    ));
    let out2 = root.join("Filme/B (2010)/B (2010).mkv");
    let job2 = Job::new(
        2,
        "Ordner".into(),
        false,
        vec![JobItem {
            title: t2,
            range: None,
            output: out2.clone(),
            episode: None,
        }],
        None,
        None,
    );

    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job1, job2],
        paused: false,
    })));
    let exec = FfmpegExecutor {
        runner: Box::new(SystemRunner),
        ffmpeg: common::ffmpeg_paths().ffmpeg,
        encoder: "libx264".into(),
        work_root: work.clone(),
        http: None,
    };
    run_until_idle(q, &exec, 1);

    let g = q.lock().unwrap();
    for j in &g.jobs {
        assert_eq!(
            j.status,
            JobStatus::Done,
            "{} → {:?} {:?}",
            j.label,
            j.status,
            j.error
        );
    }
    let p1 = common::ffprobe_json(&out1);
    assert!((common::duration_secs(&p1) - 6.0).abs() < 1.0);
    assert!(
        p1["streams"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["codec_name"] == "h264")
    );
    let p2 = common::ffprobe_json(&out2);
    assert_eq!(common::stream_langs(&p2, "audio"), vec!["ger"]);
    assert!(!work.join("job-1").exists(), "work folder is cleaned up");
    assert!((g.overall_percent() - 100.0).abs() < 0.01);
}

#[test]
fn failing_job_is_marked_and_the_next_one_still_runs() {
    let root = common::scratch_dir("queue-fail");
    let mut bad = title(common::VideoSpec::default());
    bad.input = plattenbau_core::source::TitleInput::File {
        path: root.join("gibt-es-nicht.mkv"),
    };
    let good = title(common::VideoSpec::default());
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![
            Job::new(
                1,
                "kaputt".into(),
                false,
                vec![JobItem {
                    title: bad,
                    range: None,
                    output: root.join("x.mkv"),
                    episode: None,
                }],
                None,
                None,
            ),
            Job::new(
                2,
                "gut".into(),
                false,
                vec![JobItem {
                    title: good,
                    range: None,
                    output: root.join("y.mkv"),
                    episode: None,
                }],
                None,
                None,
            ),
        ],
        paused: false,
    })));
    let exec = FfmpegExecutor {
        runner: Box::new(SystemRunner),
        ffmpeg: common::ffmpeg_paths().ffmpeg,
        encoder: "libx265".into(),
        work_root: root.join("work"),
        http: None,
    };
    run_until_idle(q, &exec, 1);
    let g = q.lock().unwrap();
    assert_eq!(g.jobs[0].status, JobStatus::Failed);
    assert!(g.jobs[0].error.as_ref().unwrap().contains("FFmpeg"));
    assert_eq!(g.jobs[1].status, JobStatus::Done);
    assert!(root.join("y.mkv").is_file());
}

#[test]
fn finished_jobs_write_a_checksum_manifest_and_a_log() {
    let root = common::scratch_dir("queue-manifest");
    let t = title(common::VideoSpec::default());
    let out = root.join("Serien/S (2005)/Season 01/S (2005) - S01E01.mkv");
    let job = Job::new(
        1,
        "Disc 1".into(),
        false,
        vec![JobItem {
            title: t,
            range: None,
            output: out.clone(),
            episode: Some(plattenbau_core::queue::ItemEpisode {
                season: 1,
                episodes: vec![1],
            }),
        }],
        None,
        None,
    );
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })));
    let exec = FfmpegExecutor {
        runner: Box::new(SystemRunner),
        ffmpeg: common::ffmpeg_paths().ffmpeg,
        encoder: String::new(),
        work_root: root.join("work"),
        http: None,
    };
    run_until_idle(q, &exec, 1);
    let g = q.lock().unwrap();
    assert_eq!(g.jobs[0].status, JobStatus::Done);
    assert!(
        g.jobs[0]
            .log
            .iter()
            .any(|l| l.contains("Schreiben Titel 1"))
    );
    assert!(g.jobs[0].log.iter().any(|l| l.contains("fertig nach")));
    let show = root.join("Serien/S (2005)");
    assert_eq!(
        plattenbau_core::archive::archived_episodes(&show),
        std::collections::BTreeSet::from([(1, 1)])
    );
    assert!(plattenbau_core::archive::verify_archive(&root).is_empty());
    assert!(!plattenbau_core::archive::part_path(&out).exists());
}

/// A job that fails must not leave the empty folders it created behind.
#[test]
fn a_failed_job_leaves_no_empty_folders() {
    let root = common::scratch_dir("queue-fail-folders");
    let mut bad = title(common::VideoSpec::default());
    bad.input = plattenbau_core::source::TitleInput::File {
        path: root.join("gibt-es-nicht.mkv"),
    };
    let output = root
        .join("Filme")
        .join("TWO_AND_A_HALF_MEN_YR1_DISC1")
        .join("film.mkv");
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![Job::new(
            1,
            "kaputt".into(),
            false,
            vec![JobItem {
                title: bad,
                range: None,
                output,
                episode: None,
            }],
            None,
            None,
        )],
        paused: false,
    })));
    let exec = FfmpegExecutor {
        runner: Box::new(SystemRunner),
        ffmpeg: common::ffmpeg_paths().ffmpeg,
        encoder: "libx265".into(),
        work_root: root.join("work"),
        http: None,
    };
    run_until_idle(q, &exec, 1);
    assert_eq!(q.lock().unwrap().jobs[0].status, JobStatus::Failed);
    assert!(
        !root.join("Filme").exists(),
        "empty folders were left behind"
    );
}
