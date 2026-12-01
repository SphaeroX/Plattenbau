mod common;

use std::fs;
use std::path::{Path, PathBuf};

use plattenbau_core::bluray::obfuscation::{
    DiscInf, ObfuscationSource, Verdict, apply_verdict, bdj_hints, group_playlists, load_overrides,
    parse_disc_inf, resolve, score, set_override,
};
use plattenbau_core::source::{AudioTrack, BlurayTitleInfo, ObfuscationVerdict, Title, TitleInput};

fn title(playlist: u32, duration: f64, clips: &[(&str, u32, u32)], audio: usize) -> Title {
    let mut t = Title::empty(
        playlist,
        TitleInput::BlurayTitle {
            path: PathBuf::from("E:\\"),
            playlist,
        },
    );
    t.duration_secs = duration;
    t.audio = (0..audio)
        .map(|i| AudioTrack {
            stream_index: i as u32,
            codec: "ac3".into(),
            lang: "eng".into(),
            channels: 6,
            title: None,
        })
        .collect();
    t.bluray = Some(BlurayTitleInfo {
        playlist,
        angles: 1,
        playitems: clips.len(),
        clips: clips.iter().map(|c| c.0.to_string()).collect(),
        segments: clips
            .iter()
            .map(|(c, i, o)| plattenbau_core::source::BluraySegment {
                clip: c.to_string(),
                in_ticks: *i,
                out_ticks: *o,
            })
            .collect(),
        obfuscated: false,
    });
    t
}

/// 20 identically long playlists that replay the same ten clips.
fn screen_pass() -> Vec<Title> {
    (0..20)
        .map(|n| {
            let shift = n % 5;
            let clips: Vec<(String, u32, u32)> = (0..10u32)
                .map(|i| {
                    let idx = (i + shift) % 10;
                    (format!("00{:03}", idx + 1), 0, 45_000)
                })
                .collect();
            let refs: Vec<(&str, u32, u32)> =
                clips.iter().map(|(c, i, o)| (c.as_str(), *i, *o)).collect();
            title(800 + n, 450.0, &refs, if n == 7 { 3 } else { 1 })
        })
        .collect()
}

#[test]
fn disc_inf_is_parsed_tolerantly() {
    let d = parse_disc_inf("[disc]\nplaylists=977, 637; 123\nspeedmenu=true\n");
    assert_eq!(d.playlists, vec![977, 637, 123]);
    assert_eq!(d.speedmenu, Some(true));

    let d = parse_disc_inf("PLAYLISTS = 00012 00013\n");
    assert_eq!(d.playlists, vec![12, 13], "case-insensitive, short forms");
    assert_eq!(d.speedmenu, None);

    let junk = parse_disc_inf("foo=1\nplaylists=abc, 123456, 12, -3\n");
    assert_eq!(junk.playlists, vec![12]);

    assert_eq!(parse_disc_inf(""), DiscInf::default());
    assert_eq!(parse_disc_inf("nonsense"), DiscInf::default());
}

#[test]
fn bdj_hints_read_playpl_commands() {
    let d = common::scratch_dir("bdj-hints");
    let bdmv = d.join("BDMV");
    fs::create_dir_all(&bdmv).unwrap();
    // Two movie objects in the real layout (libbluray `mobj_parse.c`).
    let first = [
        // SetStream-like command whose operand happens to contain 0x51.
        cmd(0x50, 0x40, 0x51, 0x0000_0312),
        play_pl(0x312),
        // Operand taken from a register (no immediate): not a playlist number.
        cmd(0x22, 0x00, 0x00, 0x0000_0004),
    ];
    // PlayPL at a play item (two operands) and a repeated target.
    let second = [
        cmd(0x42, 0xC1, 0x00, 0x0000_0313),
        play_pl(0x312),
        // JumpTitle: a branch, but not a play command.
        cmd(0x21, 0x81, 0x00, 0x0000_0001),
    ];
    fs::write(
        bdmv.join("MovieObject.bdmv"),
        movie_objects(&[&first, &second]),
    )
    .unwrap();
    assert_eq!(bdj_hints(&d), vec![0x312, 0x313]);
}

/// One 12-byte navigation command: instruction bytes, then destination and
/// source operand. Byte 0 = operand count (3 bits), group (2), sub-group (3);
/// byte 1 = immediate flags (2 bits), reserved (2), branch option (4).
fn cmd(b0: u8, b1: u8, b2: u8, dst: u32) -> [u8; 12] {
    let mut c = [0u8; 12];
    c[0] = b0;
    c[1] = b1;
    c[2] = b2;
    c[4..8].copy_from_slice(&dst.to_be_bytes());
    c
}

