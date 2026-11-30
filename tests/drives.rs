use std::path::PathBuf;

use plattenbau_core::drives::{
    DriveEvent, DriveInfo, DriveProvider, ReadIssue, SystemDrives, classify_read_error, diff_drives,
};

fn drive(letter: &str, label: Option<&str>) -> DriveInfo {
    DriveInfo {
        letter: letter.into(),
        path: PathBuf::from(format!("{letter}\\")),
        label: label.map(str::to_string),
        has_media: label.is_some(),
    }
}

#[test]
fn inserting_a_disc_creates_an_insert_event() {
    let before = vec![drive("E:", None)];
    let after = vec![drive("E:", Some("DOCTOR_WHO_S1_D1"))];
    assert_eq!(
        diff_drives(&before, &after),
        vec![DriveEvent::Inserted(after[0].clone())]
    );
}

#[test]
fn removing_a_disc_creates_a_removed_event() {
    let before = vec![drive("E:", Some("X"))];
    let after = vec![drive("E:", None)];
    assert_eq!(
        diff_drives(&before, &after),
        vec![DriveEvent::Removed {
            letter: "E:".into()
        }]
    );
}

#[test]
fn swapping_discs_creates_removed_and_inserted() {
    let before = vec![drive("E:", Some("DISC_1"))];
    let after = vec![drive("E:", Some("DISC_2"))];
    assert_eq!(
        diff_drives(&before, &after),
        vec![
            DriveEvent::Removed {
                letter: "E:".into()
            },
            DriveEvent::Inserted(after[0].clone())
        ]
    );
}

#[test]
fn unchanged_drives_create_no_events() {
    let s = vec![drive("E:", Some("A")), drive("F:", None)];
    assert!(diff_drives(&s, &s).is_empty());
}

#[test]
fn unplugged_usb_drive_with_disc_is_removed() {
    let before = vec![drive("E:", Some("A"))];
    assert_eq!(
        diff_drives(&before, &[]),
        vec![DriveEvent::Removed {
            letter: "E:".into()
        }]
    );
}

#[test]
fn classifies_copy_protection_messages() {
    for msg in [
        "libdvdread: Encrypted DVD support unavailable.",
        "libdvdread: CSS authentication failed",
        "[dvdvideo] scrambled sector found",
        "Error opening input: this DVD is encrypted",
        "libdvdcss: failed to read disc key",
        "authentication success flag (ASF) not 1 after reading disc key (region mismatch?)",
    ] {
        assert_eq!(classify_read_error(msg), ReadIssue::CopyProtected, "{msg}");
    }
}

#[test]
fn classifies_missing_media_and_other_errors() {
    assert_eq!(
        classify_read_error("Das Gerät ist nicht bereit."),
        ReadIssue::NoMedia
    );
    assert_eq!(
        classify_read_error("The device is not ready."),
        ReadIssue::NoMedia
    );
    match classify_read_error("Input/output error\nread failed at sector 123") {
        ReadIssue::Unreadable(m) => assert!(m.contains("sector 123")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn read_issues_have_german_messages() {
    assert_eq!(
        ReadIssue::CopyProtected.message(),
        "Diese Disc ist kopiergeschützt, die Entschlüsselung ist fehlgeschlagen. Versuchen Sie ein anderes Laufwerk oder legen Sie die Disc als ISO ein."
    );
    assert!(ReadIssue::NoMedia.message().contains("Keine Disc"));
}

#[test]
fn system_drives_lists_only_optical_drives_without_panicking() {
    // This machine may have no optical drive; the call must still work.
    let list = SystemDrives.list();
    for d in &list {
        assert!(d.letter.len() == 2 && d.letter.ends_with(':'), "{d:?}");
        assert_ne!(d.letter, "C:");
    }
}

#[test]
fn ejecting_an_unknown_drive_is_an_error() {
    assert!(SystemDrives.eject("Q:").is_err());
    assert!(SystemDrives.eject("not a drive").is_err());
}
