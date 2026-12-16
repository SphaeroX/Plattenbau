mod common;

use std::collections::BTreeSet;
use std::path::Path;

use plattenbau_core::archive::{
    DiskSpace, ManifestEntry, ManifestKind, SpaceError, SystemDiskSpace, VerifyIssue,
    add_to_manifest, archived_episodes, check_space, cleanup_parts, media_dir_for,
    next_unarchived_episode, part_path, verify_archive,
};
use plattenbau_core::export::{ExportJob, run_export};
use plattenbau_core::process::{CancelToken, SystemRunner};
use plattenbau_core::source::analyze_source;

struct FakeSpace(u64);
impl DiskSpace for FakeSpace {
    fn free_bytes(&self, _: &Path) -> Option<u64> {
        Some(self.0)
    }
}

#[test]
fn space_check_compares_with_reserve() {
    let gb = 1_000_000_000u64;
    assert!(check_space(&FakeSpace(10 * gb), Path::new("F:\\"), 2000.0).is_ok());
    let err = check_space(&FakeSpace(2 * gb), Path::new("F:\\"), 2000.0).unwrap_err();
    assert!(matches!(err, SpaceError::NotEnough { .. }));
    let msg = err.to_string();
    assert!(msg.contains("Nicht genug Speicherplatz"), "{msg}");
    assert!(msg.contains("GB"), "{msg}");
}

#[test]
fn system_disk_space_resolves_missing_subfolders() {
    let d = common::scratch_dir("space");
    let free = SystemDiskSpace
        .free_bytes(&d.join("gibt/es/noch/nicht"))
        .unwrap();
    assert!(free > 0);
}

#[test]
fn part_files_are_used_while_writing_and_removed_on_cancel() {
    assert_eq!(
        part_path(Path::new("C:\\a\\b.mkv")),
        Path::new("C:\\a\\b.mkv.part")
    );
    let src = common::generate_video(&common::VideoSpec {
        duration_secs: 120,
        width: 720,
        height: 576,
        ..Default::default()
    });
    let probe = common::ffmpeg_paths().ffprobe;
    let t = analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0);
    let dir = common::scratch_dir("parts");
    let out = dir.join("ok.mkv");
    run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &ExportJob {
            title: t.clone(),
            output: out.clone(),
            range: None,
        },
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    assert!(out.is_file());
    assert!(!part_path(&out).exists());

    let cancelled = dir.join("cancel.mkv");
    let token = CancelToken::new();
    token.cancel();
    let _ = run_export(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &ExportJob {
            title: t,
            output: cancelled.clone(),
            range: None,
        },
        Box::new(|_| {}),
        token,
    );
    assert!(!cancelled.exists());
    assert!(!part_path(&cancelled).exists());
}

#[test]
fn orphaned_part_files_are_cleaned_up() {
    let d = common::scratch_dir("orphans");
    std::fs::create_dir_all(d.join("Serien/X/Season 01")).unwrap();
    std::fs::write(d.join("Serien/X/Season 01/a.mkv.part"), b"x").unwrap();
    std::fs::write(d.join("Serien/X/Season 01/b.mkv"), b"x").unwrap();
    std::fs::write(d.join("c.mp4.part"), b"x").unwrap();
    assert_eq!(cleanup_parts(&d), 2);
    assert!(d.join("Serien/X/Season 01/b.mkv").exists());
    assert!(!d.join("c.mp4.part").exists());
}

#[test]
fn media_dir_is_the_series_or_movie_folder() {
    let root = Path::new("F:\\A");
    assert_eq!(
        media_dir_for(&root.join("Serien/DW (2005)/Season 01/x.mkv")),
        root.join("Serien/DW (2005)")
    );
    assert_eq!(
        media_dir_for(&root.join("Serien/DW (2005)/behind the scenes/x.mkv")),
        root.join("Serien/DW (2005)")
    );
    assert_eq!(
        media_dir_for(&root.join("Filme/F (2010)/F (2010).mkv")),
        root.join("Filme/F (2010)")
    );
}

