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

// --- Structure from the DVD IFO (cell sectors), real values of
// "Two and a Half Men" season 1 disc 1 ---

mod structure {
    use std::collections::HashMap;

    use super::*;
    use plattenbau_core::source::flag_titles_with_structure;

    type Cells = Vec<(u64, u64)>;

    fn disc() -> (Vec<Title>, HashMap<u32, Cells>) {
        let eps: [(u32, f64, (u64, u64)); 6] = [
            (3, 1317.72, (6205, 492335)),
            (4, 1240.48, (492336, 950399)),
            (5, 1235.68, (950400, 1406006)),
            (6, 1239.80, (1406007, 1863672)),
            (7, 1073.60, (1863673, 2259365)),
            (8, 1203.40, (2259366, 2703063)),
        ];
        let mut ts = vec![title(1, 7310.68, 0), title(2, 12.8, 0)];
        let mut cells: HashMap<u32, Cells> = HashMap::new();
        cells.insert(1, eps.iter().map(|e| e.2).collect());
        cells.insert(2, vec![(2901, 6204)]);
        for (n, d, c) in eps {
            ts.push(title(n, d, 0));
            cells.insert(n, vec![c]);
        }
        ts.push(title(10, 342.0, 0));
        cells.insert(10, vec![(2703122, 2823699)]);
        (ts, cells)
    }

    fn flags_of(ts: &[Title], n: u32) -> Vec<TitleFlag> {
        ts.iter().find(|t| t.number == n).unwrap().flags.clone()
    }

    #[test]
    fn gleich_lange_folgen_mit_eigenen_sektoren_sind_keine_duplikate() {
        let (mut ts, cells) = disc();
        flag_titles_with_structure(&mut ts, &FlagRules::default(), &cells);
        assert!(flags_of(&ts, 6).is_empty(), "Titel 6 ist eine eigene Folge");
        assert!(ts.iter().find(|t| t.number == 6).unwrap().selected);
    }

    #[test]
    fn play_all_wird_ueber_die_zellen_erkannt() {
        let (mut ts, cells) = disc();
        flag_titles_with_structure(&mut ts, &FlagRules::default(), &cells);
        assert_eq!(flags_of(&ts, 1), vec![TitleFlag::PlayAll]);
        for n in 3..=8 {
            assert!(flags_of(&ts, n).is_empty(), "Titel {n}");
        }
        assert_eq!(flags_of(&ts, 2), vec![TitleFlag::Short]);
        assert!(flags_of(&ts, 10).is_empty());
    }

    #[test]
    fn gleiche_zellen_sind_duplikat_auch_bei_abweichender_laenge() {
        let mut ts = vec![
            title(1, 1300.0, 0),
            title(2, 1302.5, 0),
            title(3, 1250.0, 0),
        ];
        let cells: HashMap<u32, Cells> = [
            (1, vec![(100, 200)]),
            (2, vec![(100, 200)]),
            (3, vec![(300, 400)]),
        ]
        .into();
        flag_titles_with_structure(&mut ts, &FlagRules::default(), &cells);
        assert_eq!(flags(&ts)[1], vec![TitleFlag::Duplicate { of: 1 }]);
        assert!(flags(&ts)[2].is_empty());
    }

    #[test]
    fn play_all_mit_gemeinsamem_vorspann() {
        // Each episode = shared intro cell + own cell; play all repeats the intro.
        let mut ts = vec![
            title(1, 3700.0, 0),
            title(2, 1240.0, 0),
            title(3, 1230.0, 0),
            title(4, 1230.0, 0),
        ];
        let intro = (10, 20);
        let cells: HashMap<u32, Cells> = [
            (
                1,
                vec![intro, (100, 200), intro, (201, 300), intro, (301, 400)],
            ),
            (2, vec![intro, (100, 200)]),
            (3, vec![intro, (201, 300)]),
            (4, vec![intro, (301, 400)]),
        ]
        .into();
        flag_titles_with_structure(&mut ts, &FlagRules::default(), &cells);
        assert_eq!(flags(&ts)[0], vec![TitleFlag::PlayAll]);
        assert!(flags(&ts)[1..].iter().all(|f| f.is_empty()));
    }

    #[test]
    fn ohne_struktur_gilt_die_laengenregel() {
        let mut a = vec![title(1, 1240.48, 0), title(2, 1239.80, 0)];
        let mut b = a.clone();
        flag_titles_with_structure(&mut a, &FlagRules::default(), &HashMap::new());
        flag_titles(&mut b, &FlagRules::default());
        assert_eq!(flags(&a), flags(&b));
        assert_eq!(flags(&a)[1], vec![TitleFlag::Duplicate { of: 1 }]);
    }
}
