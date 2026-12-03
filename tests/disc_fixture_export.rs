//! Task_41: export a disc's structure as a replay fixture (tests/disc_fixtures.rs).

use std::path::PathBuf;

use plattenbau_core::matching::{Assignment, MatchPlan, PlanItem};
use plattenbau_core::metadata::Episode;
use plattenbau_core::report::disc_fixture;
use plattenbau_core::source::{
    SourceAnalysis, Structure, Title, TitleFlag, TitleInput, UnreadableTitle,
};

fn analysis() -> SourceAnalysis {
    let title = |n: u32, secs: f64| {
        let mut t = Title::empty(
            n,
            TitleInput::DvdTitle {
                path: PathBuf::from("E:/"),
                title: n,
            },
        );
        t.duration_secs = secs;
        t
    };
    let mut play_all = title(1, 2600.0);
    play_all.flags = vec![TitleFlag::PlayAll];
    play_all.selected = false;
    let mut a: SourceAnalysis = serde_json::from_value(serde_json::json!({
        "kind": "dvd", "name": "SHOW_S1_D1", "path": "E:/", "titles": [],
        "warnings": ["Titel 4 konnte nicht gelesen werden: E:/: kaputt"],
        "unreadable": [], "discId": "0123456789abcdef"
    }))
    .unwrap();
    a.titles = vec![play_all, title(2, 1300.0), title(3, 1290.0)];
    a.unreadable = vec![UnreadableTitle {
        number: 4,
        name: "Titel 4".into(),
        reason: "E:/: Invalid data".into(),
    }];
    a
}

fn episodes() -> Vec<Episode> {
    (1..=3)
        .map(|n| Episode {
            season: 1,
            number: n,
            title: format!("Geheimer Titel {n}"),
            overview: "Handlung".into(),
            air_date: Some("2003-09-22".into()),
            runtime_mins: Some(22),
            still: None,
            source: "tmdb".into(),
        })
        .collect()
}

fn plan() -> MatchPlan {
    let item = |n: u32, a: Assignment| PlanItem {
        title_number: n,
        part: None,
        range: None,
        duration_secs: 0.0,
        assignment: a,
        confidence: 1.0,
        deviation_secs: None,
    };
    MatchPlan {
        items: vec![
            item(
                2,
                Assignment::Episodes {
                    season: 1,
                    numbers: vec![1],
                },
            ),
            item(
                3,
                Assignment::NamedEpisodes {
                    season: 1,
                    numbers: vec![2, 3],
                    title: "x".into(),
                },
            ),
            item(
                4,
                Assignment::Unreadable {
                    reason: "kaputt".into(),
                },
            ),
        ],
    }
}

fn structure() -> Structure {
    [
        (1, vec![(10, 20), (21, 30)]),
        (2, vec![(10, 20)]),
        (3, vec![(21, 30)]),
    ]
    .into()
}

#[test]
fn enthaelt_keine_pfade_keine_disc_id_und_keine_episodentexte() {
    let v = disc_fixture(&analysis(), &structure(), &episodes(), Some(&plan()), 1);
    let s = serde_json::to_string(&v).unwrap();
    assert!(!s.contains("E:/"), "{s}");
    assert!(!s.contains("0123456789abcdef"));
    assert!(!s.contains("Geheimer Titel") && !s.contains("Handlung"));
    assert_eq!(v["label"], "SHOW_S1_D1");
    assert_eq!(v["origin"], "real");
    assert_eq!(v["episodes"][0]["runtimeMins"], 22);
    assert_eq!(v["structure"]["1"], serde_json::json!([[10, 20], [21, 30]]));
}

#[test]
fn erwartung_ist_vorausgefuellt_und_als_ungeprueft_markiert() {
    let v = disc_fixture(&analysis(), &structure(), &episodes(), Some(&plan()), 1);
    let e = &v["expect"];
    assert_eq!(v["expectChecked"], false);
    assert_eq!(e["kind"], "series");
    assert_eq!(
        (
            e["season"].clone(),
            e["disc"].clone(),
            e["startEpisode"].clone()
        ),
        (1.into(), 1.into(), 1.into())
    );
    assert_eq!(e["flags"]["1"], "playAll");
    assert_eq!(e["flags"]["2"], serde_json::Value::Null);
    assert_eq!(e["plan"]["2"], "S01E01");
    assert_eq!(e["plan"]["3"], "S01E02-S01E03");
    assert_eq!(e["plan"]["4"], "unreadable");
}

#[test]
fn ohne_plan_bleibt_die_erwartung_leer_aber_gueltig() {
    let v = disc_fixture(&analysis(), &Structure::new(), &[], None, 1);
    assert_eq!(v["expect"]["plan"], serde_json::json!({}));
    assert_eq!(v["expectChecked"], false);
    let back: SourceAnalysis = serde_json::from_value(v["analysis"].clone()).unwrap();
    assert_eq!(back.titles.len(), 3);
}
