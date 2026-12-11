//! Two and a Half Men S12 Disc 1 (0.6.7): titles 3–9 start with a 0.48 s
//! cell of their own and FFmpeg's `dvdvideo` stopped reading them after a few
//! seconds – exit code 0, no error on stderr. The queue booked the nearly
//! empty work file as "eingelesen", and the encode failed later with
//! "Error opening input files: End of file". A read that ends far before the
//! title's length must fail right there, and nothing may be kept.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::export::{ExportError, ExportJob, run_export, run_stage};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{FfmpegExecutor, Job, JobItem, JobStatus, Queue, run_until_idle};
use plattenbau_core::source::{Title, TitleInput};

/// Title 3 of the disc: 1232.48 s according to the analysis.
const TITLE_3_SECS: f64 = 1232.48;

/// FFmpeg stand-in: writes its output, reports progress up to `reached`
/// seconds (or none at all) and ends with exit code 0 and an empty stderr.
struct EndsEarly {
    reached: Option<f64>,
}

impl ProcessRunner for EndsEarly {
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
        if let Some(r) = self.reached {
            on_line(&format!("out_time_us={}", (r * 1e6) as u64));
            on_line("progress=continue");
            on_line("progress=end");
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn title(duration: f64) -> Title {
    let mut t = Title::empty(
        3,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 3,
        },
    );
    t.duration_secs = duration;
    t
}

fn export_job(name: &str) -> ExportJob {
    let dir = common::scratch_dir(&format!("dvd-short-{name}"));
    ExportJob {
        title: title(TITLE_3_SECS),
        output: dir.join("item-1.mkv"),
        range: None,
    }
}

fn stage(fake: &EndsEarly, j: &ExportJob) -> Result<(), ExportError> {
    run_stage(
        fake,
        Path::new("ffmpeg"),
        j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
}

#[test]
fn einlesen_das_nach_sekunden_endet_ist_ein_fehler() {
    let j = export_job("stage");
    let err = stage(&EndsEarly { reached: Some(4.0) }, &j).unwrap_err();
    match &err {
        ExportError::Incomplete {
            reached_secs,
            total_secs,
        } => {
            assert!((reached_secs - 4.0).abs() < 0.01);
            assert!((total_secs - TITLE_3_SECS).abs() < 0.01);
        }
        other => panic!("Incomplete erwartet, war {other:?}"),
    }
    assert!(
        !j.output.exists(),
        "unvollständige Datei darf nicht bleiben"
    );
    assert!(!plattenbau_core::archive::part_path(&j.output).exists());
}

#[test]
fn ohne_jede_zeitangabe_zaehlt_null_sekunden() {
    // FFmpeg reports `out_time_us=N/A` when nothing was written.
    struct NothingRead;
    impl ProcessRunner for NothingRead {
        fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
            unreachable!()
        }
        fn spawn(
            &self,
            spec: &CommandSpec,
            mut on_line: LineSink,
            _: CancelToken,
        ) -> Result<ProcessOutput, ProcessError> {
            std::fs::write(spec.args_lossy().last().unwrap(), b"").unwrap();
            on_line("out_time_us=N/A");
            on_line("progress=end");
            Ok(ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            })
        }
    }
    let j = export_job("na");
    let err = run_stage(
        &NothingRead,
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Incomplete { .. }), "{err:?}");
}

#[test]
fn verlustfreies_archivieren_schreibt_keine_kurze_datei() {
    let j = export_job("remux");
    let err = run_export(
        &EndsEarly {
            reached: Some(0.48),
        },
        Path::new("ffmpeg"),
        &j,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Incomplete { .. }), "{err:?}");
    assert!(!j.output.exists(), "keine abgeschnittene Episode im Archiv");
}

#[test]
fn vollstaendiges_einlesen_bleibt_erfolgreich() {
    // Titles 11–17 (same episodes without the short cell) read completely;
    // the analysis length and FFmpeg's end differ by fractions of a second.
    let j = export_job("full");
    stage(
        &EndsEarly {
            reached: Some(1231.9),
        },
        &j,
    )
    .unwrap();
    assert!(j.output.is_file());
}

#[test]
fn kleine_abweichung_vom_titelende_ist_kein_fehler() {
    let j = export_job("tolerance");
    stage(
        &EndsEarly {
            reached: Some(TITLE_3_SECS * 0.95),
        },
        &j,
    )
    .unwrap();
    assert!(j.output.is_file());
}

#[test]
fn meldung_ist_verstaendlich() {
    let text = ExportError::Incomplete {
        reached_secs: 4.0,
        total_secs: TITLE_3_SECS,
    }
    .to_string();
    assert!(text.contains("0:00:04"), "{text}");
    assert!(text.contains("0:20:32"), "{text}");
    assert!(text.contains("unvollständig"), "{text}");
    assert!(text.contains("verworfen"), "{text}");
}

#[test]
fn auftrag_bucht_den_titel_nicht_als_eingelesen() {
    let dir = common::scratch_dir("dvd-short-queue");
    let job = Job::new(
        3,
        "TWO_AND_A_HALF_MEN_S12_DISC_1".into(),
        true,
        vec![JobItem {
            title: title(TITLE_3_SECS),
            range: None,
            output: dir.join("Archiv").join("S12E02.mkv"),
            episode: None,
        }],
        Some(Default::default()),
        None,
    );
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job],
        paused: false,
    })));
    let exec = FfmpegExecutor {
        runner: Box::new(EndsEarly { reached: Some(4.0) }),
        ffmpeg: PathBuf::from("ffmpeg"),
        encoder: "libx264".into(),
        work_root: dir.join("work"),
        http: None,
    };
    run_until_idle(q, &exec, 1);
    let j = q.lock().unwrap().jobs[0].clone();
    assert_eq!(j.status, JobStatus::Failed);
    assert_eq!(
        j.read_next, 0,
        "Titel muss beim Erneut wieder gelesen werden"
    );
    assert!(j.staged[0].is_none());
    assert!(
        j.error.as_deref().unwrap_or("").contains("unvollständig"),
        "{:?}",
        j.error
    );
    assert!(
        !j.log.iter().any(|l| l.contains("zwischengespeichert")),
        "{:?}",
        j.log
    );
    assert!(!dir.join("work").join("job-3").join("item-0.mkv").exists());
}

#[test]
fn kodieren_direkt_vom_dvd_ordner_schreibt_keine_kurze_datei() {
    // A DVD folder or ISO (not a drive) with a profile is encoded without
    // staging; the same early end would put a stub into the archive.
    let j = export_job("encode");
    let err = plattenbau_core::encode::run_encode(
        &EndsEarly { reached: Some(4.0) },
        Path::new("ffmpeg"),
        &j,
        &Default::default(),
        "libx265",
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Incomplete { .. }), "{err:?}");
    assert!(!j.output.exists());
}
