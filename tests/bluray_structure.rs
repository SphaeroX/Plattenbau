//! Task_41: on a Blu-ray the playlist segments (clip + in/out) decide
//! duplicates and "play all", like the IFO cells on a DVD.

mod common;

use std::path::Path;

use common::{MplsItem, MplsMark, mpls_bytes};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{TitleFlag, analyze_source};

const T: u32 = 45_000;
const START: u32 = 27_000_000;

/// Fake ffprobe: duration by playlist.
struct Probe(Vec<(u32, f64)>);

impl ProcessRunner for Probe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let playlist: u32 = args
            .windows(2)
            .find(|w| w[0] == "-playlist")
            .and_then(|w| w[1].parse().ok())
            .unwrap_or(0);
        let d = self
            .0
            .iter()
            .find(|(n, _)| *n == playlist)
            .map_or(0.0, |x| x.1);
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: serde_json::json!({
                "streams": [{"index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080}],
                "format": {"duration": d.to_string()},
                "chapters": []
            })
            .to_string(),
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

fn item(clip: &str, secs: u32) -> MplsItem {
    MplsItem::new(clip, START, START + secs * T)
}

#[test]
fn segmente_entscheiden_ueber_duplikat_und_play_all() {
    let mark = |s: u32| MplsMark {
        kind: 1,
        playitem: 0,
        ticks: START + s * T,
    };
    let d = common::fake_bluray_with_playlists(
        "bd-structure",
        &[
            (
                "00800.mpls",
                mpls_bytes(&[item("00001", 1300), item("00002", 1300)], &[]),
            ),
            ("00801.mpls", mpls_bytes(&[item("00001", 1300)], &[])),
            (
                "00802.mpls",
                mpls_bytes(&[item("00002", 1300)], &[mark(600)]),
            ),
            // Same clip and range as 801, other chapter marks: still the same.
            (
                "00803.mpls",
                mpls_bytes(&[item("00001", 1300)], &[mark(0), mark(650)]),
            ),
            // Same length as 801, but its own clip: a separate episode.
            ("00804.mpls", mpls_bytes(&[item("00003", 1300)], &[])),
        ],
    );
    let runner = Probe(vec![
        (800, 2600.0),
        (801, 1300.0),
        (802, 1300.0),
        (803, 1300.0),
        (804, 1300.0),
    ]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let flags = |n: u32| {
        a.titles
            .iter()
            .find(|t| t.number == n)
            .unwrap()
            .flags
            .clone()
    };
    assert_eq!(flags(800), vec![TitleFlag::PlayAll]);
    assert!(flags(801).is_empty());
    assert!(flags(802).is_empty());
    assert_eq!(flags(803), vec![TitleFlag::Duplicate { of: 801 }]);
    assert!(flags(804).is_empty(), "eigener Clip, kein Duplikat");
}

#[test]
fn episodenreihenfolge_folgt_der_play_all_playlist() {
    // Playlist numbers out of broadcast order: 801 is the second episode.
    let d = common::fake_bluray_with_playlists(
        "bd-structure-order",
        &[
            (
                "00800.mpls",
                mpls_bytes(
                    &[
                        item("00001", 1300),
                        item("00002", 1310),
                        item("00003", 1290),
                    ],
                    &[],
                ),
            ),
            ("00801.mpls", mpls_bytes(&[item("00002", 1310)], &[])),
            ("00802.mpls", mpls_bytes(&[item("00003", 1290)], &[])),
            ("00803.mpls", mpls_bytes(&[item("00001", 1300)], &[])),
            ("00810.mpls", mpls_bytes(&[item("00009", 300)], &[])),
        ],
    );
    let runner = Probe(vec![
        (800, 3900.0),
        (801, 1310.0),
        (802, 1290.0),
        (803, 1300.0),
        (810, 300.0),
    ]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let selected: Vec<u32> = a
        .titles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.number)
        .collect();
    assert_eq!(
        selected,
        vec![803, 801, 802, 810],
        "Folgen in Play-All-Reihenfolge, Rest danach"
    );
}

#[test]
fn separat_kodierte_gesamtfassung_wird_per_laenge_erkannt() {
    // 800 is its own clip (a re-encoded reel of 801 + 802): the structure
    // cannot tell, the length sum can.
    let d = common::fake_bluray_with_playlists(
        "bd-structure-reel",
        &[
            ("00800.mpls", mpls_bytes(&[item("00009", 2600)], &[])),
            ("00801.mpls", mpls_bytes(&[item("00001", 1300)], &[])),
            ("00802.mpls", mpls_bytes(&[item("00002", 1300)], &[])),
        ],
    );
    let runner = Probe(vec![(800, 2600.0), (801, 1300.0), (802, 1300.0)]);
    let a = analyze_source(
        &runner,
        Path::new("ffprobe"),
        &d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap();
    let flags = |n: u32| {
        a.titles
            .iter()
            .find(|t| t.number == n)
            .unwrap()
            .flags
            .clone()
    };
    assert_eq!(flags(800), vec![TitleFlag::PlayAll]);
}
