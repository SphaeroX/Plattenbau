//! Locating the bundled FFmpeg/ffprobe and reading their capabilities.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

use crate::process::{CommandSpec, ProcessError, ProcessRunner};

/// Target triple Tauri appends to sidecar binaries in development.
pub const SIDECAR_TRIPLE: &str = "x86_64-pc-windows-msvc";
/// Environment variable that overrides the FFmpeg directory.
pub const ENV_DIR: &str = "PLATTENBAU_FFMPEG_DIR";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegPaths {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

/// Where to look for FFmpeg, in priority order: configured dir, env dir, exe dir.
#[derive(Debug, Clone, Default)]
pub struct LocateConfig {
    pub configured_dir: Option<PathBuf>,
    pub env_dir: Option<PathBuf>,
    pub exe_dir: Option<PathBuf>,
}

impl LocateConfig {
    /// Config from the environment variable and the running executable's folder.
    pub fn from_environment(configured_dir: Option<PathBuf>) -> Self {
        Self {
            configured_dir,
            env_dir: std::env::var_os(ENV_DIR).map(PathBuf::from),
            exe_dir: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf)),
        }
    }
}

#[derive(Debug, Error)]
pub enum FfmpegError {
    #[error("FFmpeg wurde nicht gefunden. Gesucht in: {searched}")]
    NotFound { searched: String },
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("FFmpeg lieferte eine unerwartete Antwort: {0}")]
    UnexpectedOutput(String),
}

fn candidates(dir: &Path, tool: &str) -> Vec<PathBuf> {
    let names = [
        format!("{tool}.exe"),
        format!("{tool}-{SIDECAR_TRIPLE}.exe"),
        tool.to_string(),
    ];
    let mut out = Vec::new();
    for base in [dir.to_path_buf(), dir.join("binaries")] {
        for n in &names {
            out.push(base.join(n));
        }
    }
    out
}

fn find_in(dir: &Path, tool: &str) -> Option<PathBuf> {
    candidates(dir, tool).into_iter().find(|p| p.is_file())
}

/// Find ffmpeg and ffprobe; both must live in the same directory source.
pub fn locate(cfg: &LocateConfig) -> Result<FfmpegPaths, FfmpegError> {
    let dirs: Vec<&PathBuf> = [&cfg.configured_dir, &cfg.env_dir, &cfg.exe_dir]
        .into_iter()
        .flatten()
        .collect();
    for dir in &dirs {
        if let (Some(ffmpeg), Some(ffprobe)) = (find_in(dir, "ffmpeg"), find_in(dir, "ffprobe")) {
            return Ok(FfmpegPaths { ffmpeg, ffprobe });
        }
    }
    let searched = if dirs.is_empty() {
        "keine Ordner konfiguriert".to_string()
    } else {
        dirs.iter()
            .map(|d| d.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(FfmpegError::NotFound { searched })
}

/// `ffprobe` next to `ffmpeg` (same folder, sidecar suffix kept).
pub fn ffprobe_beside(ffmpeg: &Path) -> PathBuf {
    let name = ffmpeg
        .file_name()
        .map(|n| n.to_string_lossy().replacen("ffmpeg", "ffprobe", 1))
        .unwrap_or_else(|| "ffprobe".into());
    ffmpeg.with_file_name(name)
}

/// `ffmpeg version 9.1-full_build-www.gyan.dev Copyright ...` → `9.1-full_build-www.gyan.dev`
pub fn parse_version(output: &str) -> Option<String> {
    let first = output.lines().find(|l| !l.trim().is_empty())?;
    let rest = first.trim().strip_prefix("ffmpeg version ")?;
    rest.split_whitespace().next().map(str::to_string)
}

/// Entries of a `-demuxers`/`-encoders` style listing (after the `--` separator line).
fn listing_names(output: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut in_body = false;
    for line in output.lines() {
        let t = line.trim();
        if !in_body {
            if t.starts_with("--") {
                in_body = true;
            }
            continue;
        }
        let mut parts = t.split_whitespace();
        if let (Some(_flags), Some(name)) = (parts.next(), parts.next()) {
            names.insert(name.to_string());
        }
    }
    names
}

pub fn parse_demuxers(output: &str) -> BTreeSet<String> {
    let mut names = listing_names(output);
    // Hand-written snippets without header: fall back to every "flags name" line.
    if names.is_empty() {
        for line in output.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(flags), Some(name)) = (parts.next(), parts.next())
                && flags.chars().all(|c| matches!(c, 'D' | 'E' | 'd'))
            {
                names.insert(name.to_string());
            }
        }
    }
    names
}

pub fn parse_encoders(output: &str) -> BTreeSet<String> {
    listing_names(output)
}

/// Entries of a `-protocols` listing (no `--` separator, optionally indented).
pub fn parse_protocols(output: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in output.lines() {
        let t = line.trim();
        if t.is_empty() || t.ends_with(':') {
            continue;
        }
        let mut parts = t.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some(flags), Some(name)) if flags.chars().all(|c| matches!(c, 'D' | 'E' | 'd')) => {
                names.insert(name.to_string());
            }
            (Some(name), None) => {
                names.insert(name.to_string());
            }
            _ => {}
        }
    }
    names
}

