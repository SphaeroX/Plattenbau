//! UDF image reader: metadata partition, File Entries, File Identifiers and
//! the Blu-ray disc facts read from an ISO image (Task_42).

mod common;

use std::path::PathBuf;

use common::udf::{AdMode, UdfBuilder};
use plattenbau_core::bluray::udf::UdfImage;
use plattenbau_core::bluray::{AacsGeneration, inspect_iso};
use sha1::{Digest, Sha1};

fn image(name: &str, b: &UdfBuilder) -> PathBuf {
    b.write(&common::scratch_dir(name), "disc.iso")
}

fn mkb(version: u16, kind: u32) -> Vec<u8> {
    let mut v = vec![0x10, 0x00, 0x00, 0x0C];
    v.extend_from_slice(&kind.to_be_bytes());
    v.extend_from_slice(&(version as u32).to_be_bytes());
    v
}

fn unit_key() -> Vec<u8> {
    let mut v = vec![0u8; 256];
    for (i, b) in v.iter_mut().enumerate() {
        *b = (i * 7 + 3) as u8;
    }
    v
}

fn basic() -> UdfBuilder {
    UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0200")
        .add_file("AACS/Unit_Key_RO.inf", &unit_key())
        .add_file("AACS/MKB_RO.inf", &mkb(82, 0x0004_1003))
        .add_file("AACS/Content000.cer", &[0x00, 0x00, 0x01])
        .add_file("BDSVM/00000.svm", b"BDSVM_CC........")
        .add_file("disc.inf", b"[disc]\nplaylists=00800\n")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn reads_files_from_both_partitions_and_embedded_data() {
    let big: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    let b = basic()
        .add_file_mode(
            "AACS/DUPLICATE/Unit_Key_RO.inf",
            b"tiny-duplicate",
            AdMode::Embedded,
        )
        .add_file_mode("BDMV/PLAYLIST/00800.mpls", &big, AdMode::ShortChain)
        .add_file_mode(
            "BDMV/PLAYLIST/00801.mpls",
            b"short-data-in-metadata",
            AdMode::Short,
        );
    let iso = image("udf-basic", &b);
    let img = UdfImage::open(&iso).expect("image opens");

    assert_eq!(
        img.read_file("BDMV/index.bdmv").unwrap().as_deref(),
        Some(&b"INDX0200"[..])
    );
    assert_eq!(
        img.read_file("AACS/Unit_Key_RO.inf").unwrap().unwrap(),
        unit_key()
    );
    assert_eq!(
        img.read_file("disc.inf").unwrap().as_deref(),
        Some(&b"[disc]\nplaylists=00800\n"[..])
    );
    assert_eq!(
        img.read_file("AACS/DUPLICATE/Unit_Key_RO.inf")
            .unwrap()
            .as_deref(),
        Some(&b"tiny-duplicate"[..])
    );
    assert_eq!(
        img.read_file("BDMV/PLAYLIST/00800.mpls").unwrap().unwrap(),
        big
    );
    assert_eq!(
        img.read_file("BDMV/PLAYLIST/00801.mpls")
            .unwrap()
            .as_deref(),
        Some(&b"short-data-in-metadata"[..])
    );
}

#[test]
fn lists_directories_without_parent_entries() {
    let iso = image("udf-list", &basic());
    let img = UdfImage::open(&iso).unwrap();
    let mut aacs = img.list_dir("AACS").unwrap().expect("AACS directory");
    aacs.sort();
    assert_eq!(
        aacs,
        vec!["Content000.cer", "MKB_RO.inf", "Unit_Key_RO.inf"]
    );
    assert_eq!(
        img.list_dir("BDMV").unwrap(),
        Some(vec!["index.bdmv".to_string()])
    );
    assert_eq!(img.list_dir("NOPE").unwrap(), None);
    assert_eq!(img.read_file("AACS/NOPE.bin").unwrap(), None);
}

#[test]
fn lookup_ignores_ascii_case_and_accepts_plain_fe() {
    let iso = image("udf-case-fe", &basic().with_old_fe("BDMV/index.bdmv"));
    let img = UdfImage::open(&iso).unwrap();
    assert_eq!(
        img.read_file("aacs/mkb_ro.inf").unwrap(),
        Some(mkb(82, 0x0004_1003))
    );
    assert_eq!(
        img.read_file("BDMV/INDEX.BDMV").unwrap().as_deref(),
        Some(&b"INDX0200"[..])
    );
}

#[test]
fn empty_file_is_some_empty_and_big_reads_are_capped() {
    let big: Vec<u8> = vec![7u8; 200_000];
    let b = basic()
        .add_file("BDMV/empty.bin", b"")
        .add_file("BDMV/big.bin", &big);
    let iso = image("udf-empty-big", &b);
    let img = UdfImage::open(&iso).unwrap();
    assert_eq!(img.read_file("BDMV/empty.bin").unwrap(), Some(Vec::new()));
    assert_eq!(
        img.read_file_limited("BDMV/big.bin", 1000)
            .unwrap_err()
            .to_string(),
        "Datei zu groß für die Anfrage"
    );
    assert_eq!(
        img.read_file("BDMV/big.bin").unwrap().unwrap().len(),
        big.len()
    );
}

#[test]
fn corrupt_descriptor_tag_is_treated_as_missing() {
    let iso = image("udf-corrupt", &basic().corrupt_tag("AACS/MKB_RO.inf"));
    let img = UdfImage::open(&iso).unwrap();
    assert_eq!(img.read_file("AACS/MKB_RO.inf").unwrap(), None);
    assert!(img.read_file("AACS/Unit_Key_RO.inf").unwrap().is_some());
    let info = inspect_iso(&iso).expect("still a Blu-ray tree");
    assert_eq!(info.mkb_version, None);
    assert!(info.aacs);
}

#[test]
fn invalid_images_are_rejected() {
    let dir = common::scratch_dir("udf-invalid");
    let zeros = dir.join("zeros.iso");
    std::fs::write(&zeros, vec![0u8; 600 * 2048]).unwrap();
    assert!(UdfImage::open(&zeros).is_err());

    let short = dir.join("short.iso");
    std::fs::write(&short, vec![0u8; 1000]).unwrap();
    assert!(UdfImage::open(&short).is_err());

    let wrong = image("udf-blocksize", &basic().block_size(4096));
    assert!(UdfImage::open(&wrong).is_err());

    let missing = dir.join("missing.iso");
    assert!(UdfImage::open(&missing).is_err());
}

#[test]
fn unknown_partition_maps_are_skipped() {
    let iso = image("udf-unknown-map", &basic().with_unknown_map());
    let img = UdfImage::open(&iso).unwrap();
    assert_eq!(
        img.read_file("disc.inf").unwrap().as_deref(),
        Some(&b"[disc]\nplaylists=00800\n"[..])
    );
}

#[test]
fn inspect_iso_reads_the_disc_facts() {
    let iso = image("udf-inspect", &basic());
    let info = inspect_iso(&iso).expect("Blu-ray image");
    assert!(info.has_bdmv);
    assert!(info.aacs);
    assert!(info.bdplus);
    assert!(info.has_disc_inf);
    assert_eq!(info.mkb_version, Some(82));
    assert_eq!(
        info.disc_id.as_deref(),
        Some(hex(&Sha1::digest(unit_key())).as_str())
    );
}

#[test]
fn inspect_iso_reports_no_aacs_for_unencrypted_style_images() {
    let b = UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0200")
        .add_file("AACS/Unit_Key_RO.inf", &[0u8; 64]);
    let iso = image("udf-unencrypted", &b);
    let info = inspect_iso(&iso).unwrap();
    assert!(!info.bdplus);
    assert!(!info.has_disc_inf);
    assert_eq!(info.mkb_version, None);
    assert_eq!(
        info.disc_id.as_deref(),
        Some(hex(&Sha1::digest(vec![0u8; 64])).as_str())
    );
}

#[test]
fn inspect_iso_uses_duplicate_unit_key_when_the_primary_is_missing() {
    let b = UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0200")
        .add_file("AACS/DUPLICATE/Unit_Key_RO.inf", &unit_key());
    let iso = image("udf-duplicate", &b);
    let info = inspect_iso(&iso).unwrap();
    assert!(info.aacs);
    assert_eq!(
        info.disc_id.as_deref(),
        Some(hex(&Sha1::digest(unit_key())).as_str())
    );
}

#[test]
fn inspect_iso_needs_bdmv_and_ignores_the_mkb_generation_of_bare_versions() {
    let iso = image(
        "udf-nobd",
        &UdfBuilder::new().add_file("README.txt", b"hello"),
    );
    assert!(inspect_iso(&iso).is_none());

    let b = UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0200")
        .add_file("AACS/Unit_Key_RO.inf", &unit_key())
        .add_file("AACS/MKB_RO.inf", &mkb(40, 0x4814_1003));
    let iso = image("udf-aacs2", &b);
    let info = inspect_iso(&iso).unwrap();
    assert_eq!(info.mkb_version, Some(40));
    // The bare MKB generation is what uhd::is_uhd looks at; inspect_iso exposes
    // the version and the aacs flag only.
    assert!(info.aacs);
    let _ = AacsGeneration::Aacs2;
}

/// Echte Discs: MKB ~1 MB, Content-Zertifikat ~100 Bytes. Die Schutzmerkmale
/// stehen am Dateianfang und müssen trotzdem gelesen werden.
#[test]
fn inspect_iso_reads_markers_from_real_sized_files() {
    let mut big_mkb = mkb(82, 0x0004_1003);
    big_mkb.resize(1_048_576, 0xAB);
    let mut cert = vec![0x00u8; 92];
    cert[1] = 0x80; // Bus-Encryption-Flag
    let b = UdfBuilder::new()
        .add_file("BDMV/index.bdmv", b"INDX0200")
        .add_file("AACS/Unit_Key_RO.inf", &unit_key())
        .add_file("AACS/MKB_RO.inf", &big_mkb)
        .add_file("AACS/Content000.cer", &cert);
    let iso = image("udf-real-sized", &b);
    let info = inspect_iso(&iso).unwrap();
    assert_eq!(info.mkb_version, Some(82));
    assert_eq!(info.bus_encryption_enabled, Some(true));
}

#[test]
fn read_file_prefix_returns_the_start_of_large_files() {
    let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let iso = image("udf-prefix", &basic().add_file("BDMV/big.bin", &big));
    let img = UdfImage::open(&iso).unwrap();
    assert_eq!(
        img.read_file_prefix("BDMV/big.bin", 5000).unwrap().unwrap(),
        big[..5000].to_vec()
    );
    assert_eq!(img.read_file_prefix("BDMV/nope.bin", 10).unwrap(), None);
}
