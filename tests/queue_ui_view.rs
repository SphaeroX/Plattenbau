//! The queue is pushed to the WebView every few hundred milliseconds while a
//! job runs. Tauri delivers each event as an `eval` of a script that embeds
//! the whole payload, so it must stay small: a full queue (season metadata
//! with every episode text, all chapters and tracks of every title) made the
//! WebView2 renderer run out of memory during long encodes (STATUS_BREAKPOINT).

use std::path::PathBuf;

use plattenbau_core::metadata::{Episode, Season};
use plattenbau_core::queue::{Job, JobItem, JobMetadata, JobStatus, Queue};
use plattenbau_core::source::{Chapter, Title, TitleInput};

fn heavy_title(number: u32) -> Title {
    let mut t = Title::empty(
        number,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: number,
        },
    );
    t.duration_secs = 2700.0;
    t.chapters = (0..40)
        .map(|i| Chapter {
            start_secs: f64::from(i) * 60.0,
            end_secs: f64::from(i + 1) * 60.0,
            title: Some(format!("Kapitel {i}")),
        })
        .collect();
    t.stream_ids = (0..20).map(|i| (i, 0x80 + i)).collect();
    t
}

fn heavy_job(id: u64) -> Job {
    let episodes = (1..=60)
        .map(|n| Episode {
            season: 1,
            number: n,
            title: format!("Folge {n}"),
            overview: "Lange Inhaltsangabe. ".repeat(40),
            air_date: Some("2001-01-01".into()),
            runtime_mins: Some(45),
            still: None,
            source: "tmdb".into(),
        })
        .collect();
    let season = Season {
        number: 1,
        name: "Staffel 1".into(),
        overview: "Staffeltext. ".repeat(50),
        poster: None,
        episodes,
    };
    let items = (1..=6)
        .map(|n| JobItem {
            title: heavy_title(n),
            range: Some((0.0, 1350.0)),
            output: PathBuf::from(format!("S01E0{n}.mkv")),
            episode: None,
        })
        .collect();
    let mut job = Job::new(
        id,
        format!("Serie Disc {id}"),
        true,
        items,
        Some(plattenbau_core::encode::OutputProfile::default()),
        Some(JobMetadata {
            season: Some(season),
            ..Default::default()
        }),
    );
    job.status = JobStatus::Encoding;
    job.encode_next = 2;
    job.item_percent = 42.0;
    job.eta_secs = Some(300.0);
    job.log.push("Schreiben Titel 3 → S01E03.mkv".into());
    job.warnings.push("Hinweis".into());
    job
}

#[test]
fn ui_view_drops_metadata_and_title_details() {
    let q = Queue {
        jobs: vec![heavy_job(1)],
        paused: false,
    };
    let view = q.ui_view();
    let job = &view.jobs[0];
    assert!(job.metadata.is_none(), "the UI never reads the metadata");
    let item = &job.items[2];
    assert_eq!(item.title.number, 3);
    assert_eq!(item.title.duration_secs, 2700.0, "ETA needs the length");
    assert_eq!(item.range, Some((0.0, 1350.0)));
    assert_eq!(item.output, PathBuf::from("S01E03.mkv"));
    assert!(item.title.chapters.is_empty());
    assert!(item.title.stream_ids.is_empty());
}

#[test]
fn ui_view_keeps_everything_the_queue_page_shows() {
    let q = Queue {
        jobs: vec![heavy_job(7)],
        paused: true,
    };
    let view = q.ui_view();
    assert!(view.paused);
    let (a, b) = (&q.jobs[0], &view.jobs[0]);
    assert_eq!(b.id, a.id);
    assert_eq!(b.label, a.label);
    assert_eq!(b.status, a.status);
    assert_eq!(b.from_drive, a.from_drive);
    assert_eq!(b.profile, a.profile);
    assert_eq!(b.encode_next, a.encode_next);
    assert_eq!(b.read_next, a.read_next);
    assert_eq!(b.item_percent, a.item_percent);
    assert_eq!(b.eta_secs, a.eta_secs);
    assert_eq!(b.log, a.log);
    assert_eq!(b.warnings, a.warnings);
    assert_eq!(b.items.len(), a.items.len());
    assert_eq!(b.staged, a.staged);
}

#[test]
fn ui_view_of_a_long_session_stays_small() {
    let q = Queue {
        jobs: (1..=30).map(heavy_job).collect(),
        paused: false,
    };
    let full = serde_json::to_string(&q).unwrap().len();
    let slim = serde_json::to_string(&q.ui_view()).unwrap().len();
    assert!(
        slim * 10 < full,
        "slim {slim} bytes should be a fraction of {full}"
    );
    assert!(slim < 250_000, "30 discs → {slim} bytes per progress event");
}
