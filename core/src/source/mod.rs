//! Source analysis: detect what the user picked (DVD folder, ISO, media files),
//! enumerate its titles and describe their streams.

mod flags;
mod probe;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::process::{CancelToken, ProcessError, ProcessRunner};

pub use flags::{FlagRules, flag_titles};
pub use probe::{ProbeResult, normalize_lang, parse_probe, probe_command, probe_command_css};

/// Highest title number a DVD can have.
pub const MAX_DVD_TITLES: u32 = 99;
const MEDIA_EXTENSIONS: [&str; 6] = ["mkv", "mp4", "m4v", "avi", "mpg", "ts"];

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("Der Pfad „{0}“ existiert nicht.")]
    NotFound(PathBuf),
    #[error("Keine DVD-Struktur und keine Videodateien gefunden in „{0}“.")]
    Unsupported(String),
    #[error("Die DVD-Steuerdatei (VIDEO_TS.IFO) ist ungültig: {0}")]
    InvalidIfo(String),
    #[error("Titel {title} konnte nicht gelesen werden: {message}")]
    Probe { title: u32, message: String },
    #[error(
        "Diese Disc ist kopiergeschützt, die Entschlüsselung ist fehlgeschlagen. Versuchen Sie ein anderes Laufwerk oder legen Sie die Disc als ISO ein."
    )]
    CopyProtected,
    #[error("Unerwartete Antwort von ffprobe: {0}")]
    Json(String),
    #[error("Die Analyse wurde abgebrochen.")]
    Cancelled,
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("Dateifehler: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    /// `root` contains the `VIDEO_TS` folder (can be a drive root like `E:\`).
    DvdFolder {
        root: PathBuf,
    },
    DvdIso {
        path: PathBuf,
    },
    MediaFiles {
        files: Vec<PathBuf>,
    },
}

/// How FFmpeg addresses one title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TitleInput {
    DvdTitle { path: PathBuf, title: u32 },
    File { path: PathBuf },
}

