use std::path::PathBuf;

use plattenbau_core::source::{FlagRules, Title, TitleFlag, TitleInput, flag_titles};

fn title(n: u32, secs: f64, chapters: usize) -> Title {
    let mut t = Title::empty(
        n,
        TitleInput::DvdTitle {
            path: PathBuf::from("x"),
            title: n,
        },
    );
    t.duration_secs = secs;
    t.chapters = (0..chapters)
        .map(|i| plattenbau_core::source::Chapter {
            start_secs: i as f64,
            end_secs: i as f64 + 1.0,
            title: None,
        })
        .collect();
    t
}

fn flags(ts: &[Title]) -> Vec<Vec<TitleFlag>> {
    ts.iter().map(|t| t.flags.clone()).collect()
}

#[test]
fn normal_episodes_are_not_flagged_and_selected() {
    let mut ts = vec![
        title(1, 2688.0, 6),
        title(2, 2671.0, 6),
        title(3, 2676.0, 6),
    ];
    flag_titles(&mut ts, &FlagRules::default());
    assert!(flags(&ts).iter().all(|f| f.is_empty()));
    assert!(ts.iter().all(|t| t.selected));
}

#[test]
fn short_titles_are_flagged() {
    let mut ts = vec![title(1, 2688.0, 6), title(2, 14.0, 1)];
    flag_titles(&mut ts, &FlagRules::default());
    assert_eq!(ts[1].flags, vec![TitleFlag::Short]);
    assert!(!ts[1].selected);
}

#[test]
fn duplicates_reference_the_first_title() {
    let mut ts = vec![
        title(1, 2688.0, 6),
        title(2, 2688.4, 6),
        title(3, 2688.0, 5),
    ];
    flag_titles(&mut ts, &FlagRules::default());
    assert!(ts[0].flags.is_empty());
    assert_eq!(ts[1].flags, vec![TitleFlag::Duplicate { of: 1 }]);
    assert!(
        ts[2].flags.is_empty(),
        "different chapter count is not a duplicate"
    );
}

#[test]
fn play_all_title_is_detected() {
    let mut ts = vec![
        title(1, 2688.0, 6),
        title(2, 2671.0, 6),
        title(3, 2676.0, 6),
        title(4, 2690.0, 6),
        title(5, 10727.0, 24),
        title(6, 680.0, 1),
    ];
    flag_titles(&mut ts, &FlagRules::default());
    assert_eq!(ts[4].flags, vec![TitleFlag::PlayAll]);
    assert!(ts[5].flags.is_empty(), "bonus feature stays selectable");
    assert!(ts[0].flags.is_empty());
}

#[test]
fn single_long_movie_is_not_play_all() {
    let mut ts = vec![title(1, 6600.0, 20), title(2, 120.0, 1)];
    flag_titles(&mut ts, &FlagRules::default());
    assert!(ts[0].flags.is_empty());
}
