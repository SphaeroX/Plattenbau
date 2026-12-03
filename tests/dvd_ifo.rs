//! Task_34: cells of a DVD title from the IFO files (for the sector rescue).

mod common;

use plattenbau_core::dvd::ifo::{CellMap, title_cells, title_location, title_sectors};

const S: usize = 2048;

fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}
fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

/// VIDEO_TS.IFO with a title table at sector 1: `(vts, vts_ttn, vts_start)`.
fn vmg(titles: &[(u8, u8, u32)]) -> Vec<u8> {
    let mut b = vec![0u8; 2 * S];
    b[..12].copy_from_slice(b"DVDVIDEO-VMG");
    put32(&mut b, 0xC4, 1);
    let t = S;
    put16(&mut b, t, titles.len() as u16);
    put32(&mut b, t + 4, (8 + 12 * titles.len() - 1) as u32);
    for (i, (vts, ttn, start)) in titles.iter().enumerate() {
        let e = t + 8 + 12 * i;
        b[e] = 0x3C;
        b[e + 1] = 1;
        put16(&mut b, e + 2, 1);
        b[e + 6] = *vts;
        b[e + 7] = *ttn;
        put32(&mut b, e + 8, *start);
    }
    b
}

/// One cell: (block mode, block type, first sector, last sector).
type Cell = (u8, u8, u32, u32);

/// VTS_xx_0.IFO: titles as PTT lists `(pgcn, pgn)`, PGCs as (program entry
/// cells, cells). VTSTT_VOBS starts `vobs` sectors after the VTS.
fn vts(vobs: u32, titles: &[Vec<(u16, u16)>], pgcs: &[(Vec<u8>, Vec<Cell>)]) -> Vec<u8> {
    let mut b = vec![0u8; 3 * S + 4096];
    b[..12].copy_from_slice(b"DVDVIDEO-VTS");
    put32(&mut b, 0xC4, vobs);
    put32(&mut b, 0xC8, 1);
    put32(&mut b, 0xCC, 2);
    // PTT_SRPT
    let p = S;
    put16(&mut b, p, titles.len() as u16);
    let mut at = 8 + 4 * titles.len();
    for (i, ptts) in titles.iter().enumerate() {
        put32(&mut b, p + 8 + 4 * i, at as u32);
        for (pgcn, pgn) in ptts {
            put16(&mut b, p + at, *pgcn);
            put16(&mut b, p + at + 2, *pgn);
            at += 4;
        }
    }
    put32(&mut b, p + 4, (at - 1) as u32);
    // PGCIT
    let g = 2 * S;
    put16(&mut b, g, pgcs.len() as u16);
    let mut at = 8 + 8 * pgcs.len();
    for (i, (programs, cells)) in pgcs.iter().enumerate() {
        put32(&mut b, g + 8 + 8 * i + 4, at as u32);
        let pgc = g + at;
        b[pgc + 2] = programs.len() as u8;
        b[pgc + 3] = cells.len() as u8;
        let pmap = 0xEC;
        put16(&mut b, pgc + 0xE6, pmap as u16);
        for (k, entry) in programs.iter().enumerate() {
            b[pgc + pmap + k] = *entry;
        }
        let cpb = pmap + programs.len().next_multiple_of(2);
        put16(&mut b, pgc + 0xE8, cpb as u16);
        for (k, (mode, ty, first, last)) in cells.iter().enumerate() {
            let c = pgc + cpb + 24 * k;
            b[c] = (mode << 6) | (ty << 4);
            put32(&mut b, c + 8, *first);
            put32(&mut b, c + 20, *last);
        }
        at += cpb + 24 * cells.len();
    }
    put32(&mut b, g + 4, (at - 1) as u32);
    b
}

#[test]
fn titel_wird_im_vmg_gefunden() {
    let v = vmg(&[(1, 1, 300), (1, 2, 300), (2, 1, 9000)]);
    assert_eq!(title_location(&v, 2).unwrap(), (1, 2, 300));
    assert_eq!(title_location(&v, 3).unwrap(), (2, 1, 9000));
    assert!(title_location(&v, 4).is_err());
    assert!(title_location(&v, 0).is_err());
    assert!(title_location(b"kein ifo", 1).is_err());
}

#[test]
fn zellen_eines_titels_in_reihenfolge() {
    let ifo = vts(
        50,
        &[vec![(1, 1), (1, 2)], vec![(2, 1)]],
        &[
            (vec![1, 2], vec![(0, 0, 0, 99), (0, 0, 100, 249)]),
            (vec![1], vec![(0, 0, 400, 499)]),
        ],
    );
    assert_eq!(title_cells(&ifo, 1).unwrap(), vec![(0, 99), (100, 249)]);
    assert_eq!(title_cells(&ifo, 2).unwrap(), vec![(400, 499)]);
    assert!(title_cells(&ifo, 3).is_err());
}

