mod common;

use std::fs;

use plattenbau_core::source::{SourceError, SourceKind, detect_source, read_title_count};

#[test]
fn detects_folder_containing_video_ts() {
    let d = common::scratch_dir("detect-parent");
    fs::create_dir_all(d.join("VIDEO_TS")).unwrap();
    fs::write(d.join("VIDEO_TS/VIDEO_TS.IFO"), b"x").unwrap();
    assert_eq!(
        detect_source(&d).unwrap(),
        SourceKind::DvdFolder { root: d.clone() }
    );
}

#[test]
fn detects_video_ts_folder_itself() {
    let d = common::scratch_dir("detect-self");
    let vt = d.join("VIDEO_TS");
    fs::create_dir_all(&vt).unwrap();
    fs::write(vt.join("VIDEO_TS.IFO"), b"x").unwrap();
    assert_eq!(
        detect_source(&vt).unwrap(),
        SourceKind::DvdFolder { root: d.clone() }
    );
}

#[test]
fn detects_iso_file() {
    let d = common::scratch_dir("detect-iso");
    let iso = d.join("DOCTOR_WHO_S1_D1.iso");
    let mut bytes = vec![0u8; 4096];
    bytes[100..108].copy_from_slice(b"VIDEO_TS");
    fs::write(&iso, bytes).unwrap();
    assert_eq!(
        detect_source(&iso).unwrap(),
        SourceKind::DvdIso { path: iso }
    );
}

#[test]
fn detects_media_files_sorted() {
    let d = common::scratch_dir("detect-mkv");
    for n in ["b.mkv", "a.mkv", "notes.txt", "c.MP4"] {
        fs::write(d.join(n), b"x").unwrap();
    }
    match detect_source(&d).unwrap() {
        SourceKind::MediaFiles { files } => {
            let names: Vec<_> = files
                .iter()
                .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            assert_eq!(names, vec!["a.mkv", "b.mkv", "c.MP4"]);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn empty_folder_is_a_clear_error() {
    let d = common::scratch_dir("detect-empty");
    let err = detect_source(&d).unwrap_err();
    assert!(matches!(err, SourceError::Unsupported(_)));
    assert!(err.to_string().contains("Keine DVD"), "{err}");
}

#[test]
fn missing_path_is_a_clear_error() {
    let err = detect_source(std::path::Path::new("Z:/gibt/es/nicht")).unwrap_err();
    assert!(matches!(err, SourceError::NotFound(_)));
}

#[test]
fn reads_title_count_from_video_ts_ifo() {
    let bytes = include_bytes!("fixtures/dvd/vmg_7_titles.ifo");
    assert_eq!(read_title_count(bytes).unwrap(), 7);
}

#[test]
fn rejects_non_ifo_bytes() {
    assert!(read_title_count(b"not an ifo file").is_err());
    let mut bad = include_bytes!("fixtures/dvd/vmg_7_titles.ifo").to_vec();
    bad.truncate(100);
    assert!(read_title_count(&bad).is_err());
}
