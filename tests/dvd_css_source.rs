//! Task_34: libdvdcss loaded at run time reads a title's cells sector by sector.
//! Uses the `libdvdcss-2.dll` shipped beside the FFmpeg sidecar and an
//! unscrambled image file (libdvdcss opens image files like a disc).

mod common;

use plattenbau_core::dvd::css::{DvdTitleSource, find_dll};
use plattenbau_core::dvd::ifo::TitleSectors;
use plattenbau_core::rescue::sectors::SectorSource;

const S: usize = 2048;

fn image(name: &str, sectors: usize) -> std::path::PathBuf {
    let d = common::scratch_dir(name);
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("disc.iso");
    let mut data = vec![0u8; sectors * S];
    for (i, s) in data.chunks_mut(S).enumerate() {
        s.fill((i % 200 + 1) as u8);
        // Byte 0x14 holds the scrambling bits of an MPEG pack: 0 = clear.
        s[0x14] = 0;
    }
    std::fs::write(&p, &data).unwrap();
    p
}

fn dll() -> std::path::PathBuf {
    find_dll(&common::ffmpeg_paths().ffmpeg).expect("libdvdcss-2.dll neben dem Sidecar")
}

#[test]
fn liest_die_zellen_eines_titels_linear() {
    let iso = image("dvdcss_source", 64);
    let title = TitleSectors {
        vts: 1,
        vobs_start: 10,
        cells: vec![(10, 19), (40, 44)],
    };
    let mut src = DvdTitleSource::open(&dll(), &iso, &title).unwrap();
    assert_eq!(src.sector_size(), S);
    assert_eq!(src.sector_count(), 15);
    let mut buf = vec![0u8; 4 * S];
    src.read(8, &mut buf).unwrap();
    let firsts: Vec<u8> = buf.chunks(S).map(|s| s[0]).collect();
    assert_eq!(firsts, vec![19, 20, 41, 42]);
    assert_eq!(buf[S + 1], 20);
}

#[test]
fn lesen_hinter_dem_ende_ist_ein_fehler() {
    let iso = image("dvdcss_source_end", 16);
    let title = TitleSectors {
        vts: 1,
        vobs_start: 0,
        cells: vec![(0, 30)],
    };
    let mut src = DvdTitleSource::open(&dll(), &iso, &title).unwrap();
    let mut buf = vec![0u8; 4 * S];
    assert!(src.read(14, &mut buf).is_err());
}

#[test]
fn fehlende_dll_wird_gemeldet() {
    let iso = image("dvdcss_source_nodll", 4);
    let title = TitleSectors {
        vts: 1,
        vobs_start: 0,
        cells: vec![(0, 3)],
    };
    let e = DvdTitleSource::open(std::path::Path::new("C:\\nicht\\da.dll"), &iso, &title)
        .err()
        .unwrap();
    assert!(e.contains("libdvdcss"), "{e}");
}

#[test]
fn verschluesselter_titel_ohne_schluessel_ist_ein_fehler() {
    let iso = image("dvdcss_source_scrambled", 16);
    let mut data = std::fs::read(&iso).unwrap();
    data[4 * S + 0x14] = 0x10;
    std::fs::write(&iso, &data).unwrap();
    let title = TitleSectors {
        vts: 1,
        vobs_start: 4,
        cells: vec![(4, 9)],
    };
    let e = DvdTitleSource::open(&dll(), &iso, &title).err().unwrap();
    assert!(e.contains("Titelschlüssel"), "{e}");
}
