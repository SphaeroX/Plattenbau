//! Task_34: "Sektorgenau retten" – the queue first copies the title sector by
//! sector into the work folder, then runs the usual pipeline on that copy.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use plattenbau_core::archive::cleanup_parts;
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{FfmpegExecutor, Job, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{BlurayTitleInfo, Title, TitleInput};

/// FFmpeg stand-in: records the arguments, writes the output, succeeds.
struct Recorder(Arc<Mutex<Vec<Vec<String>>>>);

impl ProcessRunner for Recorder {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        std::fs::write(a.last().unwrap(), b"x").unwrap();
        on_line("progress=end");
        self.0.lock().unwrap().push(a);
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn disc(dir: &Path) -> PathBuf {
    let d = dir.join("disc");
    std::fs::create_dir_all(d.join("BDMV/STREAM")).unwrap();
    std::fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    std::fs::write(d.join("BDMV/index.bdmv"), b"INDX0200").unwrap();
    std::fs::write(d.join("BDMV/PLAYLIST/00800.mpls"), b"MPLS0200").unwrap();
    std::fs::write(d.join("BDMV/STREAM/00001.m2ts"), vec![3u8; 4 * 6144]).unwrap();
    d
}

fn job(dir: &Path, profile: bool) -> Job {
    let mut t = Title::empty(
        1,
        TitleInput::BlurayTitle {
            path: disc(dir),
            playlist: 800,
        },
    );
    t.duration_secs = 100.0;
    t.bluray = Some(BlurayTitleInfo {
        playlist: 800,
        angles: 1,
        playitems: 1,
        clips: vec!["00001".into()],
        obfuscated: false,
        segments: vec![],
    });
    let mut j = Job::new(
        3,
        "Film".into(),
        true,
        vec![JobItem {
            title: t,
            range: None,
            output: dir.join("Archiv").join("Film.mkv"),
            episode: None,
        }],
        if profile {
            Some(Default::default())
        } else {
            None
        },
        None,
    );
    j.rescue = true;
    j.rescue_sectors = true;
    j
}

fn setup(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("plattenbau-queue-sectors-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(j: Job, dir: &Path) -> (Job, Vec<Vec<String>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let exec = FfmpegExecutor {
        runner: Box::new(Recorder(calls.clone())),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx264".into(),
        work_root: dir.join("work"),
        http: None,
    };
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![j],
        paused: false,
    })));
    run_until_idle(q, &exec, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    let calls = calls.lock().unwrap().clone();
    (j, calls)
}

#[test]
fn blu_ray_wird_ueber_die_kopie_exportiert_und_die_kopie_danach_entfernt() {
    let dir = setup("remux");
    let (j, calls) = run(job(&dir, false), &dir);
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.error);
    let copy = dir.join("work").join("job-3").join("item-0.bd");
    assert!(
        calls[0]
            .iter()
            .any(|a| a == &format!("bluray:{}", copy.display())),
        "{:?}",
        calls[0]
    );
    assert!(dir.join("Archiv/Film.mkv").is_file());
    assert!(
        j.warnings.iter().any(|w| w.contains("Titel 1")
            && w.contains("sektorgenau")
            && w.contains("Alle 4 Sektoren")),
        "{:?}",
        j.warnings
    );
    assert!(
        !dir.join("work/job-3/item-0.bd").exists(),
        "Rettungskopie wird nach dem Export entfernt"
    );
}

#[test]
fn einlesen_vor_dem_kodieren_nutzt_ebenfalls_die_kopie() {
    let dir = setup("stage");
    let (j, _) = run(job(&dir, true), &dir);
    assert_eq!(j.read_next, 1, "{:?}", j.error);
    assert!(
        j.warnings.iter().any(|w| w.contains("sektorgenau")),
        "{:?}",
        j.warnings
    );
}

#[test]
fn titel_ohne_clipliste_meldet_einen_fehler() {
    let dir = setup("noclips");
    let mut j = job(&dir, false);
    j.items[0].title.bluray = None;
    let (j, _) = run(j, &dir);
    assert_eq!(j.status, JobStatus::Failed);
    assert!(j.error.unwrap_or_default().contains("Clip"));
}

#[test]
fn retry_sektorgenau_setzt_beide_schalter() {
    let dir = setup("retry");
    let mut j = job(&dir, false);
    j.rescue = false;
    j.rescue_sectors = false;
    j.status = JobStatus::Failed;
    j.rescuable = true;
    let mut q = Queue {
        jobs: vec![j],
        paused: false,
    };
    assert!(q.retry_rescue_sectors(3));
    let j = &q.jobs[0];
    assert!(j.rescue && j.rescue_sectors && !j.rescuable);
    assert_eq!(j.status, JobStatus::Waiting);
    assert!(!q.retry_rescue_sectors(99));
}

#[test]
fn alte_warteschlange_ohne_schalter_laedt() {
    let dir = setup("serde");
    let mut v = serde_json::to_value(job(&dir, false)).unwrap();
    v.as_object_mut().unwrap().remove("rescueSectors");
    let j: Job = serde_json::from_value(v).unwrap();
    assert!(!j.rescue_sectors);
}

#[test]
fn aufraeumen_laesst_rettungsabbilder_liegen() {
    let dir = setup("cleanup");
    let work = dir.join("job-3");
    std::fs::create_dir_all(work.join("item-1.bd/BDMV/STREAM")).unwrap();
    std::fs::write(work.join("item-0.vob"), b"x").unwrap();
    std::fs::write(work.join("item-0.vob.map.json"), b"{}").unwrap();
    std::fs::write(work.join("item-1.bd/BDMV/STREAM/00001.m2ts"), b"x").unwrap();
    std::fs::write(
        work.join("item-1.bd/BDMV/STREAM/00001.m2ts.map.json"),
        b"{}",
    )
    .unwrap();
    std::fs::write(work.join("alt.mkv.part"), b"x").unwrap();
    assert_eq!(cleanup_parts(&dir), 1);
    assert!(work.join("item-0.vob").is_file());
    assert!(work.join("item-0.vob.map.json").is_file());
    assert!(
        work.join("item-1.bd/BDMV/STREAM/00001.m2ts.map.json")
            .is_file()
    );
}
