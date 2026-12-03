use std::path::PathBuf;

use plattenbau_core::matching::{
    Assignment, ExtraKind, MatchRules, estimate_start_episode, propose_movie, propose_series,
};
use plattenbau_core::metadata::Episode;
use plattenbau_core::source::{Chapter, Title, TitleFlag, TitleInput};

fn title(n: u32, secs: f64) -> Title {
    let mut t = Title::empty(
        n,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: n,
        },
    );
    t.duration_secs = secs;
    t
}

fn with_chapters(mut t: Title, starts: &[f64]) -> Title {
    t.chapters = starts
        .iter()
        .enumerate()
        .map(|(i, s)| Chapter {
            start_secs: *s,
            end_secs: starts.get(i + 1).copied().unwrap_or(t.duration_secs),
            title: None,
        })
        .collect();
    t
}

fn flagged(mut t: Title, f: TitleFlag) -> Title {
    t.flags = vec![f];
    t.selected = false;
    t
}

fn eps(count: u32, runtime: Option<u32>) -> Vec<Episode> {
    (1..=count)
        .map(|n| Episode {
            season: 1,
            number: n,
            title: format!("Episode {n}"),
            overview: String::new(),
            air_date: None,
            runtime_mins: runtime,
            still: None,
            source: "tmdb".into(),
        })
        .collect()
}

fn numbers(a: &Assignment) -> Vec<u32> {
    match a {
        Assignment::Episodes { numbers, .. } => numbers.clone(),
        _ => vec![],
    }
}

#[test]
fn normal_disc_maps_titles_in_order_with_high_confidence() {
    let titles = vec![
        title(1, 2688.0),
        title(2, 2671.0),
        title(3, 2676.0),
        title(4, 2690.0),
        flagged(title(5, 10725.0), TitleFlag::PlayAll),
        flagged(title(6, 14.0), TitleFlag::Short),
    ];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert_eq!(
        plan.items.len(),
        4,
        "unselected titles are not part of the plan"
    );
    for (i, item) in plan.items.iter().enumerate() {
        assert_eq!(item.title_number, i as u32 + 1);
        assert_eq!(numbers(&item.assignment), vec![i as u32 + 1]);
        assert!(
            item.confidence >= 0.7,
            "item {i} confidence {}",
            item.confidence
        );
        assert!(item.range.is_none());
    }
}

#[test]
fn start_episode_is_estimated_from_disc_number() {
    let titles = vec![
        title(1, 2688.0),
        title(2, 2671.0),
        title(3, 2676.0),
        title(4, 2690.0),
    ];
    assert_eq!(estimate_start_episode(&titles, 1, 13), 1);
    assert_eq!(estimate_start_episode(&titles, 2, 13), 5);
    assert_eq!(
        estimate_start_episode(&titles, 4, 13),
        13,
        "clamped to season length"
    );
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 5, &MatchRules::default());
    assert_eq!(numbers(&plan.items[0].assignment), vec![5]);
    assert_eq!(numbers(&plan.items[3].assignment), vec![8]);
}

#[test]
fn double_episode_with_chapters_is_split_at_the_best_chapter() {
    let double = with_chapters(
        title(2, 5400.0),
        &[0.0, 900.0, 1800.0, 2710.0, 3600.0, 4500.0],
    );
    let titles = vec![title(1, 2700.0), double, title(3, 2650.0)];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert_eq!(plan.items.len(), 4);
    assert_eq!(numbers(&plan.items[1].assignment), vec![2]);
    assert_eq!(numbers(&plan.items[2].assignment), vec![3]);
    assert_eq!(plan.items[1].range, Some((0.0, 2710.0)));
    assert_eq!(plan.items[2].range, Some((2710.0, 5400.0)));
    assert_eq!(plan.items[1].part, Some(1));
    assert_eq!(plan.items[2].part, Some(2));
    assert_eq!(numbers(&plan.items[3].assignment), vec![4]);
}

#[test]
fn double_episode_without_usable_chapters_stays_one_file() {
    let titles = vec![title(1, 2700.0), title(2, 5400.0), title(3, 2650.0)];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert_eq!(plan.items.len(), 3);
    assert_eq!(numbers(&plan.items[1].assignment), vec![2, 3]);
    assert_eq!(numbers(&plan.items[2].assignment), vec![4]);
}

#[test]
fn short_bonus_titles_become_extras_and_do_not_consume_episodes() {
    let titles = vec![title(1, 2700.0), title(2, 680.0), title(3, 2650.0)];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert!(matches!(
        plan.items[1].assignment,
        Assignment::Extra {
            extra: ExtraKind::Other,
            ..
        }
    ));
    assert!(plan.items[1].confidence < 0.7);
    assert_eq!(numbers(&plan.items[2].assignment), vec![2]);
}