impl TitleInput {
    /// Arguments selecting this input. FFmpeg needs `-i` before the path, ffprobe does not.
    pub fn input_args(&self, with_i: bool) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        let path = match self {
            TitleInput::DvdTitle { path, title } => {
                a.extend([
                    "-f".into(),
                    "dvdvideo".into(),
                    "-title".into(),
                    title.to_string().into(),
                ]);
                path
            }
            TitleInput::File { path } => path,
        };
        if with_i {
            a.push("-i".into());
        }
        a.push(path.as_os_str().to_owned());
        a
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub start_secs: f64,
    pub end_secs: f64,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub display_aspect: Option<String>,
    pub sample_aspect: Option<String>,
    pub fps: f64,
    /// `None` if the container does not say.
    pub interlaced: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrack {
    /// Stream index within the input (for `-map 0:N`).
    pub stream_index: u32,
    pub codec: String,
    /// ISO 639-2/B, `und` if unknown.
    pub lang: String,
    pub channels: u32,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    pub stream_index: u32,
    pub codec: String,
    pub lang: String,
    pub forced: bool,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TitleFlag {
    /// Shorter than the minimum duration (menus, logos, trailers).
    Short,
    /// Same length and chapter structure as an earlier title.
    Duplicate { of: u32 },
    /// Concatenation of several other titles ("Play All").
    PlayAll,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
    /// 1-based number as shown to the user (DVD title number or file position).
    pub number: u32,
    pub input: TitleInput,
    pub duration_secs: f64,
    pub chapters: Vec<Chapter>,
    pub video: Option<VideoInfo>,
    pub audio: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
    pub flags: Vec<TitleFlag>,
    /// Pre-selection for export; flagged titles start deselected.
    pub selected: bool,
    /// Chosen audio/subtitle tracks; `None` = keep everything (Task_11).
    #[serde(default)]
    pub tracks: Option<crate::tracks::TrackSelection>,
    /// libdvdcss method that succeeded for this title (`None` = default).
    #[serde(default)]
    pub css_method: Option<crate::dvd::CssMethod>,
}

impl Title {
    pub fn empty(number: u32, input: TitleInput) -> Self {
        Self {
            number,
            input,
            duration_secs: 0.0,
            chapters: Vec::new(),
            video: None,
            audio: Vec::new(),
            subtitles: Vec::new(),
            flags: Vec::new(),
            selected: true,
            tracks: None,
            css_method: None,
        }
    }

    fn from_probe(number: u32, input: TitleInput, p: ProbeResult) -> Self {
        Self {
            number,
            input,
            duration_secs: p.duration_secs,
            chapters: p.chapters,
            video: p.video,
            audio: p.audio,
            subtitles: p.subtitles,
            flags: Vec::new(),
            selected: true,
            tracks: None,
            css_method: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceAnalysis {
    /// `dvd`, `iso` or `files`.
    pub kind: String,
    /// Disc label or folder/file name, used for the metadata search.
    pub name: String,
    pub path: PathBuf,
    pub titles: Vec<Title>,
    /// Titles that could not be read (non-fatal).
    pub warnings: Vec<String>,
    /// Titles/files that could not be read, with a reason for the UI (greyed out).
    #[serde(default)]
    pub unreadable: Vec<UnreadableTitle>,
}

/// A title (DVD title or file) that exists but could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreadableTitle {
    /// Position it would have had (DVD title number or file position).
    pub number: u32,
    /// `Titel N` or the file name.
    pub name: String,
    /// Plain-language explanation why it could not be read.
    pub reason: String,
}

/// Explain a probe failure in plain language for the title list.
pub fn unreadable_reason(e: &SourceError) -> String {
    match e {
        SourceError::CopyProtected => {
            "Kopierschutz: Die Entschlüsselung dieses Titels ist fehlgeschlagen.".into()
        }
        SourceError::Probe { message, .. } => {
            let m = message.to_lowercase();
            let detail = if message.trim().is_empty() {
                String::new()
            } else {
                format!(" (ffprobe: {})", message.trim())
            };
            if m.contains("invalid data")
                || m.contains("parsing failed")
                || m.contains("moov atom not found")
            {
                format!("Die Datei ist beschädigt oder kein gültiges Videoformat.{detail}")
            } else if m.contains("input/output error")
                || m.contains("i/o error")
                || m.contains("read error")
            {
                format!("Lesefehler – die Disc ist evtl. verkratzt oder verschmutzt.{detail}")
            } else if m.contains("permission denied") {
                format!("Kein Zugriff auf die Datei.{detail}")
            } else if message.trim().is_empty() {
                "ffprobe konnte den Titel nicht lesen (keine Fehlermeldung).".into()
            } else {
                format!("ffprobe konnte den Titel nicht lesen: {}", message.trim())
            }
        }
        SourceError::Json(_) => {
            "Unerwartete Antwort von ffprobe – der Titel ist vermutlich defekt.".into()
        }
        other => other.to_string(),
    }
}

fn is_video_ts_dir(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("VIDEO_TS"))
        && dir.join("VIDEO_TS.IFO").is_file()
}

fn has_extension(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Classify a path the user picked.
pub fn detect_source(path: &Path) -> Result<SourceKind, SourceError> {
    if !path.exists() {
        return Err(SourceError::NotFound(path.to_path_buf()));
    }
    if path.is_file() {
        if has_extension(path, &["iso"]) {
            return Ok(SourceKind::DvdIso {
                path: path.to_path_buf(),
            });
        }
        if has_extension(path, &MEDIA_EXTENSIONS) {
            return Ok(SourceKind::MediaFiles {
                files: vec![path.to_path_buf()],
            });
        }
        return Err(SourceError::Unsupported(path.display().to_string()));
    }
    if is_video_ts_dir(path) {
        let root = path.parent().unwrap_or(path).to_path_buf();
        return Ok(SourceKind::DvdFolder { root });
    }
    if path.join("VIDEO_TS").join("VIDEO_TS.IFO").is_file() {
        return Ok(SourceKind::DvdFolder {
            root: path.to_path_buf(),
        });
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(path)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && has_extension(p, &MEDIA_EXTENSIONS))
        .collect();
    if files.is_empty() {
        return Err(SourceError::Unsupported(path.display().to_string()));
    }
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    Ok(SourceKind::MediaFiles { files })
}

/// Number of titles from the TT_SRPT table of `VIDEO_TS.IFO`.
pub fn read_title_count(ifo: &[u8]) -> Result<u32, SourceError> {
    if ifo.len() < 0xC8 || &ifo[0..12] != b"DVDVIDEO-VMG" {
        return Err(SourceError::InvalidIfo("keine VMG-Kennung".into()));
    }
    let sector = u32::from_be_bytes([ifo[0xC4], ifo[0xC5], ifo[0xC6], ifo[0xC7]]) as usize;
    let off = sector * 2048;
    if sector == 0 || ifo.len() < off + 2 {
        return Err(SourceError::InvalidIfo("Titeltabelle fehlt".into()));
    }
    let count = u16::from_be_bytes([ifo[off], ifo[off + 1]]) as u32;
    if count == 0 || count > MAX_DVD_TITLES {
        return Err(SourceError::InvalidIfo(format!(
            "unplausible Titelanzahl {count}"
        )));
    }
    Ok(count)
}

fn looks_copy_protected(stderr: &str) -> bool {
    crate::drives::classify_read_error(stderr) == crate::drives::ReadIssue::CopyProtected
}

/// Probe one title; CSS discs are retried with libdvdcss fallback methods.
fn probe_title(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    number: u32,
    input: TitleInput,
) -> Result<Title, SourceError> {
    let is_dvd = matches!(input, TitleInput::DvdTitle { .. });
    let methods: Vec<Option<crate::dvd::CssMethod>> = if is_dvd {
        std::iter::once(None)
            .chain(crate::dvd::CssMethod::fallbacks().map(Some))
            .collect()
    } else {
        vec![None]
    };
    let mut protected = false;
    for method in methods {
        let out = runner.run(&probe_command_css(ffprobe, &input, method))?;
        if out.success() {
            let mut title = Title::from_probe(number, input, parse_probe(&out.stdout)?);
            title.css_method = method;
            return Ok(title);
        }
        if !looks_copy_protected(&out.stderr) {
            let message = out
                .stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim();
            return Err(SourceError::Probe {
                title: number,
                message: message.to_string(),
            });
        }
        protected = true;
    }
    if protected {
        Err(SourceError::CopyProtected)
    } else {
        Err(SourceError::Probe {
            title: number,
            message: String::new(),
        })
    }
}

fn display_name(path: &Path) -> String {
    path.file_stem()
        .or_else(|| path.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Analyze a source: enumerate titles, probe each, flag unimportant ones.
/// `progress(done, total)` is called after each title (`total` = 0 if unknown).
pub fn analyze_source(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    path: &Path,
    progress: &mut dyn FnMut(u32, u32),
    cancel: &CancelToken,
) -> Result<SourceAnalysis, SourceError> {
    analyze_source_with_rules(
        runner,
        ffprobe,
        path,
        progress,
        cancel,
        &FlagRules::default(),
    )
}

/// Like [`analyze_source`] with configurable flag thresholds (settings, Task_15).
pub fn analyze_source_with_rules(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    path: &Path,
    progress: &mut dyn FnMut(u32, u32),
    cancel: &CancelToken,
    rules: &FlagRules,
) -> Result<SourceAnalysis, SourceError> {
    let kind = detect_source(path)?;
    let mut titles = Vec::new();
    let mut warnings = Vec::new();
    let mut unreadable = Vec::new();
    let mut protected_failures = 0u32;
    let check = |c: &CancelToken| {
        if c.is_cancelled() {
            Err(SourceError::Cancelled)
        } else {
            Ok(())
        }
    };

    let (kind_name, name, base) = match &kind {
        SourceKind::DvdFolder { root } => {
            let ifo = std::fs::read(root.join("VIDEO_TS").join("VIDEO_TS.IFO"))?;
            let count = read_title_count(&ifo)?;
            for t in 1..=count {
                check(cancel)?;
                let input = TitleInput::DvdTitle {
                    path: root.clone(),
                    title: t,
                };
                match probe_title(runner, ffprobe, t, input) {
                    Ok(title) => titles.push(title),
                    Err(e) => {
                        if matches!(e, SourceError::CopyProtected) {
                            protected_failures += 1;
                            warnings.push(format!(
                                "Titel {t} ist kopiergeschützt und konnte nicht entschlüsselt werden."
                            ));
                        } else {
                            warnings.push(e.to_string());
                        }
                        unreadable.push(UnreadableTitle {
                            number: t,
                            name: format!("Titel {t}"),
                            reason: unreadable_reason(&e),
                        });
                    }
                }
                progress(t, count);
            }
            ("dvd", display_name(root), root.clone())
        }
        SourceKind::DvdIso { path: iso } => {
            for t in 1..=MAX_DVD_TITLES {
                check(cancel)?;
                let input = TitleInput::DvdTitle {
                    path: iso.clone(),
                    title: t,
                };
                match probe_title(runner, ffprobe, t, input) {
                    Ok(title) => titles.push(title),
                    Err(e @ SourceError::CopyProtected) => {
                        protected_failures += 1;
                        warnings.push(format!(
                            "Titel {t} ist kopiergeschützt und konnte nicht entschlüsselt werden."
                        ));
                        unreadable.push(UnreadableTitle {
                            number: t,
                            name: format!("Titel {t}"),
                            reason: unreadable_reason(&e),
                        });
                    }
                    Err(_) => break,
                }
                progress(t, 0);
            }
            ("iso", display_name(iso), iso.clone())
        }
        SourceKind::MediaFiles { files } => {
            let total = files.len() as u32;
            for (i, f) in files.iter().enumerate() {
                check(cancel)?;
                let n = i as u32 + 1;
                match probe_title(runner, ffprobe, n, TitleInput::File { path: f.clone() }) {
                    Ok(title) => titles.push(title),
                    Err(e) => {
                        warnings.push(format!("{}: {e}", f.display()));
                        unreadable.push(UnreadableTitle {
                            number: n,
                            name: f
                                .file_name()
                                .map(|x| x.to_string_lossy().into_owned())
                                .unwrap_or_else(|| f.display().to_string()),
                            reason: unreadable_reason(&e),
                        });
                    }
                }
                progress(n, total);
            }
            let base = if path.is_dir() {
                path.to_path_buf()
            } else {
                path.parent().unwrap_or(path).to_path_buf()
            };
            ("files", display_name(&base), base)
        }
    };

    if titles.is_empty() {
        return Err(if protected_failures > 0 {
            SourceError::CopyProtected
        } else {
            SourceError::Unsupported(path.display().to_string())
        });
    }
    flag_titles(&mut titles, rules);
    Ok(SourceAnalysis {
        kind: kind_name.into(),
        name,
        path: base,
        titles,
        warnings,
        unreadable,
    })
}
