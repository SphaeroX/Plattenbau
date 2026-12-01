mod common;

use plattenbau_core::bluray::mpls::{MplsError, parse_mpls};

use common::{MplsItem, MplsMark, mpls_bytes};

fn item(clip: &str, in_ticks: u32, out_ticks: u32) -> MplsItem {
    MplsItem::new(clip, in_ticks, out_ticks)
}

/// Playlist whose marks all belong to the first playitem.
fn mpls(items: &[MplsItem], marks: &[(u8, u32)]) -> Vec<u8> {
    let marks: Vec<MplsMark> = marks
        .iter()
        .map(|(kind, ticks)| MplsMark {
            kind: *kind,
            playitem: 0,
            ticks: *ticks,
        })
        .collect();
    mpls_bytes(items, &marks)
}

#[test]
fn parses_playitems_durations_and_streams() {
    let mut a = item("00001", 0, 45_000);
    a.streams = vec![(0x80, 0x1100, "ger".into()), (0x90, 0x1200, "eng".into())];
    let bytes = mpls(&[a, item("00002", 45_000, 90_000)], &[]);
    let p = parse_mpls(&bytes).unwrap();
    assert_eq!(p.playitems.len(), 2);
    assert_eq!(p.playitems[0].clip_id, "00001");
    assert!((p.duration_secs() - 2.0).abs() < 1e-6);
    assert_eq!(p.playitems[0].streams.len(), 2);
    assert_eq!(p.playitems[0].streams[0].lang, "ger");
    assert_eq!(p.playitems[0].streams[1].lang, "eng");
}

#[test]
fn chapter_marks_become_seconds() {
    let bytes = mpls(
        &[item("00001", 0, 90_000)],
        &[(1, 45_000), (1, 22_500), (2, 30_000)],
    );
    let p = parse_mpls(&bytes).unwrap();
    let chapters: Vec<f64> = p.chapter_secs().collect();
    assert_eq!(chapters, vec![0.5, 1.0]);
}

#[test]
fn multi_angle_is_reported() {
    let mut i = item("00001", 0, 45_000);
    i.angles = 3;
    i.streams = vec![(0x81, 0x1100, "deu".into())];
    let p = parse_mpls(&mpls(&[i], &[])).unwrap();
    assert_eq!(p.playitems[0].angles, 3);
    // The stream table follows the angle block; it is only found when the
    // block (flag byte plus 10 bytes per extra angle) is skipped correctly.
    assert_eq!(p.playitems[0].streams.len(), 1);
    assert_eq!(p.playitems[0].streams[0].lang, "deu");
}

#[test]
fn unknown_codec_is_kept() {
    let mut i = item("00001", 0, 45_000);
    i.codec = "XXXX".into();
    let p = parse_mpls(&mpls(&[i], &[])).unwrap();
    assert_eq!(p.playitems[0].codec, "XXXX");
}

#[test]
fn wrong_signature_is_an_error() {
    let mut bytes = mpls(&[item("00001", 0, 45_000)], &[]);
    bytes[..4].copy_from_slice(b"XXXX");
    assert!(matches!(parse_mpls(&bytes), Err(MplsError::Signature)));
}

#[test]
fn unknown_version_is_an_error() {
    let mut bytes = mpls(&[item("00001", 0, 45_000)], &[]);
    bytes[4..8].copy_from_slice(b"9999");
    assert!(matches!(parse_mpls(&bytes), Err(MplsError::Version)));
}

/// 0100 (early discs), 0200 (Blu-ray) and 0300 (UHD) share the layout read here.
#[test]
fn all_released_versions_are_read() {
    for version in [b"0100", b"0200", b"0300"] {
        let mut bytes = mpls(&[item("00001", 0, 45_000)], &[]);
        bytes[4..8].copy_from_slice(version);
        assert!(parse_mpls(&bytes).is_ok(), "{version:?}");
    }
}

#[test]
fn truncated_data_is_an_error() {
    let bytes = mpls(&[item("00001", 0, 45_000)], &[]);
    for cut in [18, 24, 30, 50, 70, bytes.len() - 4] {
        assert!(parse_mpls(&bytes[..cut]).is_err(), "cut at {cut}");
    }
}