#[test]
fn titel_ab_einem_spaeteren_programm_und_nur_erster_winkel() {
    // Title starts at program 2 (cell 2); cells 3-5 are an angle block.
    let ifo = vts(
        10,
        &[vec![(1, 2)]],
        &[(
            vec![1, 2],
            vec![
                (0, 0, 0, 9),
                (0, 0, 10, 19),
                (1, 1, 20, 29),
                (2, 1, 30, 39),
                (3, 1, 40, 49),
                (0, 0, 50, 59),
            ],
        )],
    );
    assert_eq!(
        title_cells(&ifo, 1).unwrap(),
        vec![(10, 19), (20, 29), (50, 59)]
    );
}

#[test]
fn kaputte_vts_daten_werden_abgelehnt() {
    assert!(title_cells(b"DVDVIDEO-VMG", 1).is_err());
    let mut ifo = vts(10, &[vec![(3, 1)]], &[(vec![1], vec![(0, 0, 0, 9)])]);
    assert!(title_cells(&ifo, 1).is_err(), "PGC 3 gibt es nicht");
    ifo.truncate(S + 4);
    assert!(title_cells(&ifo, 1).is_err());
}

#[test]
fn absolute_sektoren_aus_dem_ordner_mit_bup_als_ersatz() {
    let d = common::scratch_dir("dvd_ifo_folder");
    let _ = std::fs::remove_dir_all(&d);
    let vt = d.join("VIDEO_TS");
    std::fs::create_dir_all(&vt).unwrap();
    std::fs::write(vt.join("VIDEO_TS.IFO"), vmg(&[(1, 1, 300)])).unwrap();
    // Only the backup copy of the VTS IFO is readable.
    std::fs::write(
        vt.join("VTS_01_0.BUP"),
        vts(
            20,
            &[vec![(1, 1)]],
            &[(vec![1], vec![(0, 0, 0, 99), (0, 0, 100, 149)])],
        ),
    )
    .unwrap();
    let t = title_sectors(&d, 1).unwrap();
    assert_eq!(t.vobs_start, 320);
    assert_eq!(t.cells, vec![(320, 419), (420, 469)]);
    assert_eq!(t.sector_count(), 150);
}

#[test]
fn zellenkarte_teilt_lesezugriffe_auf() {
    let map = CellMap::new(vec![(1000, 1009), (2000, 2004), (500, 502)]);
    assert_eq!(map.sector_count(), 18);
    assert_eq!(map.physical_runs(0, 4), vec![(1000, 4)]);
    assert_eq!(map.physical_runs(8, 4), vec![(1008, 2), (2000, 2)]);
    assert_eq!(map.physical_runs(12, 6), vec![(2002, 3), (500, 3)]);
    assert_eq!(
        map.physical_runs(17, 5),
        vec![(502, 1)],
        "endet am Titelende"
    );
}

#[test]
fn struktur_der_disc_fuer_duplikate_und_play_all() {
    let d = common::scratch_dir("dvd_ifo_structure");
    let _ = std::fs::remove_dir_all(&d);
    let vt = d.join("VIDEO_TS");
    std::fs::create_dir_all(&vt).unwrap();
    // Title 1 = play all (PGC 1: both cells), titles 2/3 = one episode each.
    std::fs::write(
        vt.join("VIDEO_TS.IFO"),
        vmg(&[(1, 1, 300), (1, 2, 300), (1, 3, 300)]),
    )
    .unwrap();
    std::fs::write(
        vt.join("VTS_01_0.IFO"),
        vts(
            20,
            &[vec![(1, 1)], vec![(2, 1)], vec![(3, 1)]],
            &[
                (vec![1], vec![(0, 0, 0, 99), (0, 0, 100, 149)]),
                (vec![1], vec![(0, 0, 0, 99)]),
                (vec![1], vec![(0, 0, 100, 149)]),
            ],
        ),
    )
    .unwrap();
    let s = plattenbau_core::dvd::ifo::disc_structure(&d, &[1, 2, 3, 7]);
    assert_eq!(s[&1], vec![(320, 419), (420, 469)]);
    assert_eq!(s[&2], vec![(320, 419)]);
    assert_eq!(s[&3], vec![(420, 469)]);
    assert!(
        !s.contains_key(&7),
        "unbekannter Titel: keine Struktur, Längenregel greift"
    );
}

/// Sets the BCD playback time of PGC `n` (0-based) in a `vts()` buffer.
fn set_playback(b: &mut [u8], n: usize, time: [u8; 4]) {
    let g = 2 * S;
    let off = u32::from_be_bytes(b[g + 8 + 8 * n + 4..g + 8 + 8 * n + 8].try_into().unwrap());
    let pgc = g + off as usize;
    b[pgc + 4..pgc + 8].copy_from_slice(&time);
}

