//! Task_33: pure logic of the rescue export (jumps, report, chapters).

use plattenbau_core::rescue::{RescueReport, shift_chapters, skip_for};
use plattenbau_core::source::Chapter;

#[test]
fn spruenge_wachsen_und_bleiben_beim_maximum() {
    assert_eq!(skip_for(0), 2.0);
    assert_eq!(skip_for(1), 5.0);
    assert_eq!(skip_for(2), 15.0);
    assert_eq!(skip_for(3), 60.0);
    assert_eq!(skip_for(4), 300.0);
    assert_eq!(skip_for(40), 300.0);
}

#[test]
fn bericht_ohne_luecken() {
    let r = RescueReport {
        gaps: vec![],
        total_secs: 100.0,
    };
    assert_eq!(r.lost_secs(), 0.0);
    assert_eq!(r.percent(), 0.0);
    assert_eq!(r.summary(), "Keine Lücken.");
}

#[test]
fn bericht_mit_luecken() {
    let r = RescueReport {
        gaps: vec![(2472.0, 2479.0), (3000.0, 3005.0)],
        total_secs: 6000.0,
    };
    assert!((r.lost_secs() - 12.0).abs() < 1e-9);
    assert!((r.percent() - 0.2).abs() < 1e-9);
    assert_eq!(
        r.summary(),
        "2 Lücken, 12 s fehlen (0,2 %): 0:41:12–0:41:19, 0:50:00–0:50:05"
    );
    let one = RescueReport {
        gaps: vec![(10.0, 12.5)],
        total_secs: 100.0,
    };
    assert_eq!(
        one.summary(),
        "1 Lücke, 3 s fehlen (2,5 %): 0:00:10–0:00:13"
    );
}

fn ch(s: f64, e: f64) -> Chapter {
    Chapter {
        start_secs: s,
        end_secs: e,
        title: None,
    }
}

#[test]
fn kapitel_ruecken_um_die_fehlende_zeit_nach_vorn() {
    let chapters = vec![ch(0.0, 100.0), ch(100.0, 200.0), ch(200.0, 300.0)];
    // 10 s fehlen ab 150 s.
    let out = shift_chapters(&chapters, &[(150.0, 160.0)], 0.0);
    assert_eq!(
        out,
        vec![ch(0.0, 100.0), ch(100.0, 190.0), ch(190.0, 290.0)]
    );
}

#[test]
fn kapitel_ganz_in_einer_luecke_entfaellt_und_range_start_zaehlt() {
    let chapters = vec![ch(50.0, 100.0), ch(100.0, 110.0), ch(110.0, 200.0)];
    let out = shift_chapters(&chapters, &[(100.0, 110.0)], 50.0);
    assert_eq!(out, vec![ch(0.0, 50.0), ch(50.0, 140.0)]);
}
