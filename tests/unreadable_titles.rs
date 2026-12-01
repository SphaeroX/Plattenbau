//! Titles that cannot be read stay visible (with a reason) and keep their episode slot;
//! episodes and the series can be named by hand.

mod common;

use std::path::{Path, PathBuf};

use plattenbau_core::matching::{
    Assignment, MatchPlan, MatchRules, PlanItem, estimate_start_episode, jobs_from_plan,
    propose_movie_with_unreadable, propose_series, propose_series_with_unreadable,
    season_with_custom_titles,
};
use plattenbau_core::metadata::{Episode, Season};
use plattenbau_core::naming::{MediaRef, NamingConfig, item_path};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{Title, TitleInput, UnreadableTitle, analyze_source};

const DVD_JSON: &str = include_str!("fixtures/ffprobe/dvd_title.json");

/// Fake ffprobe: inputs whose argument list contains one of `broken` fail with `stderr`.
struct BrokenProbe {
    broken: Vec<&'static str>,
    stderr: &'static str,
}

impl ProcessRunner for BrokenProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let title = args
            .windows(2)
            .find(|w| w[0] == "-title")
            .map(|w| w[1].clone());
        let key = title.unwrap_or_else(|| args.last().cloned().unwrap_or_default());
        if self.broken.iter().any(|b| key.ends_with(b)) {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: self.stderr.into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: DVD_JSON.into(),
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

fn media_folder(name: &str, files: u32) -> PathBuf {
    let d = common::scratch_dir(name);
    for n in 1..=files {
        std::fs::write(d.join(format!("Folge {n:02}.mkv")), b"x").unwrap();
    }
    d
}

#[test]
fn unreadable_file_is_kept_with_a_readable_reason() {
    let d = media_folder("unreadable-files", 5);
    let runner = BrokenProbe {
        broken: vec!["Folge 04.mkv"],
        stderr: "[matroska] EBML header parsing failed\nFolge 04.mkv: Invalid data found when processing input\n",
    };
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        a.titles.iter().map(|t| t.number).collect::<Vec<_>>(),
        vec![1, 2, 3, 5]
    );
    assert_eq!(a.unreadable.len(), 1);
    let u = &a.unreadable[0];
    assert_eq!(u.number, 4);
    assert!(u.name.ends_with("Folge 04.mkv"), "{}", u.name);
    assert!(u.reason.contains("beschädigt"), "{}", u.reason);
    let json = serde_json::to_value(&a).unwrap();
    assert_eq!(json["unreadable"][0]["number"], 4);
}

#[test]
fn protected_dvd_title_is_listed_as_unreadable() {
    let d = common::scratch_dir("unreadable-dvd");
    let disc = d.join("DISC");
    std::fs::create_dir_all(disc.join("VIDEO_TS")).unwrap();
    let mut ifo = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    ifo[2049] = 3;
    std::fs::write(disc.join("VIDEO_TS/VIDEO_TS.IFO"), ifo).unwrap();
    let runner = BrokenProbe {
        broken: vec!["2"],
        stderr: "libdvdcss error: failed to read disc key\n",
    };
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(a.unreadable.len(), 1);
    assert_eq!(a.unreadable[0].number, 2);
    assert!(
        a.unreadable[0].reason.contains("Kopierschutz"),
        "{}",
        a.unreadable[0].reason
    );
}

#[test]
fn scratched_dvd_title_explains_a_read_error() {
    let d = common::scratch_dir("unreadable-io");
    let disc = d.join("DISC");
    std::fs::create_dir_all(disc.join("VIDEO_TS")).unwrap();
    let mut ifo = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    ifo[2049] = 2;
    std::fs::write(disc.join("VIDEO_TS/VIDEO_TS.IFO"), ifo).unwrap();
    let runner = BrokenProbe {
        broken: vec!["1"],
        stderr: "E:\\: Input/output error\n",
    };
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    assert!(
        a.unreadable[0].reason.contains("Lesefehler"),
        "{}",
        a.unreadable[0].reason
    );
}