#[test]
fn classic_serial_parts_of_25_minutes() {
    let titles: Vec<Title> = (1..=4)
        .map(|n| title(n, 1480.0 + n as f64 * 10.0))
        .collect();
    let plan = propose_series(&titles, &eps(26, Some(25)), 1, 1, &MatchRules::default());
    let got: Vec<Vec<u32>> = plan.items.iter().map(|i| numbers(&i.assignment)).collect();
    assert_eq!(got, vec![vec![1], vec![2], vec![3], vec![4]]);
}

#[test]
fn large_runtime_deviation_lowers_confidence() {
    let titles = vec![title(1, 2700.0), title(2, 3500.0)];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert!(plan.items[0].confidence >= 0.7);
    assert!(
        plan.items[1].confidence < 0.7,
        "{}",
        plan.items[1].confidence
    );
    assert_eq!(numbers(&plan.items[1].assignment), vec![2]);
    assert!((plan.items[1].deviation_secs.unwrap() - 800.0).abs() < 1.0);
}

#[test]
fn unknown_runtimes_map_sequentially_with_medium_confidence() {
    let titles = vec![title(1, 2700.0), title(2, 2650.0)];
    let plan = propose_series(&titles, &eps(13, None), 1, 1, &MatchRules::default());
    assert_eq!(numbers(&plan.items[1].assignment), vec![2]);
    assert!(plan.items.iter().all(|i| (i.confidence - 0.5).abs() < 0.01));
    assert!(plan.items[0].deviation_secs.is_none());
}

#[test]
fn titles_beyond_the_season_become_unassigned_extras() {
    let titles = vec![title(1, 2700.0), title(2, 2650.0)];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 13, &MatchRules::default());
    assert_eq!(numbers(&plan.items[0].assignment), vec![13]);
    assert!(matches!(plan.items[1].assignment, Assignment::Extra { .. }));
}

#[test]
fn movie_disc_takes_the_longest_selected_title() {
    let titles = vec![title(1, 600.0), title(2, 7200.0), title(3, 120.5)];
    let plan = propose_movie(&titles);
    assert_eq!(plan.items.len(), 3);
    assert!(matches!(plan.items[1].assignment, Assignment::Movie));
    assert!(matches!(plan.items[0].assignment, Assignment::Extra { .. }));
    assert_eq!(plan.items[1].confidence, 1.0);
}

#[test]
fn plan_serializes_for_the_ui() {
    let plan = propose_series(
        &[title(1, 2700.0)],
        &eps(3, Some(45)),
        1,
        1,
        &MatchRules::default(),
    );
    let v = serde_json::to_value(&plan).unwrap();
    assert_eq!(v["items"][0]["assignment"]["kind"], "episodes");
    assert_eq!(v["items"][0]["assignment"]["numbers"][0], 1);
    assert_eq!(v["items"][0]["titleNumber"], 1);
}

// --- Task_36: alignment instead of greedy matching ---

/// Season 1 with one runtime (minutes) per episode.
fn eps_rt(mins: &[u32]) -> Vec<Episode> {
    let mut e = eps(mins.len() as u32, None);
    for (ep, m) in e.iter_mut().zip(mins) {
        ep.runtime_mins = Some(*m);
    }
    e
}

fn got(plan: &plattenbau_core::matching::MatchPlan) -> Vec<Vec<u32>> {
    plan.items.iter().map(|i| numbers(&i.assignment)).collect()
}

#[test]
fn unmarkierter_play_all_titel_wird_ignoriert_statt_mehrfachfolge() {
    let titles = vec![
        title(1, 2700.0),
        title(2, 2690.0),
        title(3, 10_800.0), // play all: the four episodes together
        title(4, 2710.0),
        title(5, 2700.0),
    ];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert_eq!(got(&plan), vec![vec![1], vec![2], vec![], vec![3], vec![4]]);
    assert!(matches!(plan.items[2].assignment, Assignment::Ignore));
    assert!(plan.items[2].confidence < 0.7, "bitte prüfen");
}