#[test]
fn spielzeit_aus_der_pgc_in_bcd() {
    use plattenbau_core::dvd::ifo::{pgc_playback_ms, playback_ms};
    // 25 fps: top bits 01. 00:00:00 + 12 frames = 0.48 s (real filler title).
    assert_eq!(playback_ms([0x00, 0x00, 0x00, 0x52]), Some(480));
    // 00:20:39, frame byte 0x60 = 25 fps + 20 frames (0.8 s).
    assert_eq!(playback_ms([0x00, 0x20, 0x39, 0x60]), Some(1_239_800));
    // 30 fps: top bits 11, 15 frames = 0.5 s.
    assert_eq!(playback_ms([0x01, 0x00, 0x00, 0xD5]), Some(3_600_500));
    // Not BCD: unknown.
    assert_eq!(playback_ms([0x00, 0x00, 0x7A, 0x40]), None);

    let mut ifo = vts(
        10,
        &[vec![(1, 1)], vec![(2, 1)]],
        &[
            (vec![1], vec![(0, 0, 0, 57)]),
            (vec![1], vec![(0, 0, 100, 9999)]),
        ],
    );
    set_playback(&mut ifo, 0, [0x00, 0x00, 0x00, 0x52]);
    set_playback(&mut ifo, 1, [0x00, 0x21, 0x57, 0x58]);
    assert_eq!(pgc_playback_ms(&ifo, 1).unwrap(), 480);
    assert_eq!(pgc_playback_ms(&ifo, 2).unwrap(), 1_317_720);
}

#[test]
fn fuelltitel_unter_einer_sekunde_ist_leer() {
    use plattenbau_core::dvd::ifo::is_padding_title;
    let d = common::scratch_dir("dvd_ifo_padding");
    let _ = std::fs::remove_dir_all(&d);
    let vt = d.join("VIDEO_TS");
    std::fs::create_dir_all(&vt).unwrap();
    std::fs::write(
        vt.join("VIDEO_TS.IFO"),
        vmg(&[(1, 1, 300), (1, 2, 300), (1, 3, 300), (1, 4, 300)]),
    )
    .unwrap();
    let mut ifo = vts(
        20,
        &[vec![(1, 1)], vec![(2, 1)], vec![(3, 1)], vec![(4, 1)]],
        &[
            // Real title 9 of the sitcom disc: 58 sectors, 0.48 s.
            (vec![1], vec![(0, 0, 0, 57)]),
            // A 22-minute episode.
            (vec![1], vec![(0, 0, 100, 400_000)]),
            // Under a second, but many sectors: not filler (time may be wrong).
            (vec![1], vec![(0, 0, 500_000, 510_000)]),
            // Few sectors, no time in the IFO (all zero): also filler.
            (vec![1], vec![(0, 0, 600_000, 600_010)]),
        ],
    );
    set_playback(&mut ifo, 0, [0x00, 0x00, 0x00, 0x52]);
    set_playback(&mut ifo, 1, [0x00, 0x22, 0x00, 0x40]);
    set_playback(&mut ifo, 2, [0x00, 0x00, 0x00, 0x50]);
    std::fs::write(vt.join("VTS_01_0.IFO"), ifo).unwrap();
    assert!(is_padding_title(&d, 1));
    assert!(!is_padding_title(&d, 2));
    assert!(!is_padding_title(&d, 3));
    assert!(is_padding_title(&d, 4));
    assert!(!is_padding_title(&d, 9), "unbekannter Titel ist nicht leer");
}

/// Sets the BCD playback time of cell `cell` (0-based) of PGC `n`.
fn set_cell_time(b: &mut [u8], n: usize, cell: usize, time: [u8; 4]) {
    let g = 2 * S;
    let off = u32::from_be_bytes(b[g + 8 + 8 * n + 4..g + 8 + 8 * n + 8].try_into().unwrap());
    let pgc = g + off as usize;
    let cpb = u16::from_be_bytes([b[pgc + 0xE8], b[pgc + 0xE9]]) as usize;
    let at = pgc + cpb + 24 * cell + 4;
    b[at..at + 4].copy_from_slice(&time);
}

#[test]
fn kapitel_aus_programmen_und_zellzeiten() {
    use plattenbau_core::dvd::ifo::title_chapters_ms;
    // Title 1: chapters = programs 1, 2, 3; program 2 spans cells 2 and 3.
    // Title 2 starts at program 2 of the same PGC (one chapter).
    let mut ifo = vts(
        10,
        &[vec![(1, 1), (1, 2), (1, 3)], vec![(1, 3)]],
        &[(
            vec![1, 2, 4],
            vec![(0, 0, 0, 9), (0, 0, 10, 19), (0, 0, 20, 29), (0, 0, 30, 39)],
        )],
    );
    for (c, secs) in [(0, 0x10), (1, 0x20), (2, 0x30), (3, 0x40)] {
        set_cell_time(&mut ifo, 0, c, [0x00, 0x00, secs, 0x40]);
    }
    assert_eq!(
        title_chapters_ms(&ifo, 1).unwrap(),
        vec![(0, 10_000), (10_000, 60_000), (60_000, 100_000)]
    );
    assert_eq!(title_chapters_ms(&ifo, 2).unwrap(), vec![(0, 40_000)]);
}
