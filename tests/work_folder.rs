//! "Zielplatte ist voll" on an empty 6 TB drive: before an encode the disc is
//! read into the work folder, which by default sits on the system drive. The
//! message has to name the drive that is really full, the work folder has to
//! go where the space is, and staged gigabytes must not pile up there.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use plattenbau_core::archive::DiskSpace;
use plattenbau_core::export::{ExportError, ExportJob, run_export};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{
    FfmpegExecutor, Job, JobExecutor, JobItem, WORK_DIR_NAME, choose_work_root, cleanup_work_root,
    remove_job_work,
};
use plattenbau_core::source::{Title, TitleInput};

const DISK_FULL: &str = "[matroska @ 0x1] Error writing packet\nav_interleaved_write_frame(): No space left on device\nError closing file: No space left on device\n";

/// FFmpeg stand-in that runs out of space while writing.
struct FullDisk;

impl ProcessRunner for FullDisk {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        std::fs::write(spec.args_lossy().last().unwrap(), b"mkv").unwrap();
        on_line("out_time_us=1000000");
        on_line("progress=continue");
        Ok(ProcessOutput {
            exit_code: Some(1),
            stderr: DISK_FULL.into(),
            ..Default::default()
        })
    }
}

fn title() -> Title {
    let mut t = Title::empty(
        3,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 3,
        },
    );
    t.duration_secs = 1318.0;
    t
}

fn job(id: u64, output: PathBuf) -> Job {
    Job::new(
        id,
        "Disc".into(),
        true,
        vec![JobItem {
            title: title(),
            range: None,
            output,
            episode: None,
        }],
        Some(Default::default()),
        None,
    )
}

#[test]
fn volle_platte_nennt_den_ordner_der_wirklich_voll_ist() {
    let dir = common::scratch_dir("work-full-export");
    let out = dir.join("Film.mkv");
    let err = run_export(
        &FullDisk,
        Path::new("ffmpeg"),
        &ExportJob {
            title: title(),
            output: out.clone(),
            range: None,
        },
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::DiskFull { .. }), "{err:?}");
    let text = err.to_string();
    assert!(text.contains(&dir.display().to_string()), "{text}");
    assert!(!text.contains("Zielfestplatte"), "{text}");
    assert!(!plattenbau_core::archive::part_path(&out).exists());
}

#[test]
fn volle_platte_beim_einlesen_verweist_auf_den_arbeitsordner() {
    let dir = common::scratch_dir("work-full-stage");
    let exec = FfmpegExecutor {
        runner: Box::new(FullDisk),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx264".into(),
        work_root: dir.join("work"),
        http: None,
    };
    let j = job(5, dir.join("Archiv").join("Film.mkv"));
    let err = exec
        .read_item(&j, 0, Box::new(|_| {}), &CancelToken::new())
        .unwrap_err();
    assert!(err.contains("Arbeitsordner"), "{err}");
    assert!(err.contains("Einstellungen"), "{err}");
    assert!(
        err.contains(&dir.join("work").display().to_string()),
        "{err}"
    );
}

struct Free(HashMap<PathBuf, u64>);

impl DiskSpace for Free {
    fn free_bytes(&self, path: &Path) -> Option<u64> {
        path.ancestors().find_map(|p| self.0.get(p).copied())
    }
}

const GB: u64 = 1_000_000_000;

fn archive_job() -> Job {
    job(
        9,
        PathBuf::from("F:\\Archiv\\Two and a Half Men\\Season 01\\S01E01.mkv"),
    )
}

#[test]
fn arbeitsordner_wandert_auf_die_platte_mit_mehr_platz() {
    let disk = Free(HashMap::from([
        (PathBuf::from("C:\\"), 6 * GB),
        (PathBuf::from("F:\\"), 6000 * GB),
    ]));
    let root = choose_work_root(Path::new("C:\\AppData\\work"), &archive_job(), &disk);
    assert_eq!(root, PathBuf::from("F:\\Archiv").join(WORK_DIR_NAME));
}