#[test]
fn manifest_checksums_detect_changes_and_missing_files() {
    let root = common::scratch_dir("manifest");
    let show = root.join("Serien/DW (2005)");
    let season = show.join("Season 01");
    std::fs::create_dir_all(&season).unwrap();
    let f1 = season.join("e1.mkv");
    let f2 = season.join("e2.mkv");
    std::fs::write(&f1, b"episode one").unwrap();
    std::fs::write(&f2, b"episode two").unwrap();
    for (f, n) in [(&f1, 1), (&f2, 2)] {
        add_to_manifest(
            f,
            ManifestEntry::describe(f, Some(1), vec![n], "Disc 1", "H.265").unwrap(),
        )
        .unwrap();
    }
    let manifest = std::fs::read_to_string(show.join(".plattenbau/manifest.json")).unwrap();
    assert!(manifest.contains(&blake3::hash(b"episode one").to_hex().to_string()));
    assert!(
        manifest.contains("Season 01/e1.mkv"),
        "relative paths with forward slashes"
    );
    assert!(verify_archive(&root).is_empty());

    std::fs::write(&f1, b"episode ONE").unwrap();
    std::fs::remove_file(&f2).unwrap();
    let issues = verify_archive(&root);
    assert_eq!(issues.len(), 2);
    assert!(
        issues
            .iter()
            .any(|i| matches!(i, VerifyIssue::Changed(p) if p.ends_with("e1.mkv")))
    );
    assert!(
        issues
            .iter()
            .any(|i| matches!(i, VerifyIssue::Missing(p) if p.ends_with("e2.mkv")))
    );
}

#[test]
fn archived_episodes_drive_the_next_start_episode() {
    let root = common::scratch_dir("index");
    let season = root.join("Serien/DW (2005)/Season 01");
    std::fs::create_dir_all(&season).unwrap();
    for n in [1u32, 2, 3, 4] {
        let f = season.join(format!("e{n}.mkv"));
        std::fs::write(&f, format!("{n}")).unwrap();
        add_to_manifest(
            &f,
            ManifestEntry::describe(&f, Some(1), vec![n], "Disc 1", "Remux").unwrap(),
        )
        .unwrap();
    }
    let show = root.join("Serien/DW (2005)");
    let done = archived_episodes(&show);
    assert_eq!(done, BTreeSet::from([(1, 1), (1, 2), (1, 3), (1, 4)]));
    assert_eq!(next_unarchived_episode(&done, 1), 5);
    assert_eq!(next_unarchived_episode(&done, 2), 1);
    assert!(archived_episodes(&root.join("gibt-es-nicht")).is_empty());
}

/// MakeMKV rips into a `<file>.part` folder; a crash leaves the folder behind.
#[test]
fn cleanup_removes_leftover_part_folders() {
    let d = common::scratch_dir("archive-part-folder");
    let season = d.join("Serie/Season 01");
    let work = season.join("Folge.mkv.part");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("title_t00.mkv"), b"halb").unwrap();
    std::fs::write(season.join("Fertig.mkv"), b"ganz").unwrap();

    assert_eq!(plattenbau_core::archive::cleanup_parts(&d), 1);
    assert!(!work.exists());
    assert!(season.join("Fertig.mkv").is_file());
}

/// The archive folder is remembered between sessions. On another drive with
/// the same letter it does not exist; the app must say so instead of
/// recreating the whole path there.
#[test]
fn a_missing_archive_root_is_refused() {
    use plattenbau_core::archive::{TargetError, require_target_root};

    let d = common::scratch_dir("archive-root");
    assert_eq!(require_target_root(&d), Ok(()));

    let gone = d.join("Ripp DVD").join("Serie").join("Disc 9");
    let err = require_target_root(&gone).unwrap_err();
    assert!(matches!(err, TargetError::Missing(_)), "{err:?}");
    let text = err.to_string();
    assert!(text.contains("existiert nicht"), "{text}");
    assert!(text.contains("Disc 9"), "{text}");
    assert!(!gone.exists(), "checking must not create anything");

    std::fs::write(d.join("datei.txt"), b"x").unwrap();
    assert!(matches!(
        require_target_root(&d.join("datei.txt")),
        Err(TargetError::Missing(_))
    ));
    assert_eq!(
        require_target_root(std::path::Path::new("")),
        Err(TargetError::NotChosen)
    );
}

#[test]
fn new_folders_are_reported_and_removed_again_while_empty() {
    use plattenbau_core::archive::{create_dirs, remove_empty_dirs};

    let root = common::scratch_dir("archive-create-dirs");
    std::fs::create_dir_all(root.join("Serien")).unwrap();
    let season = root.join("Serien").join("Serie (2005)").join("Season 01");

    let created = create_dirs(&season).unwrap();
    assert_eq!(
        created,
        vec![root.join("Serien").join("Serie (2005)"), season.clone()],
        "only folders that did not exist, outermost first"
    );
    assert_eq!(
        create_dirs(&season).unwrap(),
        Vec::<std::path::PathBuf>::new()
    );

    // Nothing was written: both go, the folder that was there before stays.
    remove_empty_dirs(&created);
    assert!(!root.join("Serien").join("Serie (2005)").exists());
    assert!(root.join("Serien").is_dir());

    // A folder that received a file is kept, together with its parents.
    let created = create_dirs(&season).unwrap();
    std::fs::write(root.join("Serien/Serie (2005)/tvshow.nfo"), b"x").unwrap();
    remove_empty_dirs(&created);
    assert!(!season.exists());
    assert!(root.join("Serien/Serie (2005)/tvshow.nfo").is_file());
}

