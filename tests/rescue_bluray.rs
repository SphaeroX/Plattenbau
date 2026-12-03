//! Task_34: sector-exact rescue of Blu-ray stream files (6144-byte units).

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use plattenbau_core::process::{CancelToken, CommandSpec, ProcessRunner, SystemRunner};
use plattenbau_core::rescue::bluray::{UNIT, null_unit, open_file, rescue_bluray_title};
use plattenbau_core::rescue::sectors::{RescueOptions, SectorSource};

/// File-backed source whose units in `bad` never read.
struct BadUnits {
    data: Vec<u8>,
    bad: HashSet<u64>,
}

impl SectorSource for BadUnits {
    fn sector_size(&self) -> usize {
        UNIT
    }
    fn sector_count(&self) -> u64 {
        self.data.len().div_ceil(UNIT) as u64
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), String> {
        let n = (buf.len() / UNIT) as u64;
        if (lba..lba + n).any(|u| self.bad.contains(&u)) {
            return Err("CRC".into());
        }
        let start = lba as usize * UNIT;
        let end = (start + buf.len()).min(self.data.len());
        buf.fill(0);
        buf[..end - start].copy_from_slice(&self.data[start..end]);
        Ok(())
    }
}

fn opts() -> RescueOptions {
    RescueOptions {
        block: 4,
        retries: 2,
        time_limit: None,
    }
}

#[test]
fn null_unit_besteht_aus_32_unverschluesselten_nullpaketen() {
    let u = null_unit();
    assert_eq!(u.len(), 6144);
    for p in u.chunks(192) {
        // TP_extra_header: copy_permission_indicator 00 = not encrypted, so
        // libaacs leaves the unit alone.
        assert_eq!(p[0] & 0xC0, 0);
        assert_eq!(&p[4..8], &[0x47, 0x1F, 0xFF, 0x10]);
        assert!(p[8..].iter().all(|b| *b == 0xFF));
    }
}

fn fake_disc(name: &str) -> PathBuf {
    let d = common::scratch_dir(name);
    let _ = std::fs::remove_dir_all(&d);
    for dir in [
        "AACS",
        "BDMV/PLAYLIST",
        "BDMV/CLIPINF",
        "BDMV/STREAM",
        "BDMV/BACKUP",
        "CERTIFICATE",
    ] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    std::fs::write(d.join("AACS/Unit_Key_RO.inf"), b"unit-key").unwrap();
    std::fs::write(d.join("BDMV/index.bdmv"), b"INDX0200").unwrap();
    std::fs::write(d.join("BDMV/PLAYLIST/00800.mpls"), b"MPLS0200").unwrap();
    std::fs::write(d.join("BDMV/CLIPINF/00001.clpi"), b"HDMV0200").unwrap();
    std::fs::write(d.join("BDMV/BACKUP/index.bdmv"), b"INDX0200").unwrap();
    std::fs::write(d.join("CERTIFICATE/id.bdmv"), b"BDID").unwrap();
    // Two clips of the title (10 units + a partial one) and one unrelated clip.
    let clip: Vec<u8> = (0..10 * UNIT + 1000).map(|i| (i % 253) as u8).collect();
    std::fs::write(d.join("BDMV/STREAM/00001.m2ts"), &clip).unwrap();
    std::fs::write(d.join("BDMV/STREAM/00002.m2ts"), vec![5u8; 3 * UNIT]).unwrap();
    std::fs::write(d.join("BDMV/STREAM/00099.m2ts"), vec![9u8; UNIT]).unwrap();
    d
}

