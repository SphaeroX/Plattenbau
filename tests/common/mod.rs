//! Shared helpers for integration tests: FFmpeg location and synthetic test media.
//!
//! Generated media lands in `tests/fixtures/generated/` (git-ignored) and is reused
//! between runs. Requires the FFmpeg sidecar (`scripts/fetch-ffmpeg.ps1`).
#![allow(dead_code)]

pub mod http;
pub mod udf;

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

/// One playitem of a playlist fixture, in the real MPLS layout.
#[derive(Debug, Clone)]
pub struct MplsItem {
    pub clip: String,
    pub codec: String,
    pub in_ticks: u32,
    pub out_ticks: u32,
    /// 0 or 1 = single angle; more writes the multi-angle block.
    pub angles: u8,
    /// `(coding type, PID, language)`, e.g. `(0x81, 0x1100, "deu")`.
    pub streams: Vec<(u8, u16, String)>,
}

impl MplsItem {
    pub fn new(clip: &str, in_ticks: u32, out_ticks: u32) -> Self {
        Self {
            clip: clip.into(),
            codec: "M2TS".into(),
            in_ticks,
            out_ticks,
            angles: 1,
            streams: Vec::new(),
        }
    }
}

/// One playlist mark: type (1 = chapter entry), playitem it belongs to, time
/// stamp on that playitem's clip (45 kHz, same scale as IN/OUT time).
#[derive(Debug, Clone, Copy)]
pub struct MplsMark {
    pub kind: u8,
    pub playitem: u16,
    pub ticks: u32,
}

fn is_video_coding(t: u8) -> bool {
    matches!(t, 0x01 | 0x02 | 0x1B | 0x20 | 0x24 | 0xEA)
}

fn is_audio_coding(t: u8) -> bool {
    matches!(t, 0x03 | 0x04 | 0x80..=0x86 | 0xA1 | 0xA2)
}

/// `stream_entry` + `stream_attributes` of one elementary stream.
fn mpls_stream(coding: u8, pid: u16, lang: &str) -> Vec<u8> {
    let mut out = vec![9u8, 1]; // entry length, type 1 = PID of the main clip
    out.extend_from_slice(&pid.to_be_bytes());
    out.extend_from_slice(&[0u8; 6]);
    out.extend_from_slice(&[5u8, coding]); // attribute length, coding type
    let lang = lang.as_bytes();
    if is_video_coding(coding) {
        out.extend_from_slice(&[0x61, 0, 0, 0]); // format/rate, reserved
    } else if is_audio_coding(coding) {
        out.push(0x61); // format/rate
        out.extend_from_slice(lang);
    } else if coding == 0x92 {
        out.push(1); // character code
        out.extend_from_slice(lang);
    } else {
        out.extend_from_slice(lang); // PG / IG
        out.push(0);
    }
    out
}