/// "Erneut" after the first episode was written: the space check asks for the
/// first target of the job, which now exists as a file. Windows'
/// `GetDiskFreeSpaceExW` only takes a folder, so the check failed with
/// „Freier Speicherplatz … konnte nicht ermittelt werden.“
#[test]
fn system_disk_space_works_for_an_existing_target_file() {
    let d = common::scratch_dir("space-existing-file");
    let file = d.join("S12E01 - Der Heiratsantrag.mkv");
    std::fs::write(&file, b"schon archiviert").unwrap();
    let free = SystemDiskSpace.free_bytes(&file);
    assert!(free.is_some_and(|f| f > 0), "{free:?}");
    assert!(
        !matches!(
            check_space(&SystemDiskSpace, &file, 0.0),
            Err(SpaceError::Unknown(_))
        ),
        "Platz muss für eine schon geschriebene Zieldatei ermittelbar sein"
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        b"schon archiviert",
        "die Prüfung fasst die Datei nicht an"
    );
}

#[test]
fn backup_manifest_entry_is_a_different_kind_and_blocks_no_exports() {
    let root = common::scratch_dir("manifest-backup");
    let show = root.join("Serien/S (2005)");
    let season = show.join("Season 01");
    std::fs::create_dir_all(&season).unwrap();
    let backup = show.join(".plattenbau-backup");
    std::fs::create_dir_all(backup.join("BDMV")).unwrap();
    std::fs::create_dir_all(backup.join("CERTIFICATE")).unwrap();
    std::fs::write(backup.join("BDMV/index.bdmv"), b"index").unwrap();
    std::fs::write(backup.join("CERTIFICATE/id.bdmv"), b"id").unwrap();

    let entry = ManifestEntry::describe_backup(&backup, "Disc 1").unwrap();
    assert_eq!(entry.kind, ManifestKind::Backup);
    assert_eq!(entry.file, ".plattenbau-backup");
    assert_eq!(entry.season, None);
    assert!(entry.episodes.is_empty());
    add_to_manifest(&backup, entry).unwrap();

    let f = season.join("e1.mkv");
    std::fs::write(&f, b"episode").unwrap();
    add_to_manifest(
        &f,
        ManifestEntry::describe(&f, Some(1), vec![1], "Disc 1", "H.265").unwrap(),
    )
    .unwrap();

    let manifest = std::fs::read_to_string(show.join(".plattenbau/manifest.json")).unwrap();
    assert!(manifest.contains("\"kind\": \"backup\""), "{manifest}");
    assert!(manifest.contains("\"kind\": \"title\""), "{manifest}");
    assert_eq!(
        archived_episodes(&show),
        BTreeSet::from([(1, 1)]),
        "Backup blockiert die nächste Folge nicht"
    );
    assert_eq!(next_unarchived_episode(&archived_episodes(&show), 1), 2);
    assert!(verify_archive(&root).is_empty());

    // Old manifests without the kind field still describe title jobs.
    let old = r#"{"file":"x.mkv","size":1,"blake3":"x","season":null,"episodes":[],"source":"Disc","profile":"Remux","created":1}"#;
    let old: ManifestEntry = serde_json::from_str(old).unwrap();
    assert_eq!(old.kind, ManifestKind::Title);
}

