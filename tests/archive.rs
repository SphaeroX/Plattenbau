mod common;

use std::collections::BTreeSet;
use std::path::Path;

use plattenbau_core::archive::{
    DiskSpace, ManifestEntry, SpaceError, SystemDiskSpace, VerifyIssue, add_to_manifest,
    archived_episodes, check_space, cleanup_parts, media_dir_for, next_unarchived_episode,
    part_path, verify_archive,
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