/// STN table: 2 reserved bytes, 7 stream counts, 5 reserved bytes, then the
/// streams in the fixed order video, audio, PG (with text subtitles), IG.
fn mpls_stn(streams: &[(u8, u16, String)]) -> Vec<u8> {
    let class = |t: u8| {
        if is_video_coding(t) {
            0
        } else if is_audio_coding(t) {
            1
        } else if t == 0x91 {
            3
        } else {
            2
        }
    };
    let mut counts = [0u8; 4];
    let mut body = Vec::new();
    for (wanted, count) in counts.iter_mut().enumerate() {
        for (coding, pid, lang) in streams.iter().filter(|s| class(s.0) == wanted) {
            *count += 1;
            body.extend_from_slice(&mpls_stream(*coding, *pid, lang));
        }
    }
    let mut stn = vec![0u8, 0]; // reserved
    stn.extend_from_slice(&counts);
    stn.extend_from_slice(&[0u8; 3]); // secondary audio/video, PiP PG
    stn.extend_from_slice(&[0u8; 5]); // reserved
    stn.extend_from_slice(&body);
    let mut out = (stn.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(&stn);
    out
}

fn mpls_playitem(i: &MplsItem) -> Vec<u8> {
    let multi = i.angles > 1;
    let mut body = Vec::new();
    body.extend_from_slice(i.clip.as_bytes());
    body.extend_from_slice(i.codec.as_bytes());
    // 11 reserved bits, is_multi_angle, connection_condition (1 = normal).
    let flags: u16 = if multi { 0x11 } else { 0x01 };
    body.extend_from_slice(&flags.to_be_bytes());
    body.push(0); // ref_to_STC_id
    body.extend_from_slice(&i.in_ticks.to_be_bytes());
    body.extend_from_slice(&i.out_ticks.to_be_bytes());
    body.extend_from_slice(&0u64.to_be_bytes()); // UO mask
    body.push(0); // random access flag
    body.push(0); // still mode
    body.extend_from_slice(&0u16.to_be_bytes()); // still time
    if multi {
        body.push(i.angles);
        body.push(0); // is_different_audios / is_seamless_angle_change
        for n in 1..i.angles {
            body.extend_from_slice(format!("{:05}", 100 + n as u32).as_bytes());
            body.extend_from_slice(b"M2TS");
            body.push(0);
        }
    }
    body.extend_from_slice(&mpls_stn(&i.streams));
    let mut out = (body.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

/// A playlist file as real discs carry it (layout as parsed by libbluray's
/// `mpls_parse.c`): 40-byte header, AppInfoPlayList, PlayList, PlayListMark.
pub fn mpls_bytes(items: &[MplsItem], marks: &[MplsMark]) -> Vec<u8> {
    mpls_bytes_with_subpaths(items, marks, &[])
}

/// `mpls_bytes` with sub-path headers of the given kinds (record length 10,
/// no sub-playitems).
pub fn mpls_bytes_with_subpaths(
    items: &[MplsItem],
    marks: &[MplsMark],
    subpath_kinds: &[u8],
) -> Vec<u8> {
    let mut playlist = Vec::new();
    playlist.extend_from_slice(&0u16.to_be_bytes()); // reserved
    playlist.extend_from_slice(&(items.len() as u16).to_be_bytes());
    playlist.extend_from_slice(&(subpath_kinds.len() as u16).to_be_bytes()); // sub-path count
    for i in items {
        playlist.extend_from_slice(&mpls_playitem(i));
    }
    for kind in subpath_kinds {
        // Length counts the bytes after the length field (libbluray `_parse_subpath`).
        playlist.extend_from_slice(&6u32.to_be_bytes());
        playlist.push(0); // reserved
        playlist.push(*kind);
        playlist.extend_from_slice(&0u16.to_be_bytes()); // flags: not repeat
        playlist.push(0); // reserved
        playlist.push(0); // sub playitem count
    }

    let mut mark_block = (marks.len() as u16).to_be_bytes().to_vec();
    for m in marks {
        mark_block.extend_from_slice(&[0, m.kind]);
        mark_block.extend_from_slice(&m.playitem.to_be_bytes());
        mark_block.extend_from_slice(&m.ticks.to_be_bytes());
        mark_block.extend_from_slice(&0xFFFFu16.to_be_bytes()); // entry ES PID
        mark_block.extend_from_slice(&0u32.to_be_bytes()); // duration
    }

    let app_info = [0u8, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]; // playback type 1
    let playlist_start = 40 + 4 + app_info.len() as u32;
    let mark_start = playlist_start + 4 + playlist.len() as u32;

    let mut out = Vec::new();
    out.extend_from_slice(b"MPLS");
    out.extend_from_slice(b"0200");
    out.extend_from_slice(&playlist_start.to_be_bytes());
    out.extend_from_slice(&mark_start.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // extension data
    out.extend_from_slice(&[0u8; 20]); // reserved
    out.extend_from_slice(&(app_info.len() as u32).to_be_bytes());
    out.extend_from_slice(&app_info);
    out.extend_from_slice(&(playlist.len() as u32).to_be_bytes());
    out.extend_from_slice(&playlist);
    out.extend_from_slice(&(mark_block.len() as u32).to_be_bytes());
    out.extend_from_slice(&mark_block);
    out
}

/// Where the clip of [`mpls_blob`] starts. Real clips do not start at zero
/// (usually at 600 s), so chapter marks are only right relative to it.
pub const MPLS_BLOB_IN_TICKS: u32 = 600 * 45_000;

/// Valid MPLS with one `length_secs` playitem and chapter marks at the given
/// seconds from the start of the playlist.
pub fn mpls_blob(length_secs: u32, chapters: &[u32]) -> Vec<u8> {
    let item = MplsItem::new(
        "00001",
        MPLS_BLOB_IN_TICKS,
        MPLS_BLOB_IN_TICKS + length_secs * 45_000,
    );
    let marks: Vec<MplsMark> = chapters
        .iter()
        .map(|c| MplsMark {
            kind: 1,
            playitem: 0,
            ticks: MPLS_BLOB_IN_TICKS + c * 45_000,
        })
        .collect();
    mpls_bytes(&[item], &marks)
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
