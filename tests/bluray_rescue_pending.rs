//! Task_41: a Blu-ray playlist that fails with a read error (scratches) but
//! whose MPLS and clip files are there is kept as a title to rescue; key or
//! AACS failures stay unreadable (a copy would stay encrypted).

mod common;

use std::path::Path;

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{SourceError, analyze_source};

const READ_ERROR: &str = "[bluray @ 1] read error at sector 4711\nbluray:X: Input/output error\n";
const AACS: &str = "[bluray @ 1] Your libaacs can't decrypt this media\nbluray:X: I/O error\n";

/// Playlist → stderr of a failure; others succeed with 300 s and two streams.
struct Probe(Vec<(u32, &'static str)>);

impl ProcessRunner for Probe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        let playlist: u32 = args
            .windows(2)
            .find(|w| w[0] == "-playlist")
            .and_then(|w| w[1].parse().ok())
            .unwrap_or(0);
        if let Some((_, err)) = self.0.iter().find(|(n, _)| *n == playlist) {
            return Ok(ProcessOutput {
                exit_code: Some(1),
                stderr: (*err).into(),
                ..Default::default()
            });
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: serde_json::json!({
                "streams": [
                    {"index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080, "id": "0x1011"},
                    {"index": 1, "codec_type": "audio", "codec_name": "ac3", "channels": 6, "id": "0x1100"}
                ],
                "format": {"duration": "300.0"},
                "chapters": []
            })
            .to_string(),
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

fn disc(name: &str, with_clip: bool) -> std::path::PathBuf {
    let d = common::fake_bluray_with_playlists(
        name,
        &[
            ("00800.mpls", common::mpls_blob(300, &[])),
            ("00801.mpls", common::mpls_blob(1300, &[])),
        ],
    );
    if with_clip {
        std::fs::create_dir_all(d.join("BDMV/STREAM")).unwrap();
        std::fs::write(d.join("BDMV/STREAM/00001.m2ts"), b"x").unwrap();
    }
    d
}

fn analyze(p: &Probe, d: &Path) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    analyze_source(
        p,
        Path::new("ffprobe"),
        d,
        &mut |_, _| {},
        &CancelToken::new(),
    )
}

#[test]
fn lesefehler_playlist_wird_zur_rettung_vorgemerkt() {
    let d = disc("bd-rescue-read", true);
    let a = analyze(&Probe(vec![(801, READ_ERROR)]), &d).unwrap();
    assert!(a.unreadable.is_empty(), "{:?}", a.unreadable);
    let t = a
        .titles
        .iter()
        .find(|t| t.number == 801)
        .expect("801 bleibt");
    assert!(t.rescue.as_deref().unwrap().contains("Sektor für Sektor"));
    assert_eq!(t.duration_secs, 1300.0, "Dauer aus der MPLS");
    assert!(
        t.audio.is_empty() && t.subtitles.is_empty(),
        "MPLS-Spuren nicht übernehmen"
    );
    assert_eq!(t.bluray.as_ref().unwrap().clips, vec!["00001".to_string()]);
    assert!(
        a.titles
            .iter()
            .find(|t| t.number == 800)
            .unwrap()
            .rescue
            .is_none()
    );
}

#[test]
fn aacs_fehler_bleibt_unlesbar() {
    let d = disc("bd-rescue-aacs", true);
    let a = analyze(&Probe(vec![(801, AACS)]), &d).unwrap();
    assert_eq!(
        a.unreadable.iter().map(|u| u.number).collect::<Vec<_>>(),
        vec![801]
    );
    assert!(a.titles.iter().all(|t| t.rescue.is_none()));
}

#[test]
fn ohne_clipdatei_bleibt_unlesbar() {
    let d = disc("bd-rescue-noclip", false);
    let a = analyze(&Probe(vec![(801, READ_ERROR)]), &d).unwrap();
    assert_eq!(
        a.unreadable.iter().map(|u| u.number).collect::<Vec<_>>(),
        vec![801]
    );
}

#[test]
fn alle_playlists_mit_lesefehler_bleiben_ein_fehler() {
    let d = disc("bd-rescue-all", true);
    assert!(analyze(&Probe(vec![(800, READ_ERROR), (801, READ_ERROR)]), &d).is_err());
}

#[test]
fn gerettete_playlist_wird_neu_ausgelesen() {
    use plattenbau_core::source::{TitleFlag, TitleInput, reprobe_bluray_title};
    let d = disc("bd-rescue-reprobe", true);
    let a = analyze(&Probe(vec![(801, READ_ERROR)]), &d).unwrap();
    let mut t = a.titles.into_iter().find(|t| t.number == 801).unwrap();
    t.flags = vec![TitleFlag::Short];
    t.selected = false;
    // The copy is a Blu-ray tree of its own (rescue::bluray copies BDMV).
    let copy = common::fake_bluray_with_playlists(
        "bd-rescue-reprobe-copy",
        &[("00801.mpls", common::mpls_blob(1300, &[]))],
    );
    t.input = TitleInput::BlurayTitle {
        path: copy.clone(),
        playlist: 801,
    };
    let r = reprobe_bluray_title(&Probe(vec![]), Path::new("ffprobe"), &t).unwrap();
    assert_eq!(r.number, 801);
    assert_eq!(r.audio.len(), 1);
    assert!(r.video.is_some());
    assert!(r.rescue.is_none());
    assert_eq!(r.flags, vec![TitleFlag::Short]);
    assert!(!r.selected);
    assert!(matches!(&r.input, TitleInput::BlurayTitle { path, playlist: 801 } if *path == copy));
    // Still unreadable after the copy: a clear error.
    assert!(
        reprobe_bluray_title(&Probe(vec![(801, READ_ERROR)]), Path::new("ffprobe"), &t).is_err()
    );
}
