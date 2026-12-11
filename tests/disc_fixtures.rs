//! Replays real disc structures (tests/fixtures/discs/*.json) through the
//! whole recognition chain: flags → series/movie → episode plan. No drive,
//! no internet. A new problem disc is one more JSON file (see docs/testing.md).

use std::collections::BTreeMap;
use std::path::Path;

use plattenbau_core::disclabel::parse_disc_label;
use plattenbau_core::matching::{
    Assignment, CONFIDENT_KIND, MatchRules, estimate_start_episode, guess_kind,
    propose_series_with_unreadable,
};
use plattenbau_core::metadata::{Episode, MediaKind};
use plattenbau_core::source::{
    FlagRules, SourceAnalysis, Structure, TitleFlag, flag_titles_with_structure,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Expect {
    kind: String,
    season: Option<u32>,
    disc: Option<u32>,
    start_episode: u32,
    /// Title number → flag kind ("playAll", "short", "duplicate") or null = none.
    flags: BTreeMap<String, Option<String>>,
    /// Title number → "S01E03", "extra", "ignore" or "unreadable".
    plan: BTreeMap<String, String>,
}

fn checked() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    label: String,
    /// Exported by the app with a pre-filled `expect`: only parsed until a
    /// person has checked it and set this to `true` (or removed it).
    #[serde(default = "checked")]
    expect_checked: bool,
    expect: Expect,
    episodes: Vec<Episode>,
    structure: BTreeMap<String, Vec<(u64, u64)>>,
    analysis: SourceAnalysis,
}

fn flag_name(f: &TitleFlag) -> &'static str {
    match f {
        TitleFlag::Short => "short",
        TitleFlag::Duplicate { .. } => "duplicate",
        TitleFlag::PlayAll => "playAll",
        TitleFlag::Variant { .. } => "variant",
        TitleFlag::Part { .. } => "part",
    }
}

fn plan_name(a: &Assignment) -> String {
    match a.episodes() {
        Some((s, n, _)) => n
            .iter()
            .map(|e| format!("S{s:02}E{e:02}"))
            .collect::<Vec<_>>()
            .join("-"),
        None => match a {
            Assignment::Extra { .. } => "extra".into(),
            Assignment::Ignore => "ignore".into(),
            Assignment::Unreadable { .. } => "unreadable".into(),
            Assignment::Movie => "movie".into(),
            _ => unreachable!(),
        },
    }
}

/// Runs one fixture; returns the differences (empty = all as expected).
fn replay(f: Fixture, episodes: &[Episode]) -> Vec<String> {
    let mut diffs = Vec::new();
    let mut titles = f.analysis.titles.clone();
    let structure: Structure = f
        .structure
        .iter()
        .map(|(k, v)| (k.parse().unwrap(), v.clone()))
        .collect();
    flag_titles_with_structure(&mut titles, &FlagRules::default(), &structure);
    for (n, want) in &f.expect.flags {
        let t = titles.iter().find(|t| t.number.to_string() == *n).unwrap();
        let got = t.flags.first().map(flag_name);
        if got != want.as_deref() {
            diffs.push(format!("Titel {n}: Flag {got:?}, erwartet {want:?}"));
        }
    }

    let label = parse_disc_label(&f.label);
    if (label.season, label.disc) != (f.expect.season, f.expect.disc) {
        diffs.push(format!("Label: {label:?}"));
    }
    let kind = guess_kind(&titles, &label);
    let want = if f.expect.kind == "series" {
        MediaKind::Series
    } else {
        MediaKind::Movie
    };
    if kind.kind != Some(want) || kind.confidence < CONFIDENT_KIND {
        diffs.push(format!("Art: {kind:?}"));
    }

    let season = f.expect.season.unwrap_or(1);
    let start = estimate_start_episode(&titles, f.expect.disc.unwrap_or(1), episodes.len() as u32);
    if start != f.expect.start_episode {
        diffs.push(format!(
            "Startepisode {start}, erwartet {}",
            f.expect.start_episode
        ));
    }
    let plan = propose_series_with_unreadable(
        &titles,
        &f.analysis.unreadable,
        episodes,
        season,
        start,
        &MatchRules::default(),
    );
    for (n, want) in &f.expect.plan {
        let got: Vec<String> = plan
            .items
            .iter()
            .filter(|i| i.title_number.to_string() == *n)
            .map(|i| plan_name(&i.assignment))
            .collect();
        if got != [want.clone()] {
            diffs.push(format!("Titel {n}: {got:?}, erwartet {want}"));
        }
    }
    diffs
}

fn fixtures() -> Vec<(String, Fixture)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/discs");
    let mut out: Vec<(String, Fixture)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let f = serde_json::from_str(&std::fs::read_to_string(&p).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p.file_name().unwrap().to_string_lossy().into_owned(), f)
        })
        .filter(|(_, f): &(String, Fixture)| f.expect_checked)
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn echte_discs_werden_richtig_erkannt() {
    let all = fixtures();
    assert!(!all.is_empty());
    let mut failures = Vec::new();
    for (name, f) in all {
        let eps = f.episodes.clone();
        for d in replay(f, &eps) {
            failures.push(format!("{name}: {d}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Same discs with exact (TMDB-like) runtimes instead of the stored ones.
#[test]
fn echte_discs_auch_mit_genauen_laufzeiten() {
    let mut failures = Vec::new();
    for (name, f) in fixtures() {
        let mut eps = f.episodes.clone();
        // Median of the episode titles as each episode's runtime.
        let mut durs: Vec<f64> = f
            .expect
            .plan
            .iter()
            .filter(|(_, p)| p.starts_with('S'))
            .filter_map(|(n, _)| {
                f.analysis
                    .titles
                    .iter()
                    .find(|t| t.number.to_string() == *n)
                    .map(|t| t.duration_secs)
            })
            .collect();
        durs.sort_by(f64::total_cmp);
        let mins = (durs[durs.len() / 2] / 60.0).round() as u32;
        for e in &mut eps {
            e.runtime_mins = Some(mins);
        }
        for d in replay(f, &eps) {
            failures.push(format!("{name}: {d}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Two and a Half Men S12 D1: titles 3–9 are titles 11–17 plus a 0.48 s
/// filler cell. Exactly the eight episodes are proposed, none twice.
#[test]
fn fuellzellen_titel_ergeben_keine_zusaetzlichen_episoden() {
    let (_, f) = fixtures()
        .into_iter()
        .find(|(n, _)| n == "two_and_a_half_men_s12d1.json")
        .expect("Fixture fehlt");
    let mut titles = f.analysis.titles.clone();
    let structure: Structure = f
        .structure
        .iter()
        .map(|(k, v)| (k.parse().unwrap(), v.clone()))
        .collect();
    flag_titles_with_structure(&mut titles, &FlagRules::default(), &structure);
    let selected: Vec<u32> = titles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.number)
        .collect();
    assert_eq!(selected, vec![1, 11, 12, 13, 14, 15, 16, 17]);
    let plan = propose_series_with_unreadable(
        &titles,
        &f.analysis.unreadable,
        &f.episodes,
        12,
        1,
        &MatchRules::default(),
    );
    let got: Vec<(u32, String)> = plan
        .items
        .iter()
        .filter(|i| i.assignment.episodes().is_some())
        .map(|i| (i.title_number, plan_name(&i.assignment)))
        .collect();
    let want: Vec<(u32, String)> = [1, 11, 12, 13, 14, 15, 16, 17]
        .iter()
        .enumerate()
        .map(|(i, n)| (*n, format!("S12E{:02}", i + 1)))
        .collect();
    assert_eq!(got, want);
}