#[test]
fn arbeitsordner_bleibt_wo_genug_platz_ist() {
    let disk = Free(HashMap::from([
        (PathBuf::from("C:\\"), 900 * GB),
        (PathBuf::from("F:\\"), 100 * GB),
    ]));
    let root = choose_work_root(Path::new("C:\\AppData\\work"), &archive_job(), &disk);
    assert_eq!(root, PathBuf::from("C:\\AppData\\work"));
}

#[test]
fn arbeitsordner_bleibt_wenn_platz_unbekannt() {
    let disk = Free(HashMap::new());
    let root = choose_work_root(Path::new("C:\\AppData\\work"), &archive_job(), &disk);
    assert_eq!(root, PathBuf::from("C:\\AppData\\work"));
}

#[test]
fn arbeitsordner_liegt_beim_extra_neben_der_serie() {
    let disk = Free(HashMap::from([
        (PathBuf::from("C:\\"), GB),
        (PathBuf::from("F:\\"), 6000 * GB),
    ]));
    let j = job(
        9,
        PathBuf::from("F:\\Archiv\\Film (2001)\\extras\\Making-of.mkv"),
    );
    let root = choose_work_root(Path::new("C:\\AppData\\work"), &j, &disk);
    assert_eq!(root, PathBuf::from("F:\\Archiv").join(WORK_DIR_NAME));
}

#[test]
fn entfernter_auftrag_raeumt_seine_eingelesenen_daten_weg() {
    let dir = common::scratch_dir("work-remove");
    let work = dir.join("work").join("job-4");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("item-0.mkv"), b"gigabytes").unwrap();
    let other = dir.join("work").join("job-5");
    std::fs::create_dir_all(&other).unwrap();
    let mut j = job(4, dir.join("Film.mkv"));
    j.staged = vec![Some(work.join("item-0.mkv"))];
    remove_job_work(&j);
    assert!(!work.exists(), "job-4 muss weg");
    assert!(other.exists(), "fremde Aufträge bleiben");
}

#[test]
fn verwaiste_arbeitsdaten_werden_beim_start_entfernt() {
    let dir = common::scratch_dir("work-orphans");
    for id in [1, 2, 3] {
        let d = dir.join(format!("job-{id}"));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("item-0.mkv"), b"x").unwrap();
    }
    std::fs::create_dir_all(dir.join("fremd")).unwrap();
    let removed = cleanup_work_root(&dir, &[2]);
    assert_eq!(removed, 2);
    assert!(!dir.join("job-1").exists());
    assert!(dir.join("job-2").exists(), "laufender Auftrag bleibt");
    assert!(!dir.join("job-3").exists());
    assert!(
        dir.join("fremd").exists(),
        "nur job-N-Ordner werden angefasst"
    );
}

#[test]
fn abgeschlossener_auftrag_raeumt_auch_einen_anderen_arbeitsordner_weg() {
    // Free space decides per run where the work folder is: after a restart
    // the staged files of the first run may sit elsewhere.
    let dir = common::scratch_dir("work-finish");
    let first = dir.join("a").join("job-6");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::write(first.join("item-0.mkv"), b"x").unwrap();
    let exec = FfmpegExecutor {
        runner: Box::new(FullDisk),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx264".into(),
        work_root: dir.join("b"),
        http: None,
    };
    let mut j = job(6, dir.join("nicht-da.mkv"));
    j.staged = vec![Some(first.join("item-0.mkv"))];
    exec.finish(&j);
    assert!(!first.exists());
}

#[test]
fn leerer_arbeitsordner_neben_dem_archiv_verschwindet_wieder() {
    let dir = common::scratch_dir("work-archive-empty");
    let work = dir.join(WORK_DIR_NAME).join("job-8");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("item-0.mkv"), b"x").unwrap();
    let mut j = job(8, dir.join("Film.mkv"));
    j.staged = vec![Some(work.join("item-0.mkv"))];
    remove_job_work(&j);
    assert!(!dir.join(WORK_DIR_NAME).exists());
}
