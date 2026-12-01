mod common;

use plattenbau_core::bluray::mpls::{MplsError, parse_mpls};

/// Build one playitem: clip, codec, flags, in/out ticks, stream list.
struct Item<'a> {
    clip: &'a str,
    codec: &'a str,
    flags: u16,
    in_ticks: u32,
    out_ticks: u32,
    angles: u8,
    streams: Vec<(u8, u16, &'a str)>,
}

fn item(clip: &str, in_ticks: u32, out_ticks: u32) -> Item<'_> {
    Item {
        clip,
        codec: "M2TS",
        flags: 0,
        in_ticks,
        out_ticks,
        angles: 0,
        streams: vec![],
    }
}

fn playitem_bytes(i: &Item) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(i.clip.as_bytes());
    body.extend_from_slice(i.codec.as_bytes());
    body.extend_from_slice(&i.flags.to_be_bytes());
    body.push(0); // STC id
    body.extend_from_slice(&i.in_ticks.to_be_bytes());
    body.extend_from_slice(&i.out_ticks.to_be_bytes());
    body.extend_from_slice(&0u64.to_be_bytes()); // UO mask
    body.push(0); // random access
    body.push(0); // still mode
    body.extend_from_slice(&0u16.to_be_bytes()); // still time
    if i.flags & 0x10 != 0 {
        body.push(i.angles);
        for _ in 1..i.angles {
            body.extend_from_slice(&[0u8; 6]);
        }
    }
    // STN: length + counts + streams
    let mut stn = vec![0u8; 6]; // counts, filled below
    for (kind, pid, lang) in &i.streams {
        let mut entry = vec![*kind];
        entry.extend_from_slice(&pid.to_be_bytes());
        entry.push(4); // coding info length
        entry.push(0); // audio format / placeholder
        entry.extend_from_slice(lang.as_bytes());
        stn.push(entry.len() as u8);
        stn.extend_from_slice(&entry);
        match kind {
            0x80..=0x86 => stn[0] += 1,
            0x90 => stn[1] += 1,
            0x91 => stn[2] += 1,
            _ => {}
        }
    }
    body.extend_from_slice(&(stn.len() as u16).to_be_bytes());
    body.extend_from_slice(&stn);

    let mut out = Vec::new();
    out.extend_from_slice(&(body.len() as u16).to_be_bytes());
    out.extend_from_slice(&body);
    out
}

fn mpls(items: &[Item], marks: &[(u8, u32)]) -> Vec<u8> {
    let mut playlist = Vec::new();
    playlist.extend_from_slice(&0u16.to_be_bytes()); // reserved
    playlist.extend_from_slice(&(items.len() as u16).to_be_bytes());
    playlist.extend_from_slice(&0u16.to_be_bytes()); // sub paths
    for i in items {
        playlist.extend_from_slice(&playitem_bytes(i));
    }

    let mut mark_block = Vec::new();
    mark_block.extend_from_slice(&(marks.len() as u16).to_be_bytes());
    for (kind, ts) in marks {
        mark_block.extend_from_slice(&[0, *kind]);
        mark_block.extend_from_slice(&0u16.to_be_bytes());
        mark_block.extend_from_slice(&ts.to_be_bytes());
        mark_block.extend_from_slice(&0u16.to_be_bytes());
        mark_block.extend_from_slice(&0u32.to_be_bytes());
    }

    let playlist_start = 20u32;
    let mark_start = playlist_start + 4 + playlist.len() as u32;

    let mut out = Vec::new();
    out.extend_from_slice(b"MPLS");
    out.extend_from_slice(b"0200");
    out.extend_from_slice(&playlist_start.to_be_bytes());
    out.extend_from_slice(&mark_start.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // extension data
    out.extend_from_slice(&(playlist.len() as u32).to_be_bytes());
    out.extend_from_slice(&playlist);
    out.extend_from_slice(&(mark_block.len() as u16).to_be_bytes());
    out.extend_from_slice(&mark_block);
    out
}

#[test]
fn parses_playitems_durations_and_streams() {
    let mut a = item("00001", 0, 45_000);
    a.streams = vec![(0x80, 0x1100, "ger"), (0x90, 0x1200, "eng")];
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
    i.flags = 0x10;
    i.angles = 3;
    let p = parse_mpls(&mpls(&[i], &[])).unwrap();
    assert_eq!(p.playitems[0].angles, 3);
}

#[test]
fn unknown_codec_is_kept() {
    let mut i = item("00001", 0, 45_000);
    i.codec = "XXXX";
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
fn wrong_version_is_an_error() {
    let mut bytes = mpls(&[item("00001", 0, 45_000)], &[]);
    bytes[4..8].copy_from_slice(b"0300");
    assert!(matches!(parse_mpls(&bytes), Err(MplsError::Version)));
}

#[test]
fn truncated_data_is_an_error() {
    let bytes = mpls(&[item("00001", 0, 45_000)], &[]);
    for cut in [18, 24, 30, bytes.len() - 4] {
        assert!(parse_mpls(&bytes[..cut]).is_err(), "cut at {cut}");
    }
}

#[test]
fn zero_playitems_is_an_error() {
    assert!(matches!(parse_mpls(&mpls(&[], &[])), Err(MplsError::Empty)));
}

#[test]
fn too_many_playitems_is_an_error() {
    let items: Vec<Item> = (1..=1001).map(|_| item("00001", 0, 45_000)).collect();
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