#[test]
fn titel_wird_mit_struktur_kopiert_und_defekte_units_werden_gefuellt() {
    let disc = fake_disc("rescue_bd_disc");
    let dest = common::scratch_dir("rescue_bd_dest");
    let _ = std::fs::remove_dir_all(&dest);
    let open = |p: &Path| -> std::io::Result<Box<dyn SectorSource>> {
        let data = std::fs::read(p)?;
        let bad = if p.ends_with("00001.m2ts") {
            HashSet::from([3u64, 4])
        } else {
            HashSet::new()
        };
        Ok(Box::new(BadUnits { data, bad }))
    };
    let mut last = None;
    let r = rescue_bluray_title(
        &disc,
        &[
            "00001".to_string(),
            "00002".to_string(),
            "00001".to_string(),
        ],
        &dest,
        &opts(),
        &|| Duration::ZERO,
        &CancelToken::new(),
        &mut |p| last = Some(p),
        &open,
    )
    .unwrap();

    assert_eq!(r.root, dest);
    for f in [
        "AACS/Unit_Key_RO.inf",
        "BDMV/index.bdmv",
        "BDMV/PLAYLIST/00800.mpls",
        "BDMV/CLIPINF/00001.clpi",
        "BDMV/BACKUP/index.bdmv",
        "CERTIFICATE/id.bdmv",
    ] {
        assert_eq!(
            std::fs::read(dest.join(f)).unwrap(),
            std::fs::read(disc.join(f)).unwrap(),
            "{f}"
        );
    }
    assert!(
        !dest.join("BDMV/STREAM/00099.m2ts").exists(),
        "fremder Clip"
    );

    let orig = std::fs::read(disc.join("BDMV/STREAM/00001.m2ts")).unwrap();
    let copy = std::fs::read(dest.join("BDMV/STREAM/00001.m2ts")).unwrap();
    assert_eq!(copy.len(), orig.len(), "Länge wie das Original");
    assert_eq!(&copy[..3 * UNIT], &orig[..3 * UNIT]);
    assert_eq!(&copy[3 * UNIT..4 * UNIT], null_unit().as_slice());
    assert_eq!(&copy[4 * UNIT..5 * UNIT], null_unit().as_slice());
    assert_eq!(&copy[5 * UNIT..], &orig[5 * UNIT..]);
    assert_eq!(
        std::fs::read(dest.join("BDMV/STREAM/00002.m2ts")).unwrap(),
        vec![5u8; 3 * UNIT]
    );

    assert_eq!(r.report.total, 11 + 3);
    assert_eq!(r.report.bad_sectors(), 2);
    assert_eq!(r.report.sector_size, UNIT);
    let last = last.unwrap();
    assert_eq!(last.total, 14);
    assert_eq!(last.done, 14);
}

#[test]
fn datei_quelle_liest_units_und_den_rest() {
    let d = common::scratch_dir("rescue_bd_file");
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("a.m2ts");
    let data: Vec<u8> = (0..2 * UNIT + 10).map(|i| (i % 7) as u8).collect();
    std::fs::write(&p, &data).unwrap();
    let mut src = open_file(&p).unwrap();
    assert_eq!(src.sector_size(), UNIT);
    assert_eq!(src.sector_count(), 3);
    let mut buf = vec![1u8; 2 * UNIT];
    src.read(1, &mut buf).unwrap();
    assert_eq!(&buf[..UNIT + 10], &data[UNIT..]);
    assert!(buf[UNIT + 10..].iter().all(|b| *b == 0));
}

#[test]
fn abbruch_wird_weitergegeben() {
    let disc = fake_disc("rescue_bd_cancel");
    let dest = common::scratch_dir("rescue_bd_cancel_dest");
    let _ = std::fs::remove_dir_all(&dest);
    let cancel = CancelToken::new();
    cancel.cancel();
    let r = rescue_bluray_title(
        &disc,
        &["00001".to_string()],
        &dest,
        &opts(),
        &|| Duration::ZERO,
        &cancel,
        &mut |_| {},
        &open_file,
    );
    assert!(matches!(
        r,
        Err(plattenbau_core::rescue::sectors::SectorError::Cancelled)
    ));
}

/// The null filler must not break FFmpeg's M2TS demuxer: a real M2TS with one
/// unit replaced decodes to the end.
#[test]
fn echtes_ffmpeg_liest_m2ts_mit_null_unit() {
    let paths = common::ffmpeg_paths();
    let d = common::scratch_dir("rescue_bd_ffmpeg");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let m2ts = d.join("00001.m2ts");
    let out = SystemRunner
        .run(
            &CommandSpec::new(&paths.ffmpeg)
                .args([
                    "-hide_banner",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=duration=6:size=320x240:rate=25",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=6",
                    "-c:v",
                    "mpeg2video",
                    "-c:a",
                    "ac3",
                    "-f",
                    "mpegts",
                    "-mpegts_m2ts_mode",
                    "1",
                ])
                .arg(&m2ts),
        )
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    let mut data = std::fs::read(&m2ts).unwrap();
    assert!(data.len() > 20 * UNIT);
    let at = 10 * UNIT;
    data[at..at + UNIT].copy_from_slice(&null_unit());
    std::fs::write(&m2ts, &data).unwrap();

    let out = SystemRunner
        .run(
            &CommandSpec::new(&paths.ffmpeg)
                .args(["-hide_banner", "-v", "error", "-i"])
                .arg(&m2ts)
                .args(["-f", "null", "-"]),
        )
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    let probe = common::ffprobe_json(&m2ts);
    assert!(common::duration_secs(&probe) > 5.0);
}
