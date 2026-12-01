//! Shared helpers for integration tests: FFmpeg location and synthetic test media.
//!
//! Generated media lands in `tests/fixtures/generated/` (git-ignored) and is reused
//! between runs. Requires the FFmpeg sidecar (`scripts/fetch-ffmpeg.ps1`).
#![allow(dead_code)]

pub mod http;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::ffmpeg::{FfmpegPaths, LocateConfig, locate};
use plattenbau_core::process::{CommandSpec, ProcessOutput, ProcessRunner, SystemRunner};

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn generated_dir() -> PathBuf {
    let d = repo_root().join("tests/fixtures/generated");
    fs::create_dir_all(&d).unwrap();
    d
}

/// Fresh, empty scratch directory for one test.
pub fn scratch_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("plattenbau-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

pub fn ffmpeg_paths() -> FfmpegPaths {
    locate(&LocateConfig {
        configured_dir: Some(repo_root().join("src-tauri/binaries")),
        env_dir: std::env::var_os("PLATTENBAU_FFMPEG_DIR").map(PathBuf::from),
        exe_dir: None,
    })
    .expect("FFmpeg-Sidecar fehlt: scripts/fetch-ffmpeg.ps1 ausführen")
}

/// Description of a synthetic test video.
#[derive(Debug, Clone)]
pub struct VideoSpec {
    pub duration_secs: u32,
    pub width: u32,
    pub height: u32,
    /// One audio track per entry, ISO 639-2 code (e.g. "ger", "eng").
    pub audio_langs: Vec<&'static str>,
    /// One SRT subtitle track per entry.
    pub sub_langs: Vec<&'static str>,
    /// Number of equally long chapters (0 = none).
    pub chapters: u32,
    /// Encode interlaced (tff) like PAL DVDs.
    pub interlaced: bool,
    /// Flag as anamorphic 16:9 (like PAL widescreen DVDs).
    pub anamorphic: bool,
    /// Output container/codec: "mkv" (H.264) or "mpg" (MPEG-2 program stream).
    pub container: &'static str,
}

impl Default for VideoSpec {
    fn default() -> Self {
        Self {
            duration_secs: 6,
            width: 320,
            height: 240,
            audio_langs: vec!["ger", "eng"],
            sub_langs: vec![],
            chapters: 3,
            interlaced: false,
            anamorphic: false,
            container: "mkv",
        }
    }
}

impl VideoSpec {
    /// Stable file name so identical specs are generated only once.
    pub fn file_name(&self) -> String {
        format!(
            "g12_v{}s_{}x{}_a{}_s{}_c{}{}.{}",
            self.duration_secs,
            self.width,
            self.height,
            self.audio_langs.join("-"),
            self.sub_langs.join("-"),
            self.chapters,
            if self.interlaced { "_i" } else { "" }.to_string()
                + if self.anamorphic { "_ana" } else { "" },
            self.container
        )
    }
}

fn ffmetadata(spec: &VideoSpec) -> String {
    let mut s = String::from(";FFMETADATA1\n");
    if spec.chapters > 0 {
        let len_ms = spec.duration_secs as u64 * 1000 / spec.chapters as u64;
        for i in 0..spec.chapters as u64 {
            s.push_str(&format!(
                "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle=Kapitel {}\n",
                i * len_ms,
                (i + 1) * len_ms,
                i + 1
            ));
        }
    }
    s
}

fn srt(duration: u32) -> String {
    format!(
        "1\n00:00:00,500 --> 00:00:0{},000\nUntertitel\n",
        duration.clamp(1, 9)
    )
}

/// Pure: builds the FFmpeg command for `spec`. `meta` and `subs` are paths of helper files.
pub fn video_args(
    ffmpeg: &Path,
    spec: &VideoSpec,
    meta: &Path,
    subs: &[PathBuf],
    out: &Path,
) -> CommandSpec {
    let d = spec.duration_secs.to_string();
    let mut c = CommandSpec::new(ffmpeg).args(["-hide_banner", "-loglevel", "error", "-y"]);
    c = c.args([
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!(
            "testsrc2=size={}x{}:rate=25:duration={d}",
            spec.width, spec.height
        ),
    ]);
    for (i, _) in spec.audio_langs.iter().enumerate() {
        c = c.args([
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!("sine=frequency={}:duration={d}", 440 + 110 * i),
        ]);
    }
    c = c.args(["-i".into(), meta.as_os_str().to_owned()]);
    for s in subs {
        c = c.args(["-i".into(), s.as_os_str().to_owned()]);
    }
    let meta_idx = 1 + spec.audio_langs.len();
    c = c.args(["-map", "0:v"]);
    for i in 0..spec.audio_langs.len() {
        c = c.args(["-map".to_string(), format!("{}:a", i + 1)]);
    }
    for i in 0..subs.len() {
        c = c.args(["-map".to_string(), format!("{}:s", meta_idx + 1 + i)]);
    }
    c = c.args(["-map_metadata".to_string(), meta_idx.to_string()]);
    c = c.args(["-map_chapters".to_string(), meta_idx.to_string()]);
    // DVD-like GOP (keyframe every ~0.5 s) so stream-copy cuts are accurate.
    c = c.args(["-g", "12"]);
    if spec.container == "mpg" {
        c = c.args([
            "-c:v",
            "mpeg2video",
            "-b:v",
            "1500k",
            "-c:a",
            "mp2",
            "-b:a",
            "128k",
        ]);
    } else {
        c = c.args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
        ]);
        if !subs.is_empty() {
            c = c.args(["-c:s", "srt"]);
        }
    }
    if spec.anamorphic {
        c = c.args(["-aspect", "16:9"]);
    }
    if spec.interlaced {
        // Interlaced (top field first) like PAL DVDs; `-top` no longer exists in FFmpeg 9.
        c = c.args([
            "-vf",
            "setfield=tff",
            "-flags",
            "+ildct+ilme",
            "-field_order",
            "tt",
        ]);
        if spec.container != "mpg" {
            c = c.args(["-x264-params", "interlaced=1:tff=1"]);
        }
    }
    for (i, lang) in spec.audio_langs.iter().enumerate() {
        c = c.args([format!("-metadata:s:a:{i}"), format!("language={lang}")]);
    }
    for (i, lang) in spec.sub_langs.iter().enumerate() {
        c = c.args([format!("-metadata:s:s:{i}"), format!("language={lang}")]);
    }
    c.arg(out.as_os_str())
}