#[test]
fn bonus_in_episodenlaenge_verschiebt_nicht_die_restlichen_folgen() {
    // Episodes 30, 60, 30 min; title 2 is a 31-minute bonus.
    let titles = vec![
        title(1, 1800.0),
        title(2, 1860.0),
        title(3, 3600.0),
        title(4, 1790.0),
    ];
    let plan = propose_series(
        &titles,
        &eps_rt(&[30, 60, 30]),
        1,
        1,
        &MatchRules::default(),
    );
    assert_eq!(got(&plan), vec![vec![1], vec![], vec![2], vec![3]]);
    assert!(matches!(plan.items[1].assignment, Assignment::Extra { .. }));
    assert!(plan.items[1].confidence < 0.7);
}

#[test]
fn fehlende_erste_episode_wird_uebersprungen() {
    // Episode 1 is a 90-minute pilot that is not on this disc.
    let titles = vec![title(1, 2700.0), title(2, 2680.0), title(3, 2710.0)];
    let plan = propose_series(
        &titles,
        &eps_rt(&[90, 45, 45, 45]),
        1,
        1,
        &MatchRules::default(),
    );
    assert_eq!(got(&plan), vec![vec![2], vec![3], vec![4]]);
}

#[test]
fn ein_ausreisser_verschiebt_nicht_die_folgenden_episoden() {
    let titles = vec![
        title(1, 2700.0),
        title(2, 2700.0),
        title(3, 3400.0), // extended cut
        title(4, 2700.0),
        title(5, 2700.0),
    ];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert_eq!(
        got(&plan),
        vec![vec![1], vec![2], vec![3], vec![4], vec![5]]
    );
    assert!(plan.items[2].confidence < 0.7);
    assert!(plan.items[0].confidence >= 0.7);
}

#[test]
fn episoden_mit_unterschiedlicher_laufzeit() {
    // 22-minute episodes with a 44-minute special in the middle.
    let titles = vec![
        title(1, 1320.0),
        title(2, 2650.0),
        title(3, 1310.0),
        title(4, 1330.0),
    ];
    let plan = propose_series(
        &titles,
        &eps_rt(&[22, 44, 22, 22]),
        1,
        1,
        &MatchRules::default(),
    );
    assert_eq!(got(&plan), vec![vec![1], vec![2], vec![3], vec![4]]);
    assert!(plan.items.iter().all(|i| i.confidence >= 0.7));
}

#[test]
fn doppelfolge_neben_zwei_einzelfolgen_bleibt_doppelfolge() {
    // Sum of the neighbours is also ~5400 s: not a play-all title (only two parts).
    let titles = vec![title(1, 2700.0), title(2, 5400.0), title(3, 2650.0)];
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert_eq!(got(&plan), vec![vec![1], vec![2, 3], vec![4]]);
}

#[test]
fn alles_passt_bleibt_sicher() {
    let titles: Vec<Title> = (1..=6).map(|n| title(n, 2690.0 + n as f64)).collect();
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 7, &MatchRules::default());
    assert_eq!(
        got(&plan),
        vec![vec![7], vec![8], vec![9], vec![10], vec![11], vec![12]]
    );
    assert!(plan.items.iter().all(|i| i.confidence >= 0.9));
}

// --- Calibration: metadata runtimes are slot lengths (TVmaze: 30 min for a
// 21-minute sitcom). Real titles of "Two and a Half Men" S1 D1. ---

fn two_and_a_half_men() -> Vec<Title> {
    vec![
        title(3, 1317.72),
        title(4, 1240.48),
        title(5, 1235.68),
        title(6, 1239.80),
        title(7, 1073.60),
        title(8, 1203.40),
        title(10, 342.0),
    ]
}

#[test]
fn sendeplatz_laufzeiten_werden_an_die_titel_angepasst() {
    let plan = propose_series(
        &two_and_a_half_men(),
        &eps(24, Some(30)),
        1,
        1,
        &MatchRules::default(),
    );
    assert_eq!(
        got(&plan),
        vec![vec![1], vec![2], vec![3], vec![4], vec![5], vec![6], vec![]]
    );
    let sure = plan.items[..6]
        .iter()
        .filter(|i| i.confidence >= 0.7)
        .count();
    assert!(
        sure >= 5,
        "{:?}",
        plan.items.iter().map(|i| i.confidence).collect::<Vec<_>>()
    );
    assert!(plan.items[0].deviation_secs.unwrap().abs() < 120.0);
}

#[test]
fn unmarkierter_play_all_bei_sendeplatz_laufzeiten() {
    let mut titles = vec![title(1, 7310.68)];
    titles.extend(two_and_a_half_men());
    let plan = propose_series(&titles, &eps(24, Some(30)), 1, 1, &MatchRules::default());
    assert!(matches!(plan.items[0].assignment, Assignment::Ignore));
    assert_eq!(numbers(&plan.items[1].assignment), vec![1]);
    assert_eq!(numbers(&plan.items[6].assignment), vec![6]);
}

