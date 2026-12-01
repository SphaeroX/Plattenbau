//! FFmpeg reads a Blu-ray through the `bluray:` protocol as a bare transport
//! stream: no chapters and no language tags. Both live in the playlist, so the
//! analysis has to carry them over (languages by PID).

mod common;

use std::path::{Path, PathBuf};

use common::{MplsItem, MplsMark, mpls_bytes};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{SourceAnalysis, analyze_source};

/// What ffprobe reports for a playlist read through `bluray:`.
const TS_JSON: &str = r#"{
  "streams": [
    { "index": 0, "codec_name": "h264", "codec_type": "video", "id": "0x1011",
      "width": 1920, "height": 1080, "r_frame_rate": "24000/1001" },
    { "index": 1, "codec_name": "ac3", "codec_type": "audio", "id": "0x1100", "channels": 6 },
    { "index": 2, "codec_name": "dts", "codec_type": "audio", "id": "0x1101", "channels": 6 },
    { "index": 3, "codec_name": "truehd", "codec_type": "audio", "id": "0x1102", "channels": 8,
      "tags": { "language": "ita" } },
    { "index": 4, "codec_name": "hdmv_pgs_subtitle", "codec_type": "subtitle", "id": "0x1200" },
    { "index": 5, "codec_name": "hdmv_pgs_subtitle", "codec_type": "subtitle", "id": "0x1299" }
  ],
  "format": { "format_name": "mpegts", "duration": "5031.4" },
  "chapters": []
}"#;

struct Ffprobe;

impl ProcessRunner for Ffprobe {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: TS_JSON.into(),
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

fn disc(name: &str) -> PathBuf {
    let offset = 600 * 45_000;
    let mut item = MplsItem::new("00001", offset, offset + 5025 * 45_000);
    item.streams = vec![
        (0x1B, 0x1011, String::new()),
        (0x81, 0x1100, "deu".into()),
        (0x82, 0x1101, "eng".into()),
        (0x83, 0x1102, "fra".into()),
        (0x90, 0x1200, "deu".into()),
    ];
    let marks: Vec<MplsMark> = [0u32, 600, 1200]
        .iter()
        .map(|s| MplsMark {
            kind: 1,
            playitem: 0,
            ticks: offset + s * 45_000,
        })
        .collect();
    common::fake_bluray_with_playlists(name, &[("00800.mpls", mpls_bytes(&[item], &marks))])
}

fn analyze(root: &Path) -> SourceAnalysis {
    analyze_source(
        &Ffprobe,
        Path::new("ffprobe"),
        root,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
}

#[test]
fn chapters_of_the_playlist_survive_the_probe() {
    let a = analyze(&disc("bd-facts-chapters"));
    let t = &a.titles[0];
    let starts: Vec<f64> = t.chapters.iter().map(|c| c.start_secs).collect();
    assert_eq!(starts, vec![0.0, 600.0, 1200.0]);
    assert_eq!(t.chapters[2].end_secs, 5025.0);
}

#[test]
fn languages_come_from_the_playlist_by_pid() {
    let a = analyze(&disc("bd-facts-langs"));
    let t = &a.titles[0];
    let audio: Vec<&str> = t.audio.iter().map(|a| a.lang.as_str()).collect();
    assert_eq!(
        audio,
        vec!["ger", "eng", "ita"],
        "Matroska codes; a tag reported by ffprobe is kept"
    );
    let subs: Vec<&str> = t.subtitles.iter().map(|s| s.lang.as_str()).collect();
    assert_eq!(subs, vec!["ger", "und"], "unknown PID stays undetermined");
    assert_eq!(
        t.audio[0].codec, "ac3",
        "stream facts stay those of the probe"
    );
}