static GEN_LOCK: Mutex<()> = Mutex::new(());

/// Generate (or reuse) a synthetic video and return its path.
pub fn generate_video(spec: &VideoSpec) -> PathBuf {
    let _guard = GEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = generated_dir();
    let out = dir.join(spec.file_name());
    if out.is_file() {
        return out;
    }
    let meta = dir.join(format!("{}.ffmeta", spec.file_name()));
    fs::write(&meta, ffmetadata(spec)).unwrap();
    let subs: Vec<PathBuf> = spec
        .sub_langs
        .iter()
        .map(|l| {
            let p = dir.join(format!("{}.{l}.srt", spec.file_name()));
            fs::write(&p, srt(spec.duration_secs)).unwrap();
            p
        })
        .collect();
    let tmp = dir.join(format!("tmp_{}", spec.file_name()));
    let cmd = video_args(&ffmpeg_paths().ffmpeg, spec, &meta, &subs, &tmp);
    let res = SystemRunner.run(&cmd).expect("ffmpeg start");
    assert!(res.success(), "ffmpeg failed: {}", res.stderr);
    fs::rename(&tmp, &out).unwrap();
    out
}

/// Run ffprobe and return parsed JSON (streams, format, chapters).
pub fn ffprobe_json(path: &Path) -> serde_json::Value {
    let out: ProcessOutput = SystemRunner
        .run(
            &CommandSpec::new(ffmpeg_paths().ffprobe)
                .args([
                    "-v",
                    "error",
                    "-print_format",
                    "json",
                    "-show_streams",
                    "-show_format",
                    "-show_chapters",
                ])
                .arg(path.as_os_str()),
        )
        .unwrap();
    assert!(out.success(), "ffprobe failed: {}", out.stderr);
    serde_json::from_str(&out.stdout).unwrap()
}