#[test]
fn keine_kalibrierung_bei_doppelfolgen_oder_wenigen_titeln() {
    // Titles twice the runtime: double episodes, not a slot problem.
    let titles = vec![title(1, 2640.0), title(2, 2650.0), title(3, 2630.0)];
    let plan = propose_series(&titles, &eps(24, Some(22)), 1, 1, &MatchRules::default());
    assert_eq!(got(&plan), vec![vec![1, 2], vec![3, 4], vec![5, 6]]);
    // Two titles are too few to trust a scale.
    let titles = vec![title(1, 1260.0), title(2, 1250.0)];
    let plan = propose_series(&titles, &eps(24, Some(30)), 1, 1, &MatchRules::default());
    assert!((plan.items[0].deviation_secs.unwrap() + 540.0).abs() < 1.0);
}

#[test]
fn unlesbarer_titel_zwischen_folge_und_extra_frisst_keine_episode() {
    use plattenbau_core::matching::propose_series_with_unreadable;
    use plattenbau_core::source::UnreadableTitle;
    let broken = UnreadableTitle {
        number: 9,
        name: "Titel 9".into(),
        reason: "leer".into(),
    };
    let plan = propose_series_with_unreadable(
        &two_and_a_half_men(),
        &[broken],
        &eps(24, Some(22)),
        1,
        1,
        &MatchRules::default(),
    );
    let nums: Vec<(u32, Vec<u32>)> = plan
        .items
        .iter()
        .map(|i| (i.title_number, numbers(&i.assignment)))
        .collect();
    assert_eq!(
        nums,
        vec![
            (3, vec![1]),
            (4, vec![2]),
            (5, vec![3]),
            (6, vec![4]),
            (7, vec![5]),
            (8, vec![6]),
            (9, vec![]),
            (10, vec![]),
        ]
    );
}

#[test]
fn startepisode_zaehlt_keine_extras() {
    let titles = two_and_a_half_men(); // 6 episodes + one 5.7-minute extra
    assert_eq!(estimate_start_episode(&titles, 1, 24), 1);
    assert_eq!(estimate_start_episode(&titles, 2, 24), 7);
    assert_eq!(estimate_start_episode(&titles, 4, 24), 19);
}

mod start_by_runtime {
    use super::*;
    use plattenbau_core::matching::refine_start_by_runtime;

    fn titles(mins: &[f64]) -> Vec<Title> {
        mins.iter()
            .enumerate()
            .map(|(i, m)| title(i as u32 + 1, m * 60.0))
            .collect()
    }

    #[test]
    fn markante_laufzeiten_finden_die_startfolge() {
        // Episodes 5-8 are the only run 30, 22, 22, 60 in the season.
        let e = eps_rt(&[22, 22, 45, 22, 30, 22, 22, 60, 22, 22]);
        let t = titles(&[30.2, 21.8, 22.1, 59.5]);
        assert_eq!(refine_start_by_runtime(&t, &e, 1), 5);
    }

    #[test]
    fn gleichfoermige_laufzeiten_behalten_die_schaetzung() {
        let e = eps_rt(&[22; 12]);
        let t = titles(&[22.0, 22.3, 21.9]);
        assert_eq!(refine_start_by_runtime(&t, &e, 4), 4);
    }

    #[test]
    fn passt_die_schaetzung_gut_genug_bleibt_sie() {
        let e = eps_rt(&[22, 22, 45, 22, 30, 22, 22, 60, 22, 22]);
        let t = titles(&[22.0, 22.0]);
        assert_eq!(refine_start_by_runtime(&t, &e, 1), 1);
    }

    #[test]
    fn ohne_laufzeiten_bleibt_die_schaetzung() {
        let e = eps(10, None);
        assert_eq!(refine_start_by_runtime(&titles(&[30.0, 60.0]), &e, 3), 3);
    }
}

#[test]
fn bekannte_struktur_ohne_play_all_flag_ist_eine_mehrfachfolge() {
    // The IFO says title 3 has cells of its own: a 4-part special, not play all.
    let mut titles = vec![
        title(1, 2700.0),
        title(2, 2690.0),
        title(3, 10_800.0),
        title(4, 2710.0),
        title(5, 2700.0),
    ];
    for t in &mut titles {
        t.structure_known = true;
    }
    let plan = propose_series(&titles, &eps(13, Some(45)), 1, 1, &MatchRules::default());
    assert!(
        !matches!(plan.items[2].assignment, Assignment::Ignore),
        "{:?}",
        plan.items[2].assignment
    );
}