#[test]
fn zero_playitems_is_an_error() {
    assert!(matches!(parse_mpls(&mpls(&[], &[])), Err(MplsError::Empty)));
}

#[test]
fn too_many_playitems_is_an_error() {
    let items: Vec<MplsItem> = (1..=1001).map(|_| item("00001", 0, 45_000)).collect();
    assert!(matches!(
        parse_mpls(&mpls(&items, &[])),
        Err(MplsError::Limits)
    ));
}

#[test]
fn out_time_before_in_time_gives_zero_duration() {
    let p = parse_mpls(&mpls(&[item("00001", 45_000, 0)], &[])).unwrap();
    assert_eq!(p.duration_secs(), 0.0);
}

/// Mark time stamps count on the clip of their playitem, not from the start
/// of the playlist: clips start at an offset and playlists chain several.
#[test]
fn chapters_are_relative_to_the_playlist_start() {
    let offset = 600 * 45_000;
    let first = item("00001", offset, offset + 100 * 45_000);
    let second = item("00002", offset, offset + 50 * 45_000);
    let marks = [
        MplsMark {
            kind: 1,
            playitem: 0,
            ticks: offset,
        },
        MplsMark {
            kind: 1,
            playitem: 0,
            ticks: offset + 40 * 45_000,
        },
        MplsMark {
            kind: 1,
            playitem: 1,
            ticks: offset + 10 * 45_000,
        },
    ];
    let p = parse_mpls(&mpls_bytes(&[first, second], &marks)).unwrap();
    let chapters: Vec<f64> = p.chapter_secs().collect();
    assert_eq!(chapters, vec![0.0, 40.0, 110.0]);
}

/// Streams come in table order (video, audio, subtitles, menus) and take
/// their kind from the coding type of the attribute block.
#[test]
fn stream_kinds_follow_the_coding_type() {
    use plattenbau_core::bluray::mpls::StreamKind;

    let mut i = item("00001", 0, 45_000);
    i.streams = vec![
        (0x90, 0x1200, "eng".into()),
        (0x1B, 0x1011, String::new()),
        (0x91, 0x1400, "eng".into()),
        (0x86, 0x1100, "deu".into()),
        (0x92, 0x1800, "fra".into()),
    ];
    let p = parse_mpls(&mpls(&[i], &[])).unwrap();
    let kinds: Vec<(StreamKind, u16, &str)> = p.playitems[0]
        .streams
        .iter()
        .map(|s| (s.kind.clone(), s.pid, s.lang.as_str()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (StreamKind::Video, 0x1011, "und"),
            (StreamKind::Audio, 0x1100, "deu"),
            (StreamKind::Subtitle, 0x1200, "eng"),
            (StreamKind::Subtitle, 0x1800, "fra"),
            (StreamKind::Graphics, 0x1400, "eng"),
        ]
    );
}

/// The stream list is provisional (ffprobe replaces it). A broken table must
/// not cost the playlist its clip and its times.
#[test]
fn broken_stream_table_keeps_the_playitem() {
    let mut i = item("00001", 0, 90_000);
    i.streams = vec![(0x81, 0x1100, "deu".into())];
    let good = mpls(&[i], &[]);
    let p = parse_mpls(&good).unwrap();
    assert_eq!(p.playitems[0].streams.len(), 1);

    // Claim more audio streams than the table holds.
    let mut bad = good.clone();
    // The playitem body starts at the clip id: 32 fixed bytes, the STN length
    // (2), two reserved bytes, the video count, then the audio count.
    let body = bad
        .windows(9)
        .position(|w| w == b"00001M2TS")
        .expect("playitem");
    let audio_count = body + 32 + 2 + 2 + 1;
    assert_eq!(bad[audio_count], 1, "fixture layout changed");
    bad[audio_count] = 9;
    let p = parse_mpls(&bad).unwrap();
    assert_eq!(p.playitems[0].clip_id, "00001");
    assert!((p.duration_secs() - 2.0).abs() < 1e-6);
}