#[test]
fn iso_manifest_entry_is_a_different_kind_and_blocks_no_exports() {
    let root = common::scratch_dir("manifest-iso");
    let show = root.join("Filme/F (2010)");
    let season = show.join("Season 01");
    std::fs::create_dir_all(&season).unwrap();
    let iso = show.join("F (2010).iso");
    std::fs::write(&iso, b"iso image bytes").unwrap();

    let entry = ManifestEntry::describe_iso(&iso, "Disc 1").unwrap();
    assert_eq!(entry.kind, ManifestKind::Iso);
    assert_eq!(entry.file, "F (2010).iso");
    assert_eq!(entry.size, b"iso image bytes".len() as u64);
    assert_eq!(
        entry.blake3,
        blake3::hash(b"iso image bytes").to_hex().to_string()
    );
    assert_eq!(entry.season, None);
    assert!(entry.episodes.is_empty());
    add_to_manifest(&iso, entry).unwrap();

    let f = season.join("e1.mkv");
    std::fs::write(&f, b"episode").unwrap();
    add_to_manifest(
        &f,
        ManifestEntry::describe(&f, Some(1), vec![1], "Disc 1", "H.265").unwrap(),
    )
    .unwrap();
    let manifest = std::fs::read_to_string(show.join(".plattenbau/manifest.json")).unwrap();
    assert!(manifest.contains("\"kind\": \"iso\""), "{manifest}");
    assert!(manifest.contains("\"kind\": \"title\""), "{manifest}");
    assert_eq!(archived_episodes(&show), BTreeSet::from([(1, 1)]));
    assert_eq!(next_unarchived_episode(&archived_episodes(&show), 1), 2);
    assert!(verify_archive(&root).is_empty());

    std::fs::write(&iso, b"manipulated").unwrap();
    let issues = verify_archive(&root);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(matches!(&issues[0], VerifyIssue::Changed(p) if p.ends_with("F (2010).iso")));

    std::fs::remove_file(&iso).unwrap();
    let issues = verify_archive(&root);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(matches!(&issues[0], VerifyIssue::Missing(p) if p.ends_with("F (2010).iso")));
}

/// Craft an ISO entry carrying episode numbers: `archived_episodes` ignores it
/// because only title entries count.
#[test]
fn crafted_iso_entry_does_not_count_as_archived_episode() {
    let root = common::scratch_dir("manifest-iso-stray");
    let show = root.join("Serien/S (2005)");
    std::fs::create_dir_all(&show).unwrap();
    let iso = show.join("disc.iso");
    std::fs::write(&iso, b"iso").unwrap();
    let mut entry = ManifestEntry::describe_iso(&iso, "Disc 1").unwrap();
    entry.season = Some(1);
    entry.episodes = vec![7];
    add_to_manifest(&iso, entry).unwrap();
    assert!(archived_episodes(&show).is_empty());
}

#[test]
fn write_iso_entry_verifies_until_the_image_changes() {
    use plattenbau_core::bluray::udf_write::write_iso;

    let root = common::scratch_dir("iso-archive-integration");
    let src = common::scratch_dir("iso-archive-source");
    std::fs::create_dir_all(src.join("BDMV")).unwrap();
    std::fs::write(src.join("BDMV/index.bdmv"), b"index").unwrap();
    let iso = root.join("Filme/F (2010)/F (2010).iso");
    std::fs::create_dir_all(iso.parent().unwrap()).unwrap();
    write_iso(&src, &iso, &mut |_, _| {}, &CancelToken::new()).unwrap();

    let entry = ManifestEntry::describe_iso(&iso, "Disc 1").unwrap();
    assert_eq!(entry.kind, ManifestKind::Iso);
    add_to_manifest(&iso, entry).unwrap();
    assert!(verify_archive(&root).is_empty());

    let mut bytes = std::fs::read(&iso).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&iso, bytes).unwrap();
    let issues = verify_archive(&root);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(matches!(&issues[0], VerifyIssue::Changed(p) if p.ends_with("F (2010).iso")));
}

/// Ein ISO in einem Staffelordner wird relativ zum Serienordner vermerkt,
/// sonst meldet die Prüfung es als fehlend.
#[test]
fn iso_in_a_season_folder_verifies() {
    use plattenbau_core::bluray::udf_write::write_iso;

    let root = common::scratch_dir("iso-archive-season");
    let src = common::scratch_dir("iso-archive-season-source");
    std::fs::create_dir_all(src.join("BDMV")).unwrap();
    std::fs::write(src.join("BDMV/index.bdmv"), b"index").unwrap();
    let iso = root.join("Serien/S (2005)/Season 01/S (2005) - Disc 1.iso");
    std::fs::create_dir_all(iso.parent().unwrap()).unwrap();
    write_iso(&src, &iso, &mut |_, _| {}, &CancelToken::new()).unwrap();

    let entry = ManifestEntry::describe_iso(&iso, "Disc 1").unwrap();
    assert_eq!(entry.file, "Season 01/S (2005) - Disc 1.iso");
    add_to_manifest(&iso, entry).unwrap();
    assert!(
        verify_archive(&root).is_empty(),
        "{:?}",
        verify_archive(&root)
    );
}