pub fn parse_hwaccels(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.ends_with(':'))
        .map(str::to_string)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Capabilities {
    pub version: String,
    /// The `dvdvideo` demuxer (libdvdread/libdvdnav) is available.
    pub dvd_video: bool,
    /// CSS decryption (libdvdcss) is available.
    pub css: bool,
    /// The `bluray` protocol is listed.
    pub bluray: bool,
    /// libbluray is linked or present.
    pub bluray_marker: bool,
    pub encoders: BTreeSet<String>,
    pub hwaccels: Vec<String>,
}

impl Capabilities {
    /// True when Blu-ray streams can actually be opened.
    pub fn bluray_ready(&self) -> bool {
        self.bluray && self.bluray_marker
    }

    pub fn from_outputs(
        version: &str,
        demuxers: &str,
        protocols: &str,
        encoders: &str,
        hwaccels: &str,
    ) -> Result<Self, FfmpegError> {
        let version = parse_version(version).ok_or_else(|| {
            FfmpegError::UnexpectedOutput(version.lines().next().unwrap_or("").into())
        })?;
        Ok(Self {
            version,
            dvd_video: parse_demuxers(demuxers).contains("dvdvideo"),
            css: false,
            bluray: parse_protocols(protocols).contains("bluray"),
            bluray_marker: false,
            encoders: parse_encoders(encoders),
            hwaccels: parse_hwaccels(hwaccels),
        })
    }

    pub fn has_encoder(&self, name: &str) -> bool {
        self.encoders.contains(name)
    }
}

fn run_ok(runner: &dyn ProcessRunner, spec: &CommandSpec) -> Result<String, FfmpegError> {
    let out = runner.run(spec)?;
    if !out.success() {
        return Err(FfmpegError::UnexpectedOutput(
            out.stderr.lines().last().unwrap_or("").into(),
        ));
    }
    Ok(out.stdout)
}

/// Query version, demuxers, protocols, encoders and hardware acceleration methods.
pub fn probe_capabilities(
    runner: &dyn ProcessRunner,
    paths: &FfmpegPaths,
) -> Result<Capabilities, FfmpegError> {
    let q = |flag: &str| CommandSpec::new(&paths.ffmpeg).args(["-hide_banner", flag]);
    let version = run_ok(runner, &q("-version"))?;
    let demuxers = run_ok(runner, &q("-demuxers"))?;
    let protocols = run_ok(runner, &q("-protocols"))?;
    let encoders = run_ok(runner, &q("-encoders"))?;
    let hwaccels = run_ok(runner, &q("-hwaccels"))?;
    let mut caps =
        Capabilities::from_outputs(&version, &demuxers, &protocols, &encoders, &hwaccels)?;
    caps.css = crate::dvd::has_css_support(&paths.ffmpeg);
    caps.bluray_marker = has_bluray_support(&paths.ffmpeg);
    Ok(caps)
}

const SCAN_CHUNK: usize = 4 * 1024 * 1024;

/// True when the FFmpeg binary contains libbluray.
pub fn has_bluray_support(ffmpeg: &Path) -> bool {
    file_contains(ffmpeg, crate::bluray::LIBBLURAY_MARKER)
}

fn file_contains(path: &Path, needle: &[u8]) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let overlap = needle.len().saturating_sub(1);
    let mut buf = vec![0u8; SCAN_CHUNK];
    let mut carry: Vec<u8> = Vec::with_capacity(overlap);
    loop {
        let Ok(n) = file.read(&mut buf) else {
            return false;
        };
        if n == 0 {
            return false;
        }
        let mut window = std::mem::take(&mut carry);
        window.extend_from_slice(&buf[..n]);
        if window.windows(needle.len()).any(|w| w == needle) {
            return true;
        }
        carry = window[window.len() - overlap.min(window.len())..].to_vec();
    }
}

/// Serializable summary for the UI status page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegStatus {
    pub found: bool,
    pub version: Option<String>,
    pub dvd_video: bool,
    pub css: bool,
    pub bluray: bool,
    pub hardware_encoders: Vec<String>,
    pub error: Option<String>,
}

const HW_ENCODERS: [&str; 6] = [
    "hevc_nvenc",
    "h264_nvenc",
    "hevc_amf",
    "h264_amf",
    "hevc_qsv",
    "h264_qsv",
];

/// Locate + probe, folded into a status the UI can show without failing.
pub fn status(runner: &dyn ProcessRunner, cfg: &LocateConfig) -> FfmpegStatus {
    let result = locate(cfg).and_then(|p| probe_capabilities(runner, &p));
    match result {
        Ok(caps) => FfmpegStatus {
            found: true,
            version: Some(caps.version.clone()),
            dvd_video: caps.dvd_video,
            css: caps.css,
            bluray: caps.bluray_ready(),
            hardware_encoders: HW_ENCODERS
                .iter()
                .filter(|e| caps.has_encoder(e))
                .map(|e| e.to_string())
                .collect(),
            error: None,
        },
        Err(e) => FfmpegStatus {
            found: false,
            version: None,
            dvd_video: false,
            css: false,
            bluray: false,
            hardware_encoders: Vec::new(),
            error: Some(e.to_string()),
        },
    }
}
