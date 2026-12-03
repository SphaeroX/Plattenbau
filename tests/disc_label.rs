use plattenbau_core::disclabel::{DiscGuess, parse_disc_label};

fn g(query: &str, season: Option<u32>, disc: Option<u32>, year: Option<i32>) -> DiscGuess {
    DiscGuess {
        query: query.into(),
        season,
        disc,
        year,
    }
}

#[test]
fn parses_realistic_disc_labels() {
    let cases = [
        ("DOCTOR_WHO_S1_D2", g("Doctor Who", Some(1), Some(2), None)),
        (
            "DOCTOR_WHO_SERIES_1_DISC_2",
            g("Doctor Who", Some(1), Some(2), None),
        ),
        (
            "DOCTOR_WHO_SEASON1_DISC3",
            g("Doctor Who", Some(1), Some(3), None),
        ),
        ("DR_WHO_S4D1", g("Dr Who", Some(4), Some(1), None)),
        (
            "DOCTOR_WHO_1963_VOL_3",
            g("Doctor Who", None, Some(3), Some(1963)),
        ),
        (
            "Doctor.Who.2005.S02.D01.PAL",
            g("Doctor Who", Some(2), Some(1), Some(2005)),
        ),
        (
            "STAR_TREK_TNG_S3_D4",
            g("Star Trek Tng", Some(3), Some(4), None),
        ),
        (
            "FRIENDS_STAFFEL_5_DISC_1",
            g("Friends", Some(5), Some(1), None),
        ),
        ("SHERLOCK_SERIES2", g("Sherlock", Some(2), None, None)),
        ("THE_MATRIX", g("The Matrix", None, None, None)),
        ("INCEPTION_2010", g("Inception", None, None, Some(2010))),
        ("LOTR_FOTR_DISC_1", g("Lotr Fotr", None, Some(1), None)),
        ("MOVIE_DVD9_PAL_R2", g("Movie", None, None, None)),
        (
            "Babylon 5 - Staffel 2 - DVD 3",
            g("Babylon 5", Some(2), Some(3), None),
        ),
        ("TATORT_DVD_2", g("Tatort", None, Some(2), None)),
        (
            "Doctor Who S01 Disc 1 (2005)",
            g("Doctor Who", Some(1), Some(1), Some(2005)),
        ),
        ("DOCTOR_WHO_ST1_D3", g("Doctor Who", Some(1), Some(3), None)),
        ("1984", g("1984", None, None, None)),
    ];
    for (label, expected) in cases {
        assert_eq!(parse_disc_label(label), expected, "label {label}");
    }
}

#[test]
fn empty_label_gives_empty_query() {
    assert_eq!(parse_disc_label(""), g("", None, None, None));
    assert_eq!(parse_disc_label("___"), g("", None, None, None));
}

// Real label (Two and a Half Men, Season 1, Disc 1): "YR" = year = season.
#[test]
fn yr_und_year_sind_staffeln() {
    let g = parse_disc_label("TWO_AND_A_HALF_MEN_YR1_DISC1");
    assert_eq!(g.query, "Two And A Half Men");
    assert_eq!((g.season, g.disc), (Some(1), Some(1)));
    let g = parse_disc_label("FRIENDS_YEAR_3_DISC_2");
    assert_eq!((g.season, g.disc), (Some(3), Some(2)));
    assert_eq!(g.query, "Friends");
    // "Year" inside a title without a number stays part of the title.
    let g = parse_disc_label("THE_YEAR_OF_LIVING_DANGEROUSLY");
    assert_eq!(g.season, None);
    assert_eq!(g.query, "The Year Of Living Dangerously");
}

#[test]
fn zahlwoerter_und_weitere_schreibweisen() {
    let cases = [
        (
            "DEXTER_SEASON_TWO_DISC_ONE",
            g("Dexter", Some(2), Some(1), None),
        ),
        (
            "LOST_STAFFEL_DREI_DVD_VIER",
            g("Lost", Some(3), Some(4), None),
        ),
        ("FRIENDS_S1_D1OF4", g("Friends", Some(1), Some(1), None)),
        (
            "FRIENDS_SEASON_3_DISC_2_OF_4",
            g("Friends", Some(3), Some(2), None),
        ),
        ("SCRUBS_SEA1_DISC2", g("Scrubs", Some(1), Some(2), None)),
        ("SCRUBS_SSN_4_D_1", g("Scrubs", Some(4), Some(1), None)),
        (
            "24_SEASON_TEN_DISC_TWELVE",
            g("24", Some(10), Some(12), None),
        ),
        // Number words only right after a season/disc word.
        (
            "ONE_TREE_HILL_S2_D3",
            g("One Tree Hill", Some(2), Some(3), None),
        ),
        ("THE_TWO_TOWERS", g("The Two Towers", None, None, None)),
    ];
    for (label, expected) in cases {
        assert_eq!(parse_disc_label(label), expected, "label {label}");
    }
}

#[test]
fn generische_labels_geben_keine_suche() {
    for label in [
        "DVD_VIDEO",
        "DVDVIDEO",
        "VIDEO_TS",
        "BDMV",
        "BDROM",
        "LOGICAL_VOLUME_ID",
        "DISC",
        "DVD",
    ] {
        let g = parse_disc_label(label);
        assert_eq!(g.query, "", "label {label}: {g:?}");
    }
}