#[test]
fn structurally_protected_title_is_listed_and_keeps_its_slot() {
    let d = common::scratch_dir("unreadable-structural");
    let disc = d.join("DISC");
    std::fs::create_dir_all(disc.join("VIDEO_TS")).unwrap();
    let mut ifo = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    ifo[2049] = 3;
    std::fs::write(disc.join("VIDEO_TS/VIDEO_TS.IFO"), ifo).unwrap();
    let runner = BrokenProbe {
        broken: vec!["2"],
        stderr: "libdvdread: Arccos protection found\nbad sector at 4096\n\
sector read error 4097\nmd5 mismatch at 4096\n",
    };
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &disc,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let mut a = a;
    a.titles[1].selected = true; // same duration as title 1, so it starts deselected
    assert!(a.structural_protection);
    assert_eq!(
        a.titles.iter().map(|t| t.number).collect::<Vec<_>>(),
        vec![1, 3]
    );
    let u = &a.unreadable[0];
    assert_eq!(u.number, 2);
    assert!(u.reason.contains("Strukturschutz"), "{}", u.reason);
    assert!(u.reason.contains("Lücken"), "{}", u.reason);

    // The gap keeps its episode slot; the following title stays on episode 3.
    let plan = propose_series_with_unreadable(
        &a.titles,
        &a.unreadable,
        &eps(13),
        1,
        1,
        &MatchRules::default(),
    );
    assert!(matches!(
        &plan.items[1].assignment,
        Assignment::Unreadable { reason } if reason.contains("Strukturschutz")
    ));
    assert_eq!(numbers(&plan.items[2].assignment), vec![3]);
}

fn title(n: u32, secs: f64) -> Title {
    let mut t = Title::empty(
        n,
        TitleInput::File {
            path: PathBuf::from(format!("Folge {n:02}.mkv")),
        },
    );
    t.duration_secs = secs;
    t
}

fn eps(count: u32) -> Vec<Episode> {
    (1..=count)
        .map(|n| Episode {
            season: 1,
            number: n,
            title: format!("Episode {n}"),
            overview: String::new(),
            air_date: None,
            runtime_mins: Some(45),
            still: None,
            source: "tmdb".into(),
        })
        .collect()
}

fn numbers(a: &Assignment) -> Vec<u32> {
    match a {
        Assignment::Episodes { numbers, .. } | Assignment::NamedEpisodes { numbers, .. } => {
            numbers.clone()
        }
        _ => vec![],
    }
}

fn broken(n: u32) -> UnreadableTitle {
    UnreadableTitle {
        number: n,
        name: format!("Folge {n:02}.mkv"),
        reason: "Die Datei ist beschädigt.".into(),
    }
}

#[test]
fn unreadable_title_keeps_its_episode_slot() {
    let titles = vec![
        title(1, 2700.0),
        title(2, 2700.0),
        title(3, 2700.0),
        title(5, 2700.0),
    ];
    let plan = propose_series_with_unreadable(
        &titles,
        &[broken(4)],
        &eps(13),
        1,
        1,
        &MatchRules::default(),
    );
    assert_eq!(
        plan.items
            .iter()
            .map(|i| i.title_number)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5]
    );
    assert_eq!(numbers(&plan.items[2].assignment), vec![3]);
    assert!(matches!(
        &plan.items[3].assignment,
        Assignment::Unreadable { reason } if reason.contains("beschädigt")
    ));
    assert_eq!(
        numbers(&plan.items[4].assignment),
        vec![5],
        "Folge 5 bleibt Episode 5"
    );
}

#[test]
fn unreadable_titles_after_the_last_episode_take_no_slot() {
    let titles = vec![title(1, 2700.0), title(2, 2700.0)];
    let plan = propose_series_with_unreadable(
        &titles,
        &[broken(3)],
        &eps(13),
        1,
        1,
        &MatchRules::default(),
    );
    assert_eq!(plan.items.len(), 3);
    assert!(matches!(
        plan.items[2].assignment,
        Assignment::Unreadable { .. }
    ));
}

#[test]
fn without_episode_list_titles_are_numbered_sequentially() {
    let titles = vec![title(1, 2700.0), title(2, 1300.0), title(3, 2700.0)];
    let plan = propose_series(&titles, &[], 1, 5, &MatchRules::default());
    assert_eq!(
        plan.items
            .iter()
            .map(|i| numbers(&i.assignment))
            .collect::<Vec<_>>(),
        vec![vec![5], vec![6], vec![7]]
    );
    assert!(plan.items.iter().all(|i| i.confidence < 0.7));
}

