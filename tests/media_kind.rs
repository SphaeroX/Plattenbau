//! Task_35: does a disc hold a movie or episodes of a series?

use std::path::PathBuf;

use plattenbau_core::disclabel::{DiscGuess, parse_disc_label};
use plattenbau_core::matching::{CONFIDENT_KIND, guess_kind};
use plattenbau_core::metadata::MediaKind;
use plattenbau_core::source::{Title, TitleFlag, TitleInput};

fn t(n: u32, mins: f64) -> Title {
    let mut t = Title::empty(
        n,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: n,
        },
    );
    t.duration_secs = mins * 60.0;
    t
}

fn flagged(n: u32, mins: f64, flag: TitleFlag) -> Title {
    let mut x = t(n, mins);
    x.flags = vec![flag];
    x.selected = false;
    x
}

fn label(s: &str) -> DiscGuess {
    parse_disc_label(s)
}

#[test]
fn film_mit_extras() {
    let g = guess_kind(
        &[t(1, 112.0), t(2, 4.0), t(3, 12.0), t(4, 2.5)],
        &label("INCEPTION"),
    );
    assert_eq!(g.kind, Some(MediaKind::Movie));
    assert!(g.confidence >= CONFIDENT_KIND);
    assert!(g.reason.contains("1:52"), "{}", g.reason);
    assert!(g.reason.contains("Film"), "{}", g.reason);
}

#[test]
fn kurzer_film_mit_extras() {
    let g = guess_kind(&[t(1, 76.0), t(2, 8.0), t(3, 20.0)], &label("ANIMATION"));
    assert_eq!(g.kind, Some(MediaKind::Movie));
    assert!(g.confidence >= CONFIDENT_KIND);
}

#[test]
fn seriendisc_mit_mehreren_episoden() {
    let titles = [t(1, 44.0), t(2, 43.0), t(3, 45.0), t(4, 44.5), t(5, 3.0)];
    let g = guess_kind(&titles, &label("LOST"));
    assert_eq!(g.kind, Some(MediaKind::Series));
    assert!(g.confidence >= CONFIDENT_KIND);
    assert!(g.reason.contains("4 Titel"), "{}", g.reason);
    assert!(g.reason.contains("Serie"), "{}", g.reason);
}

#[test]
fn play_all_titel_macht_keinen_film() {
    let titles = [
        flagged(1, 176.0, TitleFlag::PlayAll),
        t(2, 44.0),
        t(3, 44.0),
        t(4, 44.0),
        t(5, 44.0),
    ];
    let g = guess_kind(&titles, &label("SHOW"));
    assert_eq!(g.kind, Some(MediaKind::Series));
}

#[test]
fn unmarkierter_play_all_titel_wird_als_summe_erkannt() {
    // Not flagged by the analysis, but the long title is the sum of the others.
    let titles = [t(1, 88.2), t(2, 22.0), t(3, 22.1), t(4, 22.0), t(5, 22.1)];
    let g = guess_kind(&titles, &label("SITCOM"));
    assert_eq!(g.kind, Some(MediaKind::Series));
}

#[test]
fn zwei_folgen_bleiben_serie() {
    let g = guess_kind(&[t(1, 24.0), t(2, 23.0)], &label("CARTOON"));
    assert_eq!(g.kind, Some(MediaKind::Series));
}

#[test]
fn staffel_im_namen_schlaegt_laufzeiten() {
    // Feature-length episodes (Doctor Who specials) on a season disc.
    let g = guess_kind(&[t(1, 72.0), t(2, 5.0)], &label("DOCTOR_WHO_S4_D6"));
    assert_eq!(g.kind, Some(MediaKind::Series));
    assert!(g.confidence >= CONFIDENT_KIND);
    assert!(g.reason.contains("Staffel"), "{}", g.reason);
}

#[test]
fn zwei_lange_titel_sind_unsicher() {
    let g = guess_kind(&[t(1, 95.0), t(2, 101.0)], &label("DOUBLE_FEATURE"));
    assert!(g.confidence < CONFIDENT_KIND, "{g:?}");
}

#[test]
fn duplikate_und_kurze_titel_zaehlen_nicht() {
    let titles = [
        t(1, 105.0),
        flagged(2, 105.0, TitleFlag::Duplicate { of: 1 }),
        flagged(3, 0.5, TitleFlag::Short),
    ];
    let g = guess_kind(&titles, &label("FILM"));
    assert_eq!(g.kind, Some(MediaKind::Movie));
}

#[test]
fn leere_disc_ist_unbekannt() {
    let g = guess_kind(&[], &label("X"));
    assert_eq!(g.kind, None);
    assert_eq!(g.confidence, 0.0);
    let g = guess_kind(&[flagged(1, 0.3, TitleFlag::Short)], &label("X"));
    assert_eq!(g.kind, None);
}

#[test]
fn echte_sitcom_disc_ohne_staffel_im_namen() {
    // Two and a Half Men S1 D1: play-all flagged (structure), 6 episodes, extra, menus.
    let mut titles = vec![
        flagged(1, 121.8, TitleFlag::PlayAll),
        flagged(2, 0.2, TitleFlag::Short),
    ];
    for (n, m) in [
        (3, 22.0),
        (4, 20.7),
        (5, 20.6),
        (6, 20.7),
        (7, 17.9),
        (8, 20.1),
        (10, 5.7),
    ] {
        titles.push(t(n, m));
    }
    let g = guess_kind(&titles, &label("TWO_AND_A_HALF_MEN"));
    assert_eq!(g.kind, Some(MediaKind::Series));
    assert!(g.confidence >= 0.85, "{g:?}");
}

#[test]
fn drei_gleich_lange_spielfilmlaengen_sind_lange_folgen() {
    // E.g. a crime series with 90-minute episodes.
    let g = guess_kind(
        &[t(1, 88.5), t(2, 89.0), t(3, 87.9), t(4, 3.0)],
        &label("TATORT_BOX"),
    );
    assert_eq!(g.kind, Some(MediaKind::Series));
    assert!(g.confidence >= CONFIDENT_KIND, "{g:?}");
    assert!(g.reason.contains("3 Titel"), "{}", g.reason);
}

#[test]
fn drei_unterschiedlich_lange_filme_bleiben_unsicher() {
    let g = guess_kind(&[t(1, 92.0), t(2, 118.0), t(3, 101.0)], &label("TRILOGY"));
    assert_eq!(g.kind, None, "{g:?}");
}