pub fn stream_langs(probe: &serde_json::Value, codec_type: &str) -> Vec<String> {
    probe["streams"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["codec_type"] == codec_type)
        .map(|s| s["tags"]["language"].as_str().unwrap_or("und").to_string())
        .collect()
}

pub fn duration_secs(probe: &serde_json::Value) -> f64 {
    probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// Fake Blu-ray tree with `BDMV/index.bdmv` and an optional `AACS` marker.
pub fn fake_bluray_dir(name: &str, aacs: bool) -> PathBuf {
    let d = scratch_dir(name);
    fs::create_dir_all(d.join("BDMV")).unwrap();
    fs::write(d.join("BDMV/index.bdmv"), b"x").unwrap();
    if aacs {
        fs::create_dir_all(d.join("AACS")).unwrap();
        fs::write(d.join("AACS/Unit_Key_RO.inf"), b"abc").unwrap();
        fs::write(d.join("AACS/MKB_RO.inf"), [0u8, 0, 0, 0x30]).unwrap();
    }
    d
}

/// ISO-like blob containing the given ASCII markers.
pub fn write_iso_blob(name: &str, markers: &[&[u8]]) -> PathBuf {
    let d = scratch_dir(name);
    let p = d.join("image.iso");
    let mut bytes = vec![0u8; 8192];
    for (i, m) in markers.iter().enumerate() {
        let off = 100 + i * 256;
        bytes[off..off + m.len()].copy_from_slice(m);
    }
    fs::write(&p, bytes).unwrap();
    p
}

/// Minimal valid MPLS with one `length_secs` playitem and chapter marks.
pub fn mpls_blob(length_secs: u32, chapters: &[u32]) -> Vec<u8> {
    let in_ticks = 0u32;
    let out_ticks = length_secs * 45_000;

    let mut playitem = Vec::new();
    playitem.extend_from_slice(b"00001");
    playitem.extend_from_slice(b"M2TS");
    playitem.extend_from_slice(&0u16.to_be_bytes());
    playitem.push(0);
    playitem.extend_from_slice(&in_ticks.to_be_bytes());
    playitem.extend_from_slice(&out_ticks.to_be_bytes());
    playitem.extend_from_slice(&0u64.to_be_bytes());
    playitem.extend_from_slice(&[0, 0, 0, 0]);
    playitem.extend_from_slice(&6u16.to_be_bytes()); // empty STN
    playitem.extend_from_slice(&[0u8; 6]);

    let mut playlist = Vec::new();
    playlist.extend_from_slice(&0u16.to_be_bytes());
    playlist.extend_from_slice(&1u16.to_be_bytes());
    playlist.extend_from_slice(&0u16.to_be_bytes());
    playlist.extend_from_slice(&(playitem.len() as u16).to_be_bytes());
    playlist.extend_from_slice(&playitem);

    let mut mark_block = Vec::new();
    mark_block.extend_from_slice(&(chapters.len() as u16).to_be_bytes());
    for c in chapters {
        mark_block.extend_from_slice(&[0, 1]);
        mark_block.extend_from_slice(&0u16.to_be_bytes());
        mark_block.extend_from_slice(&(c * 45_000).to_be_bytes());
        mark_block.extend_from_slice(&0u16.to_be_bytes());
        mark_block.extend_from_slice(&0u32.to_be_bytes());
    }

    let playlist_start = 20u32;
    let mark_start = playlist_start + 4 + playlist.len() as u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"MPLS");
    out.extend_from_slice(b"0200");
    out.extend_from_slice(&playlist_start.to_be_bytes());
    out.extend_from_slice(&mark_start.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&(playlist.len() as u32).to_be_bytes());
    out.extend_from_slice(&playlist);
    out.extend_from_slice(&(mark_block.len() as u16).to_be_bytes());
    out.extend_from_slice(&mark_block);
    out
}

/// Blu-ray tree with the given playlists (`NNNNN.mpls` name, bytes).
pub fn fake_bluray_with_playlists(name: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let d = fake_bluray_dir(name, false);
    let dir = d.join("BDMV/PLAYLIST");
    fs::create_dir_all(&dir).unwrap();
    for (file, bytes) in files {
        fs::write(dir.join(file), bytes).unwrap();
    }
    d
}
