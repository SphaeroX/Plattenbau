//! Cross-check with the real libbluray inside the FFmpeg sidecar: the playlist
//! fixtures of these tests must be files libbluray itself accepts, and the
//! title listing FFmpeg prints for a disc must be what the ISO analysis parses.
//!
//! Needs the sidecar (`scripts/fetch-ffmpeg.ps1`), like the other tests that
//! run the real FFmpeg.

mod common;

use plattenbau_core::bluray::mpls::parse_mpls;
use plattenbau_core::process::{CommandSpec, ProcessRunner, SystemRunner};
use plattenbau_core::source::parse_bluray_listing;

#[test]
fn libbluray_reads_the_playlist_fixtures_like_our_parser() {
    let d = common::scratch_dir("libbluray-listing");
    std::fs::create_dir_all(d.join("BDMV/PLAYLIST")).unwrap();
    let long = common::mpls_blob(5025, &[0, 600, 1200]);
    let short = common::mpls_blob(300, &[]);
    std::fs::write(d.join("BDMV/PLAYLIST/00800.mpls"), &long).unwrap();
    std::fs::write(d.join("BDMV/PLAYLIST/00001.mpls"), &short).unwrap();

    let ffprobe = common::ffmpeg_paths().ffprobe;
    let mut url = std::ffi::OsString::from("bluray:");
    url.push(&d);
    let out = SystemRunner
        .run(
            &CommandSpec::new(&ffprobe)
                .args(["-hide_banner", "-v", "info"])
                .arg(url),
        )
        .unwrap();

    // Without stream files the open fails in the end; the listing is printed before.
    let listed = parse_bluray_listing(&out.stderr);
    assert_eq!(listed, vec![(1, 300.0), (800, 5025.0)], "{}", out.stderr);
    assert_eq!(parse_mpls(&short).unwrap().duration_secs(), 300.0);
    assert_eq!(parse_mpls(&long).unwrap().duration_secs(), 5025.0);
}