#[test]
fn start_episode_without_known_season_length_is_not_clamped() {
    let titles = vec![title(1, 2700.0), title(2, 2700.0), title(3, 2700.0)];
    assert_eq!(estimate_start_episode(&titles, 2, 0), 4);
}

fn plan_item(n: u32, a: Assignment) -> PlanItem {
    PlanItem {
        title_number: n,
        part: None,
        range: None,
        duration_secs: 2700.0,
        assignment: a,
        confidence: 1.0,
        deviation_secs: None,
    }
}

#[test]
fn hand_named_episode_uses_the_typed_title() {
    let root = PathBuf::from("F:\\Archiv");
    let media = MediaRef::Series {
        title: "Meine Serie".into(),
        year: None,
    };
    let p = item_path(
        &root,
        &NamingConfig::default(),
        &media,
        &plan_item(
            1,
            Assignment::NamedEpisodes {
                season: 2,
                numbers: vec![7],
                title: "Der: Anfang".into(),
            },
        ),
        &eps(13),
        "mkv",
    )
    .unwrap();
    let rel = p
        .strip_prefix(&root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    assert_eq!(
        rel,
        "Serien/Meine Serie/Season 02/Meine Serie - S02E07 - Der - Anfang.mkv"
    );
}

#[test]
fn unreadable_items_get_no_file_and_no_job() {
    let root = PathBuf::from("F:\\Archiv");
    let media = MediaRef::Series {
        title: "X".into(),
        year: None,
    };
    let item = plan_item(
        4,
        Assignment::Unreadable {
            reason: "kaputt".into(),
        },
    );
    assert!(item_path(&root, &NamingConfig::default(), &media, &item, &[], "mkv").is_none());
    let plan = MatchPlan {
        items: vec![
            plan_item(
                1,
                Assignment::Episodes {
                    season: 1,
                    numbers: vec![1],
                },
            ),
            item,
        ],
    };
    // A title 4 even exists in the list – the unreadable item must still be skipped.
    let jobs = jobs_from_plan(&plan, &[title(1, 2700.0), title(4, 0.0)], |_| {
        PathBuf::from("out.mkv")
    });
    assert_eq!(jobs.len(), 1);
}

#[test]
fn custom_titles_are_written_into_the_season_for_nfo_files() {
    let season = Season {
        number: 1,
        name: "Staffel 1".into(),
        overview: String::new(),
        poster: None,
        episodes: eps(2),
    };
    let plan = MatchPlan {
        items: vec![
            plan_item(
                1,
                Assignment::NamedEpisodes {
                    season: 1,
                    numbers: vec![2],
                    title: "Eigener Name".into(),
                },
            ),
            plan_item(
                2,
                Assignment::NamedEpisodes {
                    season: 1,
                    numbers: vec![9],
                    title: "Neu".into(),
                },
            ),
        ],
    };
    let s = season_with_custom_titles(&plan, &season);
    assert_eq!(s.episodes[0].title, "Episode 1");
    assert_eq!(s.episodes[1].title, "Eigener Name");
    let added = s.episodes.iter().find(|e| e.number == 9).unwrap();
    assert_eq!(added.title, "Neu");
}

#[test]
fn named_episodes_round_trip_through_json() {
    let a: Assignment = serde_json::from_value(serde_json::json!({
        "kind": "namedEpisodes", "season": 1, "numbers": [4], "title": "Vier"
    }))
    .unwrap();
    assert_eq!(
        a,
        Assignment::NamedEpisodes {
            season: 1,
            numbers: vec![4],
            title: "Vier".into()
        }
    );
    let u = serde_json::to_value(Assignment::Unreadable { reason: "r".into() }).unwrap();
    assert_eq!(u["kind"], "unreadable");
}

#[test]
fn movie_plan_lists_unreadable_titles_in_order() {
    let titles = vec![title(1, 600.0), title(3, 7200.0)];
    let plan = propose_movie_with_unreadable(&titles, &[broken(2)]);
    assert_eq!(
        plan.items
            .iter()
            .map(|i| i.title_number)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(matches!(plan.items[2].assignment, Assignment::Movie));
    assert!(matches!(
        plan.items[1].assignment,
        Assignment::Unreadable { .. }
    ));
}