/// `PlayPL <playlist>`: one operand, group BRANCH, sub-group PLAY, immediate.
fn play_pl(playlist: u32) -> [u8; 12] {
    cmd(0x21 + 1, 0x80, 0x00, playlist)
}

/// `MovieObject.bdmv`: 40-byte header, table length, reserved, object count,
/// then per object a flag word, the command count and the commands.
fn movie_objects(objects: &[&[[u8; 12]]]) -> Vec<u8> {
    let mut table = Vec::new();
    table.extend_from_slice(&0u32.to_be_bytes()); // reserved
    table.extend_from_slice(&(objects.len() as u16).to_be_bytes());
    for commands in objects {
        table.extend_from_slice(&0x8000u16.to_be_bytes()); // resume intention
        table.extend_from_slice(&(commands.len() as u16).to_be_bytes());
        for c in *commands {
            table.extend_from_slice(c);
        }
    }
    let mut out = b"MOBJ0200".to_vec();
    out.extend_from_slice(&0u32.to_be_bytes()); // extension data
    out.extend_from_slice(&[0u8; 28]); // reserved
    out.extend_from_slice(&(table.len() as u32).to_be_bytes());
    out.extend_from_slice(&table);
    out
}

#[test]
fn bdj_hints_never_fail() {
    let d = common::scratch_dir("bdj-broken");
    assert_eq!(bdj_hints(&d), Vec::<u32>::new());
    let bdmv = d.join("BDMV");
    fs::create_dir_all(&bdmv).unwrap();
    fs::write(bdmv.join("index.bdmv"), b"INDX0200").unwrap();
    fs::write(bdmv.join("MovieObject.bdmv"), [0x51, 0x00, 0x00]).unwrap();
    assert_eq!(bdj_hints(&d), Vec::<u32>::new(), "truncated command");

    // A command with playlist 0 is no hint.
    fs::write(bdmv.join("MovieObject.bdmv"), [0x51, 0x00, 0x00, 0x00]).unwrap();
    assert_eq!(bdj_hints(&d), Vec::<u32>::new());

    // A table that announces more commands than the file holds.
    let mut cut = movie_objects(&[&[play_pl(800), play_pl(801)]]);
    cut.truncate(cut.len() - 6);
    assert_eq!(bdj_hints(&d_with(&bdmv, &cut)), vec![800]);

    // Random bytes with a valid signature are no commands.
    let mut noise = b"MOBJ0200".to_vec();
    noise.extend_from_slice(&[0x51; 64]);
    assert_eq!(bdj_hints(&d_with(&bdmv, &noise)), Vec::<u32>::new());
}

fn d_with(bdmv: &Path, bytes: &[u8]) -> std::path::PathBuf {
    fs::write(bdmv.join("MovieObject.bdmv"), bytes).unwrap();
    bdmv.parent().unwrap().to_path_buf()
}

#[test]
fn distinct_durations_are_not_suspicious() {
    let a = title(800, 3600.0, &[("00001", 0, 45_000)], 1);
    let b = title(801, 3780.0, &[("00001", 0, 45_000)], 1);
    assert!(group_playlists(&[a, b]).is_empty());
}

#[test]
fn five_identical_playlists_form_a_suspicious_group() {
    let spouses = screen_pass();
    let groups = group_playlists(&spouses);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].indexes.len(), 20);

    let four = spouses[..4].to_vec();
    assert!(
        group_playlists(&four).is_empty(),
        "under five is unremarkable"
    );
}

#[test]
fn scoring_prefers_monotone_complete_and_rich_variants() {
    let good = title(
        800,
        450.0,
        &[
            ("00001", 0, 45_000),
            ("00002", 0, 45_000),
            ("00003", 0, 45_000),
        ],
        3,
    );
    let shuffled = title(
        801,
        450.0,
        &[
            ("00003", 0, 45_000),
            ("00001", 0, 45_000),
            ("00001", 0, 45_000),
        ],
        1,
    );
    let titles = vec![good, shuffled];
    let group = group_playlists(&titles).remove(0);
    let scores: Vec<i32> = group
        .indexes
        .iter()
        .map(|i| score(&titles, &group, *i))
        .collect();
    assert!(scores[0] > scores[1], "{scores:?}");
}

#[test]
fn resolve_priority_is_override_disc_inf_then_bdj() {
    let titles = screen_pass();
    let v = resolve(&titles, &[977], &[0x312], Some(800));
    assert_eq!(v, Some(Verdict::Override(800)));
    let v = resolve(&titles, &[977], &[0x312], Some(9999));
    assert_eq!(
        v,
        Some(Verdict::DiscInf(977)),
        "unknown override falls through"
    );
    let v = resolve(&titles, &[], &[0x312, 805], None);
    assert_eq!(
        v,
        Some(Verdict::BdjHint(805)),
        "first hint that names a playlist of the suspicious group"
    );
}

