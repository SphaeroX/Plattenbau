//! UDF 2.50 writer: round-trip through the own reader, markers, splitting,
//! cancellation and error paths (Task_52, Phase A).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use plattenbau_core::bluray::udf::UdfImage;
use plattenbau_core::bluray::udf_write::{IsoError, extent_chunks, write_iso};
use plattenbau_core::bluray::{inspect, inspect_iso};
use plattenbau_core::process::CancelToken;

fn mkb(version: u16, kind: u32) -> Vec<u8> {
    let mut v = vec![0x10, 0x00, 0x00, 0x0C];
    v.extend_from_slice(&kind.to_be_bytes());
    v.extend_from_slice(&(version as u32).to_be_bytes());
    v
}

fn unit_key(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 13 + 7) as u8).collect()
}

fn pattern(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn part_path(out: &Path) -> PathBuf {
    let mut os = out.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

struct Tree {
    root: PathBuf,
    files: Vec<(String, Vec<u8>)>,
    empty_dir: String,
}

fn build_tree(name: &str) -> Tree {
    let root = common::scratch_dir(name);
    let files = vec![
        ("BDMV/index.bdmv".to_string(), pattern(300, 1)),
        ("BDMV/PLAYLIST/00000.mpls".to_string(), pattern(5000, 2)),
        ("BDMV/Mein Film äöü ß.txt".to_string(), pattern(1234, 3)),
        ("AACS/Unit_Key_RO.inf".to_string(), unit_key(256)),
        ("AACS/MKB_RO.inf".to_string(), mkb(82, 0x0004_1003)),
        ("BDSVM/00000.svm".to_string(), b"BDSVM_CC........".to_vec()),
        ("CERTIFICATE/id.bdmv".to_string(), pattern(64, 4)),
        (
            "disc.inf".to_string(),
            b"[disc]\nplaylists=00000\n".to_vec(),
        ),
    ];
    for (rel, bytes) in &files {
        write_file(&root, rel, bytes);
    }
    let empty_dir = "CERTIFICATE/EMPTY".to_string();
    fs::create_dir_all(root.join(&empty_dir)).unwrap();
    Tree {
        root,
        files,
        empty_dir,
    }
}

#[test]
fn writes_a_tree_that_the_own_reader_reads_back_byte_for_byte() {
    let tree = build_tree("udf-write-roundtrip");
    let out = common::scratch_dir("udf-write-out").join("disc.iso");
    let token = CancelToken::new();
    let mut progress: Vec<(u64, u64)> = Vec::new();
    let summary = write_iso(&tree.root, &out, &mut |w, t| progress.push((w, t)), &token)
        .expect("ISO schreiben");

    assert_eq!(summary.files, tree.files.len() as u64);
    let meta = fs::metadata(&out).unwrap();
    assert_eq!(summary.bytes, meta.len());
    assert_eq!(meta.len() % 2048, 0, "ISO besteht aus 2048-Byte-Blöcken");
    assert!(!part_path(&out).exists(), ".part wurde umbenannt");

    let img = UdfImage::open(&out).expect("eigenes ISO lesbar");
    for (rel, expected) in &tree.files {
        let got = img
            .read_file(rel)
            .unwrap_or_else(|e| panic!("{rel}: {e}"))
            .unwrap_or_else(|| panic!("{rel} fehlt im ISO"));
        assert_eq!(&got, expected, "Inhalt von {rel}");
    }

    let mut bdmv = img.list_dir("BDMV").unwrap().expect("BDMV-Verzeichnis");
    bdmv.sort();
    assert_eq!(
        bdmv,
        vec![
            "Mein Film äöü ß.txt".to_string(),
            "PLAYLIST".to_string(),
            "index.bdmv".to_string()
        ]
    );
    assert_eq!(
        img.list_dir("BDMV/PLAYLIST").unwrap(),
        Some(vec!["00000.mpls".to_string()])
    );
    assert_eq!(
        img.list_dir(&tree.empty_dir).unwrap(),
        Some(Vec::new()),
        "leeres Verzeichnis bleibt erhalten"
    );
    let mut cert = img.list_dir("CERTIFICATE").unwrap().unwrap();
    cert.sort();
    assert_eq!(cert, vec!["EMPTY".to_string(), "id.bdmv".to_string()]);
    assert_eq!(img.read_file("GIBT_ES_NICHT").unwrap(), None);
    assert_eq!(img.list_dir("GIBT_ES_NICHT").unwrap(), None);

    // ISO-9660-Bridge bei Block 16, UDF-VRS bei Block 19, AVDP bei Block 256.
    let bytes = fs::read(&out).unwrap();
    let iso = 16 * 2048;
    assert_eq!(bytes[iso], 1, "ISO-9660 Primary Volume Descriptor");
    assert_eq!(&bytes[iso + 1..iso + 6], b"CD001");
    assert_eq!(
        bytes[iso + 2048],
        2,
        "Joliet Supplementary Volume Descriptor"
    );
    assert_eq!(&bytes[iso + 2048 + 1..iso + 2048 + 6], b"CD001");
    assert_eq!(bytes[iso + 4096], 255, "ISO-9660 Terminator");
    let vrs = 19 * 2048;
    assert_eq!(bytes[vrs], 0, "Volume Structure Descriptor");
    assert_eq!(&bytes[vrs + 1..vrs + 6], b"BEA01");
    assert_eq!(&bytes[vrs + 2048 + 1..vrs + 2048 + 6], b"NSR03");
    assert_eq!(&bytes[vrs + 4096 + 1..vrs + 4096 + 6], b"TEA01");
    let avdp = 256 * 2048;
    assert_eq!(u16::from_le_bytes([bytes[avdp], bytes[avdp + 1]]), 2);
    assert_eq!(&bytes[avdp + 16..avdp + 20], &(6u32 * 2048).to_le_bytes());
    assert_eq!(&bytes[avdp + 24..avdp + 28], &(6u32 * 2048).to_le_bytes());

    // Fortschritt: monoton, letzter Aufruf = total.
    assert!(!progress.is_empty());
    assert!(progress.windows(2).all(|w| w[0].0 <= w[1].0));
    assert!(progress.windows(2).all(|w| w[0].1 == w[1].1));
    let last = *progress.last().unwrap();
    assert_eq!(last, (summary.bytes, summary.bytes));
}

#[test]
fn inspect_iso_matches_inspect_on_the_source_folder() {
    let tree = build_tree("udf-write-inspect");
    let out = common::scratch_dir("udf-write-inspect-out").join("disc.iso");
    write_iso(&tree.root, &out, &mut |_, _| {}, &CancelToken::new()).unwrap();

    let from_folder = inspect(&tree.root);
    let from_iso = inspect_iso(&out).expect("Blu-ray-ISO");
    assert_eq!(from_iso, from_folder);
    assert!(from_iso.has_bdmv);
    assert!(from_iso.aacs);
    assert!(from_iso.bdplus);
    assert!(from_iso.has_disc_inf);
    assert_eq!(from_iso.mkb_version, Some(82));
    assert!(from_iso.disc_id.is_some());
}

#[test]
fn extent_chunks_splits_large_files_into_short_ad_limits() {
    assert!(extent_chunks(0).is_empty());
    assert_eq!(extent_chunks(100), vec![100]);

    let total: u64 = 5 * 512 * 1024 * 1024; // 2,5 GiB
    let chunks = extent_chunks(total);
    assert!(chunks.len() > 1, "2,5 GiB braucht mehrere Extents");
    let max = (1u32 << 30) - 1;
    for c in &chunks {
        assert!(*c > 0);
        assert!(*c <= max, "Extent {c} überschreitet 2^30-1");
    }
    assert_eq!(chunks.iter().map(|c| *c as u64).sum::<u64>(), total);
}

#[test]
fn refuses_a_source_without_bdmv() {
    let src = common::scratch_dir("udf-write-nobdmv");
    fs::write(src.join("README.txt"), b"kein Blu-ray").unwrap();
    let out = common::scratch_dir("udf-write-nobdmv-out").join("disc.iso");
    let err = write_iso(&src, &out, &mut |_, _| {}, &CancelToken::new()).unwrap_err();
    assert!(matches!(err, IsoError::NotBluray));
    assert_eq!(
        err.to_string(),
        "Keine Blu-ray-Struktur (BDMV) im Quellordner"
    );
    assert!(!out.exists());
    assert!(!part_path(&out).exists());
}

#[test]
fn reports_a_target_in_a_missing_folder_without_panicking() {
    let tree = build_tree("udf-write-badtarget");
    let out = common::scratch_dir("udf-write-badtarget-out")
        .join("gibt-es-nicht")
        .join("disc.iso");
    let err = write_iso(&tree.root, &out, &mut |_, _| {}, &CancelToken::new()).unwrap_err();
    assert!(!matches!(err, IsoError::Cancelled));
    assert!(err.to_string().contains("Ziel"), "{err}");
    assert!(!out.exists());
    assert!(!part_path(&out).exists());
}

#[test]
fn cancellation_removes_the_part_file_and_writes_no_target() {
    let tree = build_tree("udf-write-cancel");
    let out = common::scratch_dir("udf-write-cancel-out").join("disc.iso");
    let token = CancelToken::new();
    token.cancel();
    let err = write_iso(&tree.root, &out, &mut |_, _| {}, &token).unwrap_err();
    assert!(matches!(err, IsoError::Cancelled));
    assert_eq!(err.to_string(), "Abgebrochen");
    assert!(!out.exists(), "kein Ziel nach Abbruch");
    assert!(!part_path(&out).exists(), "keine .part-Datei nach Abbruch");
}

/// Ab ~39 Einträgen pro Verzeichnis reichen FIDs über eine Blockgrenze.
#[test]
fn large_directories_round_trip_completely() {
    let tree = build_tree("udf-write-bigdir");
    let mut expected: Vec<String> = Vec::new();
    for i in 0..80 {
        let name = format!("{i:05}.mpls");
        write_file(
            &tree.root,
            &format!("BDMV/MANY/{name}"),
            &pattern(10, i as u8),
        );
        expected.push(name);
    }
    let out = common::scratch_dir("udf-write-bigdir-out").join("disc.iso");
    write_iso(&tree.root, &out, &mut |_, _| {}, &CancelToken::new()).unwrap();
    let img = UdfImage::open(&out).unwrap();
    let mut names = img.list_dir("BDMV/MANY").unwrap().unwrap();
    names.sort();
    assert_eq!(names, expected);
    assert_eq!(
        img.read_file("BDMV/MANY/00079.mpls").unwrap(),
        Some(pattern(10, 79))
    );
}

#[test]
fn an_existing_target_is_never_replaced() {
    let tree = build_tree("udf-write-exists");
    let out = common::scratch_dir("udf-write-exists-out").join("disc.iso");
    fs::write(&out, b"vorhandenes Archiv").unwrap();
    let err = write_iso(&tree.root, &out, &mut |_, _| {}, &CancelToken::new()).unwrap_err();
    assert!(matches!(err, IsoError::TargetNotWritable(_)), "{err}");
    assert_eq!(fs::read(&out).unwrap(), b"vorhandenes Archiv");
    assert!(!part_path(&out).exists());
}

#[test]
fn cancelling_while_writing_removes_the_part_file() {
    let tree = build_tree("udf-write-cancel-mid");
    // Größer als ein Fortschrittsschritt (64 MiB), damit der Abbruch mitten im Schreiben greift.
    write_file(
        &tree.root,
        "BDMV/STREAM/00000.m2ts",
        &vec![0u8; 70 * 1024 * 1024],
    );
    let out = common::scratch_dir("udf-write-cancel-mid-out").join("disc.iso");
    let token = CancelToken::new();
    let t = token.clone();
    let mut saw_part = false;
    let p = part_path(&out);
    let err = write_iso(
        &tree.root,
        &out,
        &mut |_, _| {
            saw_part |= p.exists();
            t.cancel();
        },
        &token,
    )
    .unwrap_err();
    assert!(matches!(err, IsoError::Cancelled));
    assert!(saw_part, "Abbruch erst nach Schreibbeginn");
    assert!(!out.exists());
    assert!(!part_path(&out).exists(), "keine .part-Datei nach Abbruch");
}

/// Lange UTF-8-Namen dürfen das Längenbyte eines ISO-9660-Records nicht
/// überlaufen lassen (Rock-Ridge-NM), sonst ist das Verzeichnis kaputt.
#[test]
fn long_names_keep_iso9660_records_consistent() {
    let tree = build_tree("udf-write-longname");
    let long = "ä".repeat(120); // 240 Bytes UTF-8
    write_file(&tree.root, &format!("{long}.txt"), b"x");
    let out = common::scratch_dir("udf-write-longname-out").join("disc.iso");
    write_iso(&tree.root, &out, &mut |_, _| {}, &CancelToken::new()).unwrap();
    let img = fs::read(&out).unwrap();
    let pvd = &img[16 * 2048..17 * 2048];
    assert_eq!(&pvd[1..6], b"CD001");
    let root = &pvd[156..156 + 34];
    let extent = u32::from_le_bytes(root[2..6].try_into().unwrap()) as usize;
    let size = u32::from_le_bytes(root[10..14].try_into().unwrap()) as usize;
    let dir = &img[extent * 2048..extent * 2048 + size];
    let mut p = 0usize;
    let mut records = 0;
    while p < dir.len() {
        let len = dir[p] as usize;
        if len == 0 {
            p = (p / 2048 + 1) * 2048;
            continue;
        }
        assert!(len >= 34 && p + len <= dir.len(), "Record bei {p} kaputt");
        let name_len = dir[p + 32] as usize;
        assert!(33 + name_len <= len, "Name ragt über den Record bei {p}");
        records += 1;
        p += len;
    }
    // ".", "..", AACS, BDMV, BDSVM, CERTIFICATE, leerer Ordner, lange Datei …
    assert!(records >= 4, "{records}");
    assert!(
        UdfImage::open(&out)
            .unwrap()
            .read_file(&format!("{long}.txt"))
            .unwrap()
            .is_some(),
        "UDF behält den vollen Namen"
    );
}
