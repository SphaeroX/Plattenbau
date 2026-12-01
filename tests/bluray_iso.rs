//! Blu-ray images: the playlists come from the title listing FFmpeg prints
//! when it opens a disc without `-playlist` (libavformat `bluray.c`).

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};
use plattenbau_core::source::{
    BlurayProtectionReason, SourceError, TitleInput, analyze_source, parse_bluray_listing,
};

const MKV_JSON: &str = include_str!("fixtures/ffprobe/mkv_file.json");

/// Captured from the sidecar (FFmpeg 9.1) for a folder with two playlists.
const LISTING: &str = "\
../src/libbluray/disc/disc.c:437: error opening file BDMV\\index.bdmv
../src/libbluray/bluray.c:1061: Possible incomplete BluRay image detected. No menu support.
[bluray @ 000002820b918740] 2 usable playlists:
../src/libbluray/disc/disc.c:437: error opening file BDMV\\CLIPINF\\00001.clpi
[bluray @ 000002820b918740] playlist 00001.mpls (0:05:00)
[bluray @ 000002820b918740] playlist 00800.mpls (1:23:45)
[bluray @ 000002820b918740] selected 00800.mpls
";

fn iso(name: &str) -> PathBuf {
    common::write_iso_blob(name, &[b"BDMV"])
}

/// Answers the listing call with `listing` and every playlist probe with `probe`.
struct Image {
    listing: ProcessOutput,
    probe: ProcessOutput,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Image {
    fn new(listing_stderr: &str) -> Self {
        Self {
            listing: ProcessOutput {
                exit_code: Some(1),
                stderr: listing_stderr.into(),
                ..Default::default()
            },
            probe: ProcessOutput {
                exit_code: Some(0),
                stdout: MKV_JSON.into(),
                ..Default::default()
            },
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ProcessRunner for Image {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let args = spec.args_lossy();
        self.calls.lock().unwrap().push(args.clone());
        if args.iter().any(|a| a == "-playlist") {
            Ok(self.probe.clone())
        } else {
            Ok(self.listing.clone())
        }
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

fn analyze(
    runner: &dyn ProcessRunner,
    path: &Path,
) -> Result<plattenbau_core::source::SourceAnalysis, SourceError> {
    analyze_source(
        runner,
        Path::new("ffprobe"),
        path,
        &mut |_, _| {},
        &CancelToken::new(),
    )
}

#[test]
fn listing_is_parsed_from_the_ffmpeg_log() {
    assert_eq!(
        parse_bluray_listing(LISTING),
        vec![(1, 300.0), (800, 5025.0)]
    );
    assert_eq!(parse_bluray_listing("bluray:X: I/O error\n"), vec![]);
    // Broken lines are skipped, a playlist is listed once.
    let odd = "[bluray @ 1] playlist 00800.mpls (1:23:45)\n\
               [bluray @ 1] playlist 00800.mpls (1:23:45)\n\
               [bluray @ 1] playlist abc.mpls (x)\n\
               [bluray @ 1] playlist 00801.mpls (0:99)\n";
    assert_eq!(parse_bluray_listing(odd), vec![(800, 5025.0)]);
}

#[test]
fn image_titles_come_from_the_listing_and_are_probed() {
    let path = iso("bd-iso-titles");
    let runner = Image::new(LISTING);
    let a = analyze(&runner, &path).unwrap();

    assert_eq!(a.kind, "bluray");
    let numbers: Vec<u32> = a.titles.iter().map(|t| t.number).collect();
    assert_eq!(numbers, vec![1, 800]);
    assert_eq!(
        a.titles[1].input,
        TitleInput::BlurayTitle {
            path: path.clone(),
            playlist: 800
        }
    );
    assert!(a.titles[1].video.is_some(), "streams come from the probe");
    assert!(a.unreadable.is_empty());

    let calls = runner.calls.lock().unwrap();
    assert_eq!(calls.len(), 3, "one listing, two probes");
    assert!(!calls[0].iter().any(|a| a == "-playlist"));
    assert!(
        calls[0]
            .last()
            .unwrap()
            .starts_with(&format!("bluray:{}", path.display())),
        "{:?}",
        calls[0]
    );
    assert!(
        a.warnings.iter().any(|w| w.contains("drei Minuten")),
        "{:?}",
        a.warnings
    );
}

#[test]
fn an_encrypted_image_without_a_key_names_the_missing_key() {
    let runner =
        Image::new("[bluray @ 1] Your libaacs can't decrypt this media\nbluray:X.iso: I/O error\n");
    let err = analyze(&runner, &iso("bd-iso-nokey")).unwrap_err();
    assert!(
        matches!(
            err,
            SourceError::BlurayProtected {
                disc_id: None,
                reason: BlurayProtectionReason::MissingKey
            }
        ),
        "{err:?}"
    );
}

#[test]
fn an_image_without_libaacs_says_so() {
    let runner = Image::new(
        "[bluray @ 1] Media stream encrypted with AACS, install and configure libaacs\n",
    );
    let err = analyze(&runner, &iso("bd-iso-noaacs")).unwrap_err();
    assert!(
        matches!(
            err,
            SourceError::BlurayProtected {
                reason: BlurayProtectionReason::AacsUnavailable,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn an_unreadable_image_gives_a_plain_error() {
    let runner = Image::new("bluray:X.iso: Invalid data found when processing input\n");
    let err = analyze(&runner, &iso("bd-iso-broken")).unwrap_err();
    let text = err.to_string();
    assert!(matches!(err, SourceError::BlurayImage(_)), "{err:?}");
    assert!(text.contains("Abbild"), "{text}");
    assert!(text.contains("Invalid data"), "{text}");
}

#[test]
fn playlists_that_cannot_be_read_are_listed_as_unreadable() {
    let mut runner = Image::new(LISTING);
    runner.probe = ProcessOutput {
        exit_code: Some(1),
        stderr: "bluray:X.iso: Input/output error".into(),
        ..Default::default()
    };
    let err = analyze(&runner, &iso("bd-iso-all-broken")).unwrap_err();
    assert!(
        matches!(err, SourceError::BlurayProtected { .. }),
        "no title readable: {err:?}"
    );
}
