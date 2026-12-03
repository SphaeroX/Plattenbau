//! Task_41: titles marked for rescue during the analysis are always copied
//! sector by sector in the queue; the copy is probed again for its streams.

use std::path::{Path, PathBuf};

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::queue::{Job, JobItem, needs_sector_copy};
use plattenbau_core::source::{Title, TitleFlag, TitleInput, reprobe_rescued};

const VOB_JSON: &str = include_str!("fixtures/ffprobe/dvd_title.json");

fn pending(n: u32) -> Title {
    let mut t = Title::empty(
        n,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:/"),
            title: n,
        },
    );
    t.duration_secs = 1320.0;
    t.rescue = Some("Lesefehler".into());
    t
}

fn job(title: Title) -> Job {
    Job::new(
        1,
        "Disc".into(),
        true,
        vec![JobItem {
            title,
            range: None,
            output: PathBuf::from("F:/A/Folge.mkv"),
            episode: None,
        }],
        None,
        None,
    )
}

#[test]
fn markierter_titel_braucht_immer_die_sektorkopie() {
    let j = job(pending(2));
    assert!(needs_sector_copy(&j, &j.items[0].title));
    let mut normal = pending(3);
    normal.rescue = None;
    let mut j = job(normal);
    assert!(!needs_sector_copy(&j, &j.items[0].title));
    j.rescue_sectors = true;
    assert!(needs_sector_copy(&j, &j.items[0].title));
}

struct Fake(std::sync::Mutex<Vec<Vec<String>>>);

impl ProcessRunner for Fake {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        self.0.lock().unwrap().push(spec.args_lossy());
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: VOB_JSON.into(),
            ..Default::default()
        })
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        _: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

#[test]
fn gerettete_vob_liefert_spuren_und_stream_ids() {
    let mut t = pending(2);
    t.flags = vec![TitleFlag::Short];
    t.selected = false;
    let vob = PathBuf::from("W:/work/item-0.vob");
    let fake = Fake(Default::default());
    let r = reprobe_rescued(&fake, Path::new("ffprobe"), &t, &vob).unwrap();
    let args = fake.0.lock().unwrap()[0].clone();
    assert!(
        args.contains(&"mpeg".to_string()),
        "als MPEG-PS gelesen: {args:?}"
    );
    assert_eq!(args.last().unwrap(), "W:/work/item-0.vob");
    assert_eq!(r.number, 2);
    assert_eq!(r.audio.len(), 2);
    assert_eq!(r.subtitles.len(), 2);
    assert!(r.video.is_some());
    assert_eq!(r.flags, vec![TitleFlag::Short], "Flags bleiben");
    assert!(!r.selected, "Auswahl bleibt");
    assert!(r.rescue.is_none());
    match &r.input {
        TitleInput::RescuedVob { path, ids } => {
            assert_eq!(path, &vob);
            assert_eq!(ids[0], (0, 0x1e0));
            assert_eq!(ids.len(), 5);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn ffprobe_liegt_neben_ffmpeg() {
    use plattenbau_core::ffmpeg::ffprobe_beside;
    assert_eq!(
        ffprobe_beside(Path::new("C:/App/ffmpeg-x86_64-pc-windows-msvc.exe")),
        PathBuf::from("C:/App/ffprobe-x86_64-pc-windows-msvc.exe")
    );
    assert_eq!(
        ffprobe_beside(Path::new("/usr/bin/ffmpeg")),
        PathBuf::from("/usr/bin/ffprobe")
    );
}

#[test]
fn markierter_titel_wird_auch_beim_umwandeln_ohne_staging_kopiert() {
    use plattenbau_core::queue::copies_while_encoding;
    let mut j = job(pending(2));
    assert!(copies_while_encoding(&j, &j.items[0].title, false));
    j.profile = Some(Default::default());
    assert!(
        copies_while_encoding(&j, &j.items[0].title, false),
        "Profil ohne Staging: trotzdem erst kopieren"
    );
    assert!(
        !copies_while_encoding(&j, &j.items[0].title, true),
        "schon gestaged"
    );
    let mut normal = pending(3);
    normal.rescue = None;
    let mut j = job(normal);
    j.rescue_sectors = true;
    assert!(copies_while_encoding(&j, &j.items[0].title, false));
    j.profile = Some(Default::default());
    assert!(
        !copies_while_encoding(&j, &j.items[0].title, false),
        "wie bisher"
    );
}

#[test]
fn bd_kopie_ohne_neues_auslesen_wird_verlustfrei_mit_allen_spuren_gesichert() {
    use plattenbau_core::queue::after_reprobe;
    use plattenbau_core::source::SourceError;
    let mut copy = pending(801);
    copy.input = TitleInput::BlurayTitle {
        path: PathBuf::from("W:/work/item-0.bd"),
        playlist: 801,
    };
    copy.tracks = Some(Default::default());
    let failed = || {
        Err(SourceError::Probe {
            title: 801,
            message: "kaputt".into(),
        })
    };
    let t = after_reprobe(copy.clone(), failed(), true).unwrap();
    assert!(
        t.tracks.is_none(),
        "keine Spurenauswahl: alle Spuren mappen"
    );
    assert!(t.rescue.is_none());
    let err = after_reprobe(copy.clone(), failed(), false).unwrap_err();
    assert!(err.contains("Titel 801") && err.contains("kaputt"), "{err}");
    // A rescued DVD VOB without streams cannot be mapped: always an error.
    let mut vob = copy.clone();
    vob.input = TitleInput::RescuedVob {
        path: PathBuf::from("W:/item-0.vob"),
        ids: vec![],
    };
    assert!(after_reprobe(vob, failed(), true).is_err());
    let mut ok = copy.clone();
    ok.audio = vec![];
    assert_eq!(after_reprobe(copy, Ok(ok.clone()), false).unwrap(), ok);
}