/// Menu code plays logos and trailers too. A play command for a playlist
/// outside the suspicious group says nothing about the group and must not
/// switch the heuristic off.
#[test]
fn hints_outside_the_suspicious_group_do_not_count() {
    let titles = screen_pass();
    let verdict = resolve(&titles, &[], &[0x312], None).expect("heuristic");
    assert!(matches!(verdict, Verdict::Heuristic(_, _)), "{verdict:?}");

    // Without a suspicious group a play command confirms nothing.
    let a = title(800, 3600.0, &[("00001", 0, 45_000)], 1);
    let b = title(801, 3780.0, &[("00002", 0, 45_000)], 1);
    assert_eq!(resolve(&[a, b], &[], &[800], None), None);
}

#[test]
fn a_single_playlist_is_never_suspicious() {
    let only = title(800, 3600.0, &[("00001", 0, 45_000)], 1);
    assert!(group_playlists(std::slice::from_ref(&only)).is_empty());
    assert_eq!(resolve(&[only], &[], &[], None), None);
}

#[test]
fn resolve_falls_back_to_the_best_heuristic() {
    let titles = screen_pass();
    let verdict = resolve(&titles, &[], &[], None).expect("heuristic");
    let Verdict::Heuristic(picked, _) = verdict else {
        panic!("{verdict:?}");
    };
    assert!(titles.iter().any(|t| t.number == picked));
}

#[test]
fn resolve_without_signal_keeps_the_selection() {
    let a = title(800, 3600.0, &[("00001", 0, 45_000)], 1);
    let b = title(801, 3780.0, &[("00002", 0, 45_000)], 1);
    assert_eq!(resolve(&[a, b], &[], &[], None), None);
}

#[test]
fn apply_verdict_selects_one_and_marks_alternatives() {
    let mut titles = screen_pass();
    let verdict = Verdict::Heuristic(805, 12);
    let report = apply_verdict(&mut titles, &verdict).unwrap();
    assert_eq!(report.source, ObfuscationSource::Heuristic);
    assert_eq!(report.playlist, 805);
    assert!(report.warning.as_deref().unwrap().contains("prüfen"));
    let selected: Vec<u32> = titles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.number)
        .collect();
    assert_eq!(selected, vec![805]);
    assert_eq!(titles[0].obfuscation, Some(ObfuscationVerdict::Alternative));
    assert_eq!(titles[5].obfuscation, Some(ObfuscationVerdict::Suspected));
    assert!(titles.iter().all(|t| t.bluray.as_ref().unwrap().obfuscated));
}

#[test]
fn confirmed_sources_do_not_warn() {
    let mut titles = screen_pass();
    let report = apply_verdict(&mut titles, &Verdict::DiscInf(807)).unwrap();
    assert_eq!(report.source, ObfuscationSource::DiscInf);
    assert!(report.warning.is_none());
    assert_eq!(titles[7].obfuscation, Some(ObfuscationVerdict::Confirmed));
}

#[test]
fn overrides_round_trip_and_tolerate_broken_json() {
    let d = common::scratch_dir("obfuscation-overrides");
    let p: PathBuf = d.join("playlists.json");
    let id = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(load_overrides(&p).0, Default::default());
    set_override(id, 977, &p).unwrap();
    assert_eq!(load_overrides(&p).0.get(id), Some(&977));
    set_override(id, 637, &p).unwrap();
    assert_eq!(load_overrides(&p).0.get(id), Some(&637), "last write wins");

    fs::write(&p, b"kaputt").unwrap();
    let (map, warning) = load_overrides(&p);
    assert!(map.is_empty());
    assert!(warning.is_some());
    assert!(
        fs::read_dir(&d).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".tmp")),
        "atomic"
    );
}

#[test]
fn unknown_playlists_are_ignored() {
    let mut titles = vec![title(800, 3600.0, &[("00001", 0, 45_000)], 1)];
    assert!(apply_verdict(&mut titles, &Verdict::DiscInf(999)).is_none());
    assert!(titles[0].selected);
}

#[test]
fn disc_inf_file_helper_reads_only_disc_root() {
    let d = common::scratch_dir("obfuscation-discinf");
    assert!(parse_disc_inf_file(&d).playlists.is_empty());
    fs::write(d.join("disc.inf"), b"[disc]\nplaylists=12\n").unwrap();
    assert_eq!(parse_disc_inf_file(&d).playlists, vec![12]);
}

fn parse_disc_inf_file(root: &Path) -> DiscInf {
    plattenbau_core::bluray::obfuscation::read_disc_inf(root)
}
