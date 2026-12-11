//! A DVD title FFmpeg's `dvdvideo` stops reading after seconds (exit code 0)
//! is read once more sector by sector – its cells through libdvdcss, without
//! libdvdnav's navigation – instead of failing the job. The copy is checked
//! against the title length again.

mod common;

use std::cell::Cell;
use std::path::{Path, PathBuf};

use plattenbau_core::export::{ExportError, ExportJob, run_whole_title, stage_command};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{FfmpegExecutor, Job, JobExecutor, JobItem, with_sector_fallback};
use plattenbau_core::source::{Title, TitleInput};

const TITLE_3_SECS: f64 = 1232.48;

struct EndsEarly(f64);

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
        on_line(&format!("out_time_us={}", (self.0 * 1e6) as u64));
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(0),
            ..Default::default()
        })
    }
}

fn dvd_title(path: PathBuf) -> Title {
    let mut t = Title::empty(3, TitleInput::DvdTitle { path, title: 3 });
    t.duration_secs = TITLE_3_SECS;
    t.structure_known = true;
    t
}

fn incomplete() -> Result<(), ExportError> {
    Err(ExportError::Incomplete {
        reached_secs: 4.0,
        total_secs: TITLE_3_SECS,
    })
}

fn to_string(e: ExportError) -> String {
    e.to_string()
}

#[test]
fn zu_kurz_gelesen_weicht_auf_die_sektorkopie_aus_und_protokolliert_das() {
    let title = dvd_title(PathBuf::from("E:\\"));
    let tried = Cell::new(false);
    let (_, notes) = with_sector_fallback(
        &title,
        true,
        &CancelToken::new(),
        incomplete(),
        to_string,
        || {
            tried.set(true);
            Ok(((), vec!["Titel 3 (sektorgenau): vollständig".into()]))
        },
    )
    .unwrap();
    assert!(tried.get());
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("Titel 3"), "{notes:?}");
    assert!(notes[0].contains("0:00:04"), "{notes:?}");
    assert!(notes[0].contains("sektorgenau"), "{notes:?}");
}

#[test]
fn reicht_auch_die_kopie_nicht_bleibt_es_beim_unvollstaendig_fehler() {
    let title = dvd_title(PathBuf::from("E:\\"));
    let err = with_sector_fallback(
        &title,
        true,
        &CancelToken::new(),
        incomplete(),
        to_string,
        || Err::<((), Vec<String>), _>("libdvdcss fehlt".to_string()),
    )
    .unwrap_err();
    assert!(err.contains("unvollständig"), "{err}");
    assert!(err.contains("libdvdcss fehlt"), "{err}");
}

#[test]
fn ohne_erlaubnis_oder_bei_anderem_fehler_kein_ausweichen() {
    let title = dvd_title(PathBuf::from("E:\\"));
    let never = || -> Result<((), Vec<String>), String> { panic!("kein Ausweichen erwartet") };
    let err = with_sector_fallback(
        &title,
        false,
        &CancelToken::new(),
        incomplete(),
        to_string,
        never,
    )
    .unwrap_err();
    assert!(err.contains("unvollständig"), "{err}");
    let err = with_sector_fallback(
        &title,
        true,
        &CancelToken::new(),
        Err(ExportError::Ffmpeg("kaputt".into())),
        to_string,
        never,
    )
    .unwrap_err();
    assert!(err.contains("kaputt"), "{err}");
    let ok = with_sector_fallback(&title, true, &CancelToken::new(), Ok(()), to_string, never);
    assert_eq!(ok.unwrap().1, Vec::<String>::new());
}

#[test]
fn ergebnis_der_kopie_wird_wieder_gegen_die_titellaenge_geprueft() {
    // The copy is a plain VOB (not `dvdvideo`), so the check is forced.
    let dir = common::scratch_dir("dvd-fallback-check");
    let mut t = dvd_title(PathBuf::from("E:\\"));
    t.input = TitleInput::RescuedVob {
        path: dir.join("item-0.vob"),
        ids: vec![],
    };
    let job = ExportJob {
        title: t,
        output: dir.join("item-0.mkv"),
        range: None,
    };
    let err = run_whole_title(
        &EndsEarly(4.0),
        Path::new("ffmpeg"),
        &job,
        Box::new(|_| {}),
        CancelToken::new(),
        stage_command,
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Incomplete { .. }), "{err:?}");
    assert!(!job.output.exists());
    run_whole_title(
        &EndsEarly(TITLE_3_SECS),
        Path::new("ffmpeg"),
        &job,
        Box::new(|_| {}),
        CancelToken::new(),
        stage_command,
    )
    .unwrap();
    assert!(job.output.is_file());
}

fn executor(dir: &Path) -> FfmpegExecutor {
    FfmpegExecutor {
        runner: Box::new(EndsEarly(4.0)),
        ffmpeg: dir.join("ffmpeg.exe"),
        encoder: "libx264".into(),
        work_root: dir.join("work"),
        http: None,
    }
}

fn drive_job(dir: &Path, profile: bool) -> Job {
    // A "drive" without IFO: the sector copy is tried and fails here.
    Job::new(
        3,
        "TWO_AND_A_HALF_MEN_S12_DISC_1".into(),
        true,
        vec![JobItem {
            title: dvd_title(dir.join("laufwerk")),
            range: None,
            output: dir.join("Archiv").join("S12E02.mkv"),
            episode: None,
        }],
        profile.then(Default::default),
        None,
    )
}

#[test]
fn einlesen_versucht_die_sektorkopie() {
    let dir = common::scratch_dir("dvd-fallback-read");
    let err = executor(&dir)
        .read_item(
            &drive_job(&dir, true),
            0,
            Box::new(|_| {}),
            &CancelToken::new(),
        )
        .unwrap_err();
    assert!(err.contains("unvollständig"), "{err}");
    assert!(err.contains("sektorgenau"), "Ausweichweg versucht: {err}");
}

#[test]
fn verlustfreies_archivieren_vom_laufwerk_versucht_die_sektorkopie() {
    let dir = common::scratch_dir("dvd-fallback-remux");
    let err = executor(&dir)
        .encode_item(
            &drive_job(&dir, false),
            0,
            None,
            Box::new(|_| {}),
            &CancelToken::new(),
        )
        .unwrap_err();
    assert!(err.contains("unvollständig"), "{err}");
    assert!(err.contains("sektorgenau"), "Ausweichweg versucht: {err}");
    assert!(!dir.join("Archiv").join("S12E02.mkv").exists());
}

#[test]
fn ohne_bekannte_zellstruktur_kein_ausweichen() {
    let dir = common::scratch_dir("dvd-fallback-nostructure");
    let mut job = drive_job(&dir, true);
    job.items[0].title.structure_known = false;
    let err = executor(&dir)
        .read_item(&job, 0, Box::new(|_| {}), &CancelToken::new())
        .unwrap_err();
    assert!(err.contains("unvollständig"), "{err}");
    assert!(!err.contains("sektorgenau"), "{err}");
}
