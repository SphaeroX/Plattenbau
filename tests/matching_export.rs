mod common;

use plattenbau_core::export::run_export;
use plattenbau_core::matching::{Assignment, MatchPlan, PlanItem, jobs_from_plan};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::source::analyze_source;

#[test]
fn split_plan_items_export_to_files_with_the_right_durations() {
    // 12 s video with 4 chapters of 3 s: split after chapter 2 → two 6 s parts.
    let src = common::generate_video(&common::VideoSpec {
        duration_secs: 12,
        chapters: 4,
        ..Default::default()
    });
    let probe = common::ffmpeg_paths().ffprobe;
    let analysis = analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let t = &analysis.titles[0];
    let cut = t.chapters[2].start_secs;
    let item = |part, range: (f64, f64), n| PlanItem {
        title_number: t.number,
        part: Some(part),
        range: Some(range),
        duration_secs: range.1 - range.0,
        assignment: Assignment::Episodes {
            season: 1,
            numbers: vec![n],
        },
        confidence: 0.9,
        deviation_secs: None,
    };
    let mut plan = MatchPlan {
        items: vec![item(1, (0.0, cut), 1), item(2, (cut, t.duration_secs), 2)],
    };
    plan.items.push(PlanItem {
        assignment: Assignment::Ignore,
        ..plan.items[0].clone()
    });

    let dir = common::scratch_dir("plan-export");
    let jobs = jobs_from_plan(&plan, &analysis.titles, |i| {
        dir.join(format!("part{}.mkv", i.part.unwrap_or(0)))
    });
    assert_eq!(jobs.len(), 2, "ignored items produce no job");
    for job in &jobs {
        run_export(
            &SystemRunner,
            &common::ffmpeg_paths().ffmpeg,
            job,
            Box::new(|_| {}),
            CancelToken::new(),
        )
        .unwrap();
        let d = common::duration_secs(&common::ffprobe_json(&job.output));
        assert!((d - 6.0).abs() < 1.0, "{} has {d}s", job.output.display());
    }
}

#[test]
fn jobs_skip_items_whose_title_is_missing() {
    let plan = MatchPlan {
        items: vec![PlanItem {
            title_number: 99,
            part: None,
            range: None,
            duration_secs: 1.0,
            assignment: Assignment::Movie,
            confidence: 1.0,
            deviation_secs: None,
        }],
    };
    assert!(jobs_from_plan(&plan, &[], |_| "x.mkv".into()).is_empty());
}

#[test]
fn export_writes_to_the_jellyfin_path() {
    use plattenbau_core::metadata::Episode;
    use plattenbau_core::naming::{MediaRef, NamingConfig, item_path};

    let src = common::generate_video(&common::VideoSpec::default());
    let probe = common::ffmpeg_paths().ffprobe;
    let analysis = analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let item = PlanItem {
        title_number: analysis.titles[0].number,
        part: None,
        range: None,
        duration_secs: 6.0,
        assignment: Assignment::Episodes {
            season: 1,
            numbers: vec![1],
        },
        confidence: 1.0,
        deviation_secs: None,
    };
    let eps = vec![Episode {
        season: 1,
        number: 1,
        title: "Rose".into(),
        overview: String::new(),
        air_date: None,
        runtime_mins: None,
        still: None,
        source: "tmdb".into(),
    }];
    let root = common::scratch_dir("jellyfin-path");
    let media = MediaRef::Series {
        title: "Doctor Who".into(),
        year: Some(2005),
    };
    let plan = MatchPlan { items: vec![item] };
    let jobs = jobs_from_plan(&plan, &analysis.titles, |i| {
        item_path(&root, &NamingConfig::default(), &media, i, &eps, "mkv").unwrap()
    });
    std::fs::create_dir_all(jobs[0].output.parent().unwrap()).unwrap();
    run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &jobs[0],
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    let expected =
        root.join("Serien/Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv");
    assert!(expected.is_file(), "missing {}", expected.display());
}
