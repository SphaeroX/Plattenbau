//! Source analysis: detect what the user picked (DVD folder, ISO, media files),
//! enumerate its titles and describe their streams.

mod flags;
mod probe;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::process::{CancelToken, ProcessError, ProcessRunner};

pub use flags::{
    FlagRules, Structure, flag_titles, flag_titles_with_segments, flag_titles_with_structure,
};
pub use probe::{
    ProbeResult, normalize_lang, parse_probe, probe_command, probe_command_css,
    probe_command_retry, stream_pids,
};

/// Highest title number a DVD can have.
pub const MAX_DVD_TITLES: u32 = 99;
const MEDIA_EXTENSIONS: [&str; 6] = ["mkv", "mp4", "m4v", "avi", "mpg", "ts"];
const BDPLUS_FALLBACK: &str = "BD+ ohne Material – MakeMKV als Ausweichweg genutzt.";

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("Der Pfad „{0}“ existiert nicht.")]
    NotFound(PathBuf),
    #[error("Keine DVD- oder Blu-ray-Struktur und keine Videodateien gefunden in „{0}“.")]
    Unsupported(String),
    #[error(
        "DVD-VR-Aufnahme erkannt (DVD_RTAV/VR_MANGR.IFO). DVD-VR wird noch nicht unterstützt: Titel und Schnitte stehen in der VR-IFO, und CPRM-verschlüsselte Aufnahmen lassen sich nur am Laufwerk entschlüsseln. Bitte die Disc mit einem dafür geeigneten Programm sichern."
    )]
    DvdVr,
    #[error("{0} wird noch nicht unterstützt.")]
    NotSupported(String),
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
    #[error(
        "Die Disc nutzt einen DVD-Strukturschutz (ARccOS/PuppetLock/RipGuard). Beschädigte Stellen werden übersprungen; der Titel kann Lücken haben."
    )]
    StructuralProtection,
    #[error("Die Analyse wurde abgebrochen.")]
    Cancelled,
    /// FFmpeg: "looks empty (may consist of padding cells)" – filler, no content.
    #[error("Titel {0} ist leer (Fülldaten der Disc).")]
    EmptyTitle(u32),
    #[error("{}", bluray_protected_message(disc_id.as_deref(), reason))]
    BlurayProtected {
        disc_id: Option<String>,
        reason: BlurayProtectionReason,
    },
    #[error("MakeMKV: {0}")]
    Makemkv(String),
    #[error("Das Blu-ray-Abbild konnte nicht geöffnet werden: {0}")]
    BlurayImage(String),
    #[error("{}", crate::bluray::bdav::BDAV_ENCRYPTED_WARNING)]
    BdavEncrypted,
    #[error(
        "Keine Clipdateien in BDAV/STREAM gefunden – die Aufnahme ist leer oder unvollständig."
    )]
    BdavNoClips,
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("Dateifehler: {0}")]
    Io(#[from] std::io::Error),
}

/// Why a Blu-ray cannot be decrypted; shown with an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlurayProtectionReason {
    MissingKey,
    NoKeydb,
    AacsUnavailable,
    HostCertRevoked,
    BdPlusMissing,
    BusEncryption,
    Generic,
}

/// Plain-language text for a protected disc (disc id is not a secret).
pub fn bluray_protected_message(disc_id: Option<&str>, reason: &BlurayProtectionReason) -> String {
    let id = disc_id
        .map(|id| format!(" (Disc-ID {id})"))
        .unwrap_or_default();
    match reason {
        BlurayProtectionReason::MissingKey => format!(
            "Für diese Blu-ray{id} ist kein Schlüssel bekannt. Aktualisieren Sie die Schlüsseldatenbank in den Einstellungen und wiederholen Sie die Analyse."
        ),
        BlurayProtectionReason::NoKeydb => format!(
            "Keine Schlüsseldatenbank gefunden{id}. Richten Sie die KEYDB in den Einstellungen ein."
        ),
        BlurayProtectionReason::AacsUnavailable => {
            format!("libaacs.dll fehlt{id} – die Blu-ray kann nicht entschlüsselt werden.")
        }
        BlurayProtectionReason::HostCertRevoked => format!(
            "Das AACS-Host-Zertifikat ist gesperrt{id}; der passende VUK fehlt in der Schlüsseldatenbank."
        ),
        BlurayProtectionReason::BdPlusMissing => {
            format!("BD+ erkannt{id}, aber VM-Dateien und Konvertierungstabellen fehlen.")
        }
        BlurayProtectionReason::BusEncryption => format!(
            "Bus-Verschlüsselung erkannt{id} – dafür braucht es Unit Keys oder ein LibreDrive-Laufwerk."
        ),
        BlurayProtectionReason::Generic => {
            format!("Die Blu-ray konnte nicht entschlüsselt werden{id}.")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    /// `root` contains the `VIDEO_TS` folder (can be a drive root like `E:\`).
    DvdFolder {
        root: PathBuf,
    },
    /// `root` contains a `DVD_RTAV` folder with `VR_MANGR.IFO` (DVD-VR
    /// recorder disc, drive root possible).
    DvdVr {
        root: PathBuf,
    },
    DvdIso {
        path: PathBuf,
    },
    /// `root` contains the `BDMV` folder (can be a drive root).
    BlurayFolder {
        root: PathBuf,
    },
    BlurayIso {
        path: PathBuf,
    },
    /// `root` contains the `BDAV` folder (recorder disc, drive root possible).
    Bdav {
        root: PathBuf,
    },
    /// `root` contains an AVCHD `BDMV` folder with 8.3 names.
    Avchd {
        root: PathBuf,
    },
    MediaFiles {
        files: Vec<PathBuf>,
    },
}

impl std::fmt::Display for SourceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SourceKind::DvdFolder { .. } => write!(f, "DVD-Ordner"),
            SourceKind::DvdVr { .. } => write!(f, "DVD-VR-Aufnahme"),
            SourceKind::DvdIso { .. } => write!(f, "DVD-ISO"),
            SourceKind::BlurayFolder { .. } => write!(f, "Blu-ray-Ordner"),
            SourceKind::BlurayIso { .. } => write!(f, "Blu-ray-ISO"),
            SourceKind::Bdav { .. } => write!(f, "BDAV-Aufnahme"),
            SourceKind::Avchd { .. } => write!(f, "AVCHD"),
            SourceKind::MediaFiles { .. } => write!(f, "Videodateien"),
        }
    }
}

/// How FFmpeg addresses one title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TitleInput {
    DvdTitle {
        path: PathBuf,
        title: u32,
    },
    /// One playlist of a Blu-ray (folder root or ISO), addressed via `bluray:`.
    BlurayTitle {
        path: PathBuf,
        playlist: u32,
    },
    /// One title of a Blu-ray opened through MakeMKV (optional backend).
    MakeMkvTitle {
        exe: PathBuf,
        disc_index: u32,
        title_id: u32,
    },
    File {
        path: PathBuf,
    },
    /// Already decrypted stream segments in play order (background decrypter).
    BluraySegments {
        files: Vec<PathBuf>,
    },
    /// DVD title rescued sector by sector into a plain VOB (Task_34). `ids`
    /// maps the stream indices of the `dvdvideo` analysis to MPEG stream ids,
    /// because the VOB lists its streams in another order.
    RescuedVob {
        path: PathBuf,
        ids: Vec<(u32, u32)>,
    },
}

/// Input options for a rescued VOB: streams start late (subtitles), and the
/// pack timestamps need regenerating for Matroska.
const VOB_INPUT_ARGS: [&str; 8] = [
    "-fflags",
    "+genpts",
    "-probesize",
    "200M",
    "-analyzeduration",
    "200M",
    "-f",
    "mpeg",
];

/// Arguments for consecutive stream files; a literal `|` needs a list file.
fn segment_args(files: &[PathBuf], with_i: bool) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    if files.iter().any(|f| f.to_string_lossy().contains('|')) {
        let list = files
            .first()
            .and_then(|f| f.parent())
            .map(|p| p.join("plattenbau.concat.txt"))
            .unwrap_or_else(|| PathBuf::from("plattenbau.concat.txt"));
        let text = files
            .iter()
            .map(|f| format!("file '{}'", f.display().to_string().replace('\'', "'\\''")))
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(&list, format!("{text}\n"));
        a.extend(["-f".into(), "concat".into(), "-safe".into(), "0".into()]);
        if with_i {
            a.push("-i".into());
        }
        a.push(list.into_os_string());
        return a;
    }
    let mut url = OsString::from("concat:");
    for (i, f) in files.iter().enumerate() {
        if i > 0 {
            url.push("|");
        }
        url.push(f);
    }
    if with_i {
        a.push("-i".into());
    }
    a.push(url);
    a
}

impl TitleInput {
    /// Arguments selecting this input. FFmpeg needs `-i` before the path, ffprobe does not.
    pub fn input_args(&self, with_i: bool) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        if let TitleInput::BluraySegments { files } = self {
            return segment_args(files, with_i);
        }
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
            TitleInput::BlurayTitle { path, playlist } => {
                a.extend(["-playlist".into(), playlist.to_string().into()]);
                path
            }
            TitleInput::MakeMkvTitle { .. } => Path::new("makemkv"),
            TitleInput::BluraySegments { .. } => Path::new("concat"),
            TitleInput::File { path } => path,
            TitleInput::RescuedVob { path, .. } => {
                a.extend(VOB_INPUT_ARGS.iter().map(OsString::from));
                path
            }
        };
        if with_i {
            a.push("-i".into());
        }
        if matches!(self, TitleInput::BlurayTitle { .. }) {
            let mut url = OsString::from("bluray:");
            url.push(path);
            a.push(url);
        } else {
            a.push(path.as_os_str().to_owned());
        }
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
    /// HDR format from color transfer / side data.
    #[serde(default)]
    pub hdr: Option<crate::bluray::uhd::HdrFormat>,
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
    /// Same length and chapter structure as an earlier title (same cells
    /// when the structure is known), or title `of` plus filler cells under a
    /// second at its start or end (`of` may then be a later title).
    Duplicate { of: u32 },
    /// Concatenation of several other titles ("Play All").
    PlayAll,
    /// Another cut of title `of`: shares at least 80 % of the segments both
    /// ways (theatrical/extended, seamless branching). Stays selected.
    Variant { of: u32 },
    /// Lies wholly inside title `of` and is under half its length (a
    /// chapter title of a film).
    Part { of: u32 },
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
    /// Values read from the playlist (Blu-ray only).
    #[serde(default)]
    pub bluray: Option<BlurayTitleInfo>,
    /// True when this Blu-ray title needs a key before it can be read.
    #[serde(default)]
    pub needs_key: bool,
    /// BD+ present without VM/tables: the picture can be broken.
    #[serde(default)]
    pub bdplus_risk: bool,
    /// Obfuscation role of this playlist (Task_25).
    #[serde(default)]
    pub obfuscation: Option<ObfuscationVerdict>,
    /// Only readable with fault tolerance (DVD structural protection).
    #[serde(default)]
    pub structural_risk: bool,
    /// MakeMKV facts for titles from the optional backend.
    #[serde(default)]
    pub makemkv: Option<MakemkvTitleInfo>,
    /// Read via raw, already-decrypted segments (background decrypter, Task_31).
    #[serde(default)]
    pub transparent: bool,
    /// `(stream index, MPEG/TS stream id)` as ffprobe reported them; lets a
    /// rescued VOB find the same tracks (Task_34).
    #[serde(default)]
    pub stream_ids: Vec<(u32, u32)>,
    /// Could not be read during the analysis, but its IFO is intact: the
    /// queue copies it sector by sector and probes the copy (Task_41). Holds
    /// the plain-language reason; streams are unknown until then.
    #[serde(default)]
    pub rescue: Option<String>,
    /// The disc structure (IFO cells, MPLS segments) decided the flags; the
    /// UI then trusts them instead of its own length rules.
    #[serde(default)]
    pub structure_known: bool,
}

/// Robot facts of one MakeMKV title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MakemkvTitleInfo {
    pub name: Option<String>,
    pub size_bytes: u64,
    pub source: Option<String>,
}

/// Playlist facts of a Blu-ray title, read without keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlurayTitleInfo {
    pub playlist: u32,
    /// 1 = single angle.
    pub angles: u8,
    pub playitems: usize,
    /// Clip ids in play order.
    pub clips: Vec<String>,
    /// Playlist obfuscation verdict (Task_25).
    #[serde(default)]
    pub obfuscated: bool,
    /// Segments in play order (clip and byte-time range).
    #[serde(default)]
    pub segments: Vec<BluraySegment>,
}

/// One playlist segment: clip id and range in 90 kHz ticks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BluraySegment {
    pub clip: String,
    pub in_ticks: u32,
    pub out_ticks: u32,
}

/// How certain a playlist choice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObfuscationVerdict {
    Confirmed,
    Suspected,
    Alternative,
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
            bluray: None,
            needs_key: false,
            bdplus_risk: false,
            obfuscation: None,
            structural_risk: false,
            makemkv: None,
            transparent: false,
            stream_ids: Vec::new(),
            rescue: None,
            structure_known: false,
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
            bluray: None,
            needs_key: false,
            bdplus_risk: false,
            obfuscation: None,
            structural_risk: false,
            makemkv: None,
            transparent: false,
            stream_ids: Vec::new(),
            rescue: None,
            structure_known: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceAnalysis {
    /// `dvd`, `iso`, `bluray`, `bdav`, `avchd` or `files`.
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
    /// Empty filler titles of the authoring (no content, nothing to back up,
    /// no episode slot). Kept apart from `unreadable` so they are not taken
    /// for damage.
    #[serde(default)]
    pub empty: Vec<UnreadableTitle>,
    /// Disc title from the Blu-ray metadata (`bluray::meta_title`): a better
    /// search term than the volume label.
    #[serde(default)]
    pub meta_title: Option<String>,
    /// Disc id of a Blu-ray (not a secret).
    #[serde(default)]
    pub disc_id: Option<String>,
    /// True when at least one Blu-ray title is waiting for a key.
    #[serde(default)]
    pub needs_key: bool,
    /// BD+ state of this disc (`None` for non-Blu-ray sources).
    #[serde(default)]
    pub bdplus: Option<crate::bluray::bdplus::BdPlusState>,
    /// BD+ generation and date from the SVM header (Task_45).
    #[serde(default)]
    pub bdplus_code: Option<crate::bluray::bdplus::BdPlusCode>,
    /// 3D Blu-ray (MVC) detected: only the base view (2D) is archived.
    #[serde(default)]
    pub three_d: bool,
    /// Playlist obfuscation report (Task_25).
    #[serde(default)]
    pub obfuscation: Option<crate::bluray::obfuscation::ObfuscationReport>,
    /// MKB generation of the disc (Blu-ray only).
    #[serde(default)]
    pub mkb_version: Option<u16>,
    /// At least one title needed the fault-tolerant read (DVD structural protection).
    #[serde(default)]
    pub structural_protection: bool,
    /// UHD facts (only for UHD Blu-rays).
    #[serde(default)]
    pub uhd: Option<crate::bluray::uhd::UhdInfo>,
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

/// A DVD title that failed to probe but whose cells the IFO names: kept as
/// a title to copy sector by sector in the queue. `None` for failures a
/// sector copy cannot help (unknown data, broken IFO).
fn rescue_title(root: &Path, t: u32, e: &SourceError) -> Option<Title> {
    let reason = match e {
        SourceError::CopyProtected => {
            "Entschlüsselung beim Analysieren fehlgeschlagen. Der Titel wird beim Sichern Sektor für Sektor kopiert."
        }
        SourceError::StructuralProtection => {
            "Kopierschutz mit absichtlich defekten Stellen. Der Titel wird Sektor für Sektor kopiert, kurze Lücken sind möglich."
        }
        SourceError::Probe { message, .. } => {
            let m = message.to_lowercase();
            if m.contains("input/output error")
                || m.contains("i/o error")
                || m.contains("read error")
            {
                "Lesefehler, Disc evtl. verkratzt. Der Titel wird Sektor für Sektor gerettet, nur unlesbare Stellen fehlen."
            } else {
                return None;
            }
        }
        _ => return None,
    };
    crate::dvd::ifo::title_sectors(root, t).ok()?;
    let mut title = Title::empty(
        t,
        TitleInput::DvdTitle {
            path: root.to_path_buf(),
            title: t,
        },
    );
    title.duration_secs = crate::dvd::ifo::title_playback_ms(root, t).unwrap_or(0) as f64 / 1000.0;
    title.rescue = Some(reason.into());
    Some(title)
}

/// Probe a title's sector copy (`vob`) for its streams: the copy is read as
/// MPEG-PS, its own stream ids map the tracks. Number, flags, selection and
/// track choice of `title` stay.
pub fn reprobe_rescued(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    title: &Title,
    vob: &Path,
) -> Result<Title, SourceError> {
    let input = TitleInput::RescuedVob {
        path: vob.to_path_buf(),
        ids: Vec::new(),
    };
    let out = runner.run(&probe_command(ffprobe, &input))?;
    if !out.success() {
        return Err(SourceError::Probe {
            title: title.number,
            message: out.stderr.lines().last().unwrap_or("").trim().to_string(),
        });
    }
    let mut t = Title::from_probe(title.number, input, parse_probe(&out.stdout)?);
    let ids: Vec<(u32, u32)> = stream_pids(&out.stdout)
        .into_iter()
        .map(|(i, id)| (i, u32::from(id)))
        .collect();
    t.input = TitleInput::RescuedVob {
        path: vob.to_path_buf(),
        ids: ids.clone(),
    };
    t.stream_ids = ids;
    if t.duration_secs <= 0.0 {
        t.duration_secs = title.duration_secs;
    }
    t.flags = title.flags.clone();
    t.selected = title.selected;
    t.tracks = title.tracks.clone();
    Ok(t)
}

/// Probe a Blu-ray playlist again in its sector copy (`title.input` points at
/// the copied tree): streams and languages as in the analysis; number, flags,
/// selection and track choice stay.
pub fn reprobe_bluray_title(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    title: &Title,
) -> Result<Title, SourceError> {
    let TitleInput::BlurayTitle { path, playlist } = &title.input else {
        return Err(SourceError::Unsupported(format!("Titel {}", title.number)));
    };
    let (mut titles, mut warnings, mut unreadable) = (Vec::new(), Vec::new(), Vec::new());
    let langs = read_bluray_titles(
        path,
        &mut titles,
        &mut warnings,
        &mut unreadable,
        &mut |_, _| {},
        &CancelToken::new(),
    )?;
    let base = titles
        .into_iter()
        .find(|t| t.number == *playlist)
        .ok_or_else(|| SourceError::Probe {
            title: title.number,
            message: format!("Playlist {playlist:05} fehlt in der Kopie"),
        })?;
    let table = langs.get(playlist).map(Vec::as_slice).unwrap_or_default();
    let mut t = probe_bluray_title(runner, ffprobe, base, table).map_err(|(_, e, _, _)| e)?;
    t.number = title.number;
    t.flags = title.flags.clone();
    t.selected = title.selected;
    t.tracks = title.tracks.clone();
    t.obfuscation = title.obfuscation;
    t.bdplus_risk = title.bdplus_risk;
    t.rescue = None;
    Ok(t)
}

/// Entry for an empty filler title; `ms` is the playback time from the IFO.
pub fn empty_title(number: u32, ms: Option<u64>) -> UnreadableTitle {
    let time = ms
        .map(|ms| format!("{:.1} s, ", ms as f64 / 1000.0).replace('.', ","))
        .unwrap_or_default();
    UnreadableTitle {
        number,
        name: format!("Titel {number}"),
        reason: format!("Leerer Titel ({time}Fülldaten der Disc). Kein Inhalt, nichts zu sichern."),
    }
}

fn looks_empty(stderr: &str) -> bool {
    stderr.contains("looks empty") || stderr.contains("padding cells")
}

/// Explain a probe failure in plain language for the title list.
pub fn unreadable_reason(e: &SourceError) -> String {
    match e {
        SourceError::CopyProtected => {
            "Kopierschutz: Die Entschlüsselung dieses Titels ist fehlgeschlagen.".into()
        }
        SourceError::StructuralProtection => {
            "Strukturschutz (ARccOS/PuppetLock/RipGuard): Beschädigte Stellen werden übersprungen, der Titel kann Lücken haben.".into()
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
        && child_ci(dir, "VIDEO_TS.IFO").is_some_and(|p| p.is_file())
}

/// Root contains a `VIDEO_TS` folder with `VIDEO_TS.IFO` (case-insensitive).
fn is_video_ts_root(root: &Path) -> bool {
    child_ci(root, "VIDEO_TS")
        .is_some_and(|dir| child_ci(&dir, "VIDEO_TS.IFO").is_some_and(|ifo| ifo.is_file()))
}

/// Root contains a `DVD_RTAV` folder with `VR_MANGR.IFO` (case-insensitive).
fn is_dvd_vr_root(root: &Path) -> bool {
    child_ci(root, "DVD_RTAV")
        .is_some_and(|dir| child_ci(&dir, "VR_MANGR.IFO").is_some_and(|ifo| ifo.is_file()))
}

fn has_extension(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Child entry of `dir` matching `name` case-insensitively.
fn child_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let entry_name = e.file_name();
        entry_name
            .to_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
            .then(|| e.path())
    })
}

fn is_bdav_contents(dir: &Path) -> bool {
    dir.join("index.bdav").is_file()
        || (dir.join("PLAYLIST").is_dir() && dir.join("STREAM").is_dir())
}

/// Root of a BDAV tree, also when the user picked the `BDAV` folder itself.
fn bdav_root(path: &Path) -> Option<PathBuf> {
    if let Some(bdav) = child_ci(path, "BDAV")
        && is_bdav_contents(&bdav)
    {
        return Some(path.to_path_buf());
    }
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("BDAV"))
        && is_bdav_contents(path)
    {
        return Some(path.parent().unwrap_or(path).to_path_buf());
    }
    None
}

fn is_avchd_bdmv(bdmv: &Path) -> bool {
    child_ci(bdmv, "INDEX.BDM").is_some_and(|p| p.is_file())
}

/// Root of an AVCHD tree (BDMV with 8.3 `INDEX.BDM`).
fn avchd_root(path: &Path) -> Option<PathBuf> {
    if let Some(bdmv) = child_ci(path, "BDMV")
        && is_avchd_bdmv(&bdmv)
    {
        return Some(path.to_path_buf());
    }
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("BDMV"))
        && is_avchd_bdmv(path)
    {
        return Some(path.parent().unwrap_or(path).to_path_buf());
    }
    None
}

/// Classify a path the user picked.
pub fn detect_source(path: &Path) -> Result<SourceKind, SourceError> {
    if !path.exists() {
        return Err(SourceError::NotFound(path.to_path_buf()));
    }
    if path.is_file() {
        if has_extension(path, &["iso"]) {
            return match crate::bluray::iso_markers(path) {
                Some("dvd") => Ok(SourceKind::DvdIso {
                    path: path.to_path_buf(),
                }),
                Some("dvdvr") => Err(SourceError::DvdVr),
                Some("bluray") => Ok(SourceKind::BlurayIso {
                    path: path.to_path_buf(),
                }),
                _ => Err(SourceError::Unsupported(path.display().to_string())),
            };
        }
        if has_extension(path, &MEDIA_EXTENSIONS) {
            return Ok(SourceKind::MediaFiles {
                files: vec![path.to_path_buf()],
            });
        }
        return Err(SourceError::Unsupported(path.display().to_string()));
    }
    if let Some(root) = bdav_root(path) {
        return Ok(SourceKind::Bdav { root });
    }
    if let Some(root) = avchd_root(path) {
        return Ok(SourceKind::Avchd { root });
    }
    if is_video_ts_dir(path) {
        let root = path.parent().unwrap_or(path).to_path_buf();
        return Ok(SourceKind::DvdFolder { root });
    }
    if crate::bluray::is_bluray_folder(path) {
        let root = if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("BDMV"))
        {
            path.parent().unwrap_or(path).to_path_buf()
        } else {
            path.to_path_buf()
        };
        return Ok(SourceKind::BlurayFolder { root });
    }
    if is_video_ts_root(path) {
        return Ok(SourceKind::DvdFolder {
            root: path.to_path_buf(),
        });
    }
    if is_dvd_vr_root(path) {
        return Ok(SourceKind::DvdVr {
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

fn structural_warning(number: u32) -> String {
    format!(
        "Titel {number}: Strukturschutz erkannt (ARccOS/PuppetLock/RipGuard) – beschädigte Stellen werden übersprungen, der Titel kann Lücken haben."
    )
}

/// Reason text when a Blu-ray cannot be probed at all.
fn blocking_reason(state: &crate::bluray::aacs::DiscKeyState) -> Option<BlurayProtectionReason> {
    use crate::bluray::aacs::DiscKeyState as S;
    match state {
        S::Unencrypted | S::KeyPresent { .. } => None,
        S::KeyMissing => Some(BlurayProtectionReason::MissingKey),
        S::NoKeydb => Some(BlurayProtectionReason::NoKeydb),
        S::AacsUnavailable => Some(BlurayProtectionReason::AacsUnavailable),
        S::Corrupt(_) => Some(BlurayProtectionReason::Generic),
    }
}

/// Guess the reason from an FFmpeg error; `Generic` when nothing matches.
fn protection_reason(stderr: &str) -> BlurayProtectionReason {
    let s = stderr.to_lowercase();
    if s.contains("revoked") || s.contains("host cert") {
        BlurayProtectionReason::HostCertRevoked
    } else if s.contains("install and configure libaacs") {
        // FFmpeg's own wording when libbluray could not load libaacs.
        BlurayProtectionReason::AacsUnavailable
    } else if s.contains("libaacs can't decrypt") {
        // libaacs is there but has no key for this disc.
        BlurayProtectionReason::MissingKey
    } else if s.contains("bus encryption") || s.contains("bus_encryption") {
        BlurayProtectionReason::BusEncryption
    } else if s.contains("bd+") || s.contains("bdplus") || s.contains("bdsvm") {
        BlurayProtectionReason::BdPlusMissing
    } else {
        BlurayProtectionReason::Generic
    }
}

/// Language per PID from the playlist's stream table.
type PlaylistLangs = Vec<(u16, String)>;

/// Probe one Blu-ray playlist; AACS errors are retried exactly once.
///
/// FFmpeg sees a bare transport stream behind `bluray:`: no chapters and no
/// language tags. The chapters of the playlist are kept, and streams without
/// a language get the one the playlist names for their PID. The length stays
/// the probed one: a playlist can claim more than its streams hold.
/// Failed playlist probe: title, error, protection reason, and whether it was a
/// plain read error (scratches) that a copy of the stream files may get past.
type BlurayProbeError = (u32, SourceError, BlurayProtectionReason, bool);

fn is_read_error(stderr: &str) -> bool {
    let m = stderr.to_lowercase();
    m.contains("input/output error") || m.contains("i/o error") || m.contains("read error")
}

fn probe_bluray_title(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    base: Title,
    langs: &[(u16, String)],
) -> Result<Title, BlurayProbeError> {
    let number = base.number;
    let input = base.input.clone();
    let mut last = SourceError::Probe {
        title: number,
        message: String::new(),
    };
    for attempt in 0..2 {
        let command =
            crate::bluray::aacs::with_support(probe_command_css(ffprobe, &input, None), ffprobe);
        let out = runner.run(&command).map_err(|e| {
            (
                number,
                SourceError::Process(e),
                BlurayProtectionReason::Generic,
                false,
            )
        })?;
        if out.success() {
            let p = parse_probe(&out.stdout)
                .map_err(|e| (number, e, BlurayProtectionReason::Generic, false))?;
            let mut title = Title::from_probe(number, input, p);
            if title.chapters.is_empty() {
                title.chapters = base.chapters;
            }
            let pids = stream_pids(&out.stdout);
            let playlist_lang = |index: u32| {
                let (_, pid) = pids.iter().find(|(i, _)| *i == index)?;
                let (_, lang) = langs.iter().find(|(p, _)| p == pid)?;
                Some(normalize_lang(Some(lang))).filter(|l| l != "und")
            };
            for a in title.audio.iter_mut().filter(|a| a.lang == "und") {
                if let Some(lang) = playlist_lang(a.stream_index) {
                    a.lang = lang;
                }
            }
            for sub in title.subtitles.iter_mut().filter(|s| s.lang == "und") {
                if let Some(lang) = playlist_lang(sub.stream_index) {
                    sub.lang = lang;
                }
            }
            title.bluray = base.bluray;
            title.needs_key = false;
            title.bdplus_risk = base.bdplus_risk;
            title.obfuscation = base.obfuscation;
            return Ok(title);
        }
        let stderr = out.stderr.clone();
        last = SourceError::Probe {
            title: number,
            message: crate::bluray::aacs::last_error(&stderr),
        };
        if !looks_copy_protected(&stderr) {
            let read = is_read_error(&stderr);
            return Err((number, last, BlurayProtectionReason::Generic, read));
        }
        if attempt == 1 {
            return Err((number, last, protection_reason(&stderr), false));
        }
    }
    Err((number, last, BlurayProtectionReason::Generic, false))
}

/// Probe one title; CSS discs get decryption fallbacks, then one fault-tolerant
/// attempt for structural protection.
fn probe_title(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    number: u32,
    input: TitleInput,
) -> Result<Title, SourceError> {
    let is_dvd = matches!(input, TitleInput::DvdTitle { .. });
    let retries: Vec<crate::dvd::DvdRetry> = if is_dvd {
        std::iter::once(crate::dvd::DvdRetry::Default)
            .chain(crate::dvd::DvdRetry::fallbacks())
            .collect()
    } else {
        vec![crate::dvd::DvdRetry::Default]
    };
    let mut protected = false;
    let mut structural = false;
    for retry in retries {
        let out = runner.run(&probe_command_retry(ffprobe, &input, retry))?;
        if out.success() {
            let mut title = Title::from_probe(number, input, parse_probe(&out.stdout)?);
            title.stream_ids = stream_pids(&out.stdout)
                .into_iter()
                .map(|(i, id)| (i, u32::from(id)))
                .collect();
            title.css_method = retry.css_method();
            title.structural_risk = retry.is_fault_tolerant();
            return Ok(title);
        }
        if is_dvd && looks_empty(&out.stderr) {
            return Err(SourceError::EmptyTitle(number));
        }
        let issue = crate::drives::classify_read_error(&out.stderr);
        protected |= issue == crate::drives::ReadIssue::CopyProtected;
        structural |= crate::drives::has_structural_markers(&out.stderr);
        if !protected && !structural {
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
    }
    if protected {
        Err(SourceError::CopyProtected)
    } else if structural {
        Err(SourceError::StructuralProtection)
    } else {
        Err(SourceError::Probe {
            title: number,
            message: String::new(),
        })
    }
}

/// Drive letter of a root (`E:`), or the first drive MakeMKV reports.
fn make_mkv_index(events: &[crate::bluray::makemkv::RobotEvent], root: &Path) -> Option<u32> {
    let letter = root
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .filter(|l| l.ends_with(':'));
    if let Some(letter) = &letter
        && let Some(i) = crate::bluray::makemkv::drive_index(events, letter)
    {
        return Some(i);
    }
    events.iter().find_map(|e| match e {
        crate::bluray::makemkv::RobotEvent::Drive { index, .. } => Some(*index),
        _ => None,
    })
}

/// `DRV`/`MSG` listing of all drives (disc index 9999); with a reported drive,
/// the SDF status from `makemkvcon f -d <letter> --info` is added first. Errors
/// of the SDF call are ignored.
fn libredrive_events(
    runner: &dyn ProcessRunner,
    exe: &Path,
    root: &Path,
) -> Vec<crate::bluray::makemkv::RobotEvent> {
    use crate::bluray::makemkv::{self, RobotEvent};
    let listing = runner
        .run(&makemkv::info_command(exe, 9999))
        .map(|out| makemkv::parse_robot(&out.stdout))
        .unwrap_or_default();
    let mut events = Vec::new();
    let letter = make_mkv_index(&listing, root).and_then(|index| {
        listing.iter().find_map(|e| match e {
            RobotEvent::Drive {
                index: i, letter, ..
            } if *i == index => Some(letter.clone()),
            _ => None,
        })
    });
    if let Some(letter) = letter
        && let Ok(out) = runner.run(&makemkv::drive_info_command(exe, &letter))
        && out.success()
    {
        events.extend(makemkv::plain_events(&out.stdout));
    }
    events.extend(listing);
    events
}

/// Transparent fallback through already decrypted segments (Task_31).
///
/// Returns `None` unless the first segment is readable and at least one title
/// can be built completely; a single missing segment drops its title.
fn analyze_transparent(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    root: &Path,
    base: &[Title],
    bd_risk: bool,
) -> Option<(Vec<Title>, Vec<UnreadableTitle>, Vec<String>)> {
    let first = segment_files(root, base.first()?.bluray.as_ref()?)?;
    let probe = runner
        .run(&crate::source::probe::probe_command(
            ffprobe,
            &TitleInput::File {
                path: first[0].clone(),
            },
        ))
        .ok()?;
    if !probe.success() {
        return None;
    }
    let mut readable = Vec::new();
    let mut failed = Vec::new();
    for title in base {
        let Some(files) = title.bluray.as_ref().and_then(|b| segment_files(root, b)) else {
            failed.push(UnreadableTitle {
                number: title.number,
                name: format!("Playlist {:05}", title.number),
                reason: "Ein Segment der Playlist fehlt.".into(),
            });
            continue;
        };
        match probe_title(
            runner,
            ffprobe,
            title.number,
            TitleInput::BluraySegments { files },
        ) {
            Ok(mut t) => {
                t.bluray = title.bluray.clone();
                t.bdplus_risk = bd_risk;
                t.chapters.clear();
                t.transparent = true;
                readable.push(t);
            }
            Err(e) => failed.push(UnreadableTitle {
                number: title.number,
                name: format!("Playlist {:05}", title.number),
                reason: unreadable_reason(&e),
            }),
        }
    }
    if readable.is_empty() {
        return None;
    }
    Some((
        readable,
        failed,
        vec![
            "Transparent gelesen: ein Hintergrund-Entschlüsseler macht die Disc bereits lesbar."
                .into(),
            "Transparent gelesen: Kapitelmarken entfallen, die Laufzeit bleibt.".into(),
        ],
    ))
}

/// Existing stream files of a playlist, in play order (consecutive duplicates once).
fn segment_files(root: &Path, info: &BlurayTitleInfo) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut last = "";
    for clip in &info.clips {
        if clip == last {
            continue;
        }
        last = clip;
        let path = root
            .join(crate::bluray::STREAM_DIR)
            .join(format!("{clip}.m2ts"));
        if !path.is_file() {
            return None;
        }
        files.push(path);
    }
    (!files.is_empty()).then_some(files)
}

/// UHD facts of a disc; the KEYDB is found like libaacs finds it.
fn read_uhd_info(root: &Path, options: &AnalyzeOptions) -> Option<crate::bluray::uhd::UhdInfo> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let programdata = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
    crate::bluray::uhd::inspect_resolved(
        root,
        options.keydb.as_deref(),
        appdata.as_deref(),
        programdata.as_deref(),
    )
}

fn read_uhd_iso_info(
    image: &Path,
    options: &AnalyzeOptions,
) -> Option<crate::bluray::uhd::UhdInfo> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let programdata = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
    crate::bluray::uhd::inspect_iso_resolved(
        image,
        options.keydb.as_deref(),
        appdata.as_deref(),
        programdata.as_deref(),
    )
}

/// libbluray loads `libbdplus.dll` from the folder of the FFmpeg binaries.
fn has_bdplus_dll(ffprobe: &Path) -> bool {
    let dirs: Vec<&Path> = ffprobe.parent().into_iter().collect();
    crate::bluray::find_dll(&[crate::bluray::BDPLUS_DLL], &dirs).is_some()
}

/// Analyse through MakeMKV; caller guarantees a folder and a binary.
fn analyze_makemkv(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    root: &Path,
    exe: &Path,
    rules: &FlagRules,
    uhd: Option<crate::bluray::uhd::UhdInfo>,
) -> Result<crate::source::SourceAnalysis, SourceError> {
    use crate::bluray::makemkv::{self, Makemkv, RobotEvent};

    let m = Makemkv {
        exe: exe.to_path_buf(),
    };
    let listing = runner.run(&makemkv::info_command(exe, 9999))?;
    let drives = makemkv::parse_robot(&listing.stdout);
    let index = make_mkv_index(&drives, root)
        .ok_or(SourceError::Makemkv("MakeMKV meldet kein Laufwerk.".into()))?;
    let events: Vec<RobotEvent> =
        makemkv::info(runner, &m, index).map_err(|e| SourceError::Makemkv(e.to_string()))?;
    let mut titles = makemkv::titles(&events, index, exe);
    if titles.is_empty() {
        return Err(SourceError::Makemkv(
            "MakeMKV hat keine Titel gemeldet.".into(),
        ));
    }
    flag_titles(&mut titles, rules);

    let info = crate::bluray::inspect(root);
    let bdplus_dll = has_bdplus_dll(ffprobe);
    let bd_state = crate::bluray::bdplus::state(
        root,
        &std::env::var_os("APPDATA")
            .map(|a| PathBuf::from(a).join("bdplus"))
            .unwrap_or_default(),
        bdplus_dll,
    );
    let mut warnings = vec!["Über MakeMKV entschlüsselt.".into()];
    if info.aacs {
        warnings.push("AACS-verschlüsselte Blu-ray erkannt.".into());
    }

    Ok(SourceAnalysis {
        kind: "bluray".into(),
        name: display_name(root),
        path: root.to_path_buf(),
        titles,
        warnings,
        unreadable: Vec::new(),
        empty: Vec::new(),
        meta_title: None,
        disc_id: info.disc_id,
        needs_key: false,
        bdplus: Some(bd_state),
        bdplus_code: crate::bluray::bdplus::code_from_disc(root),
        three_d: crate::bluray::inspect(root).is_3d,
        obfuscation: None,
        mkb_version: info.mkb_version,
        structural_protection: false,
        uhd,
    })
}

fn display_name(path: &Path) -> String {
    path.file_stem()
        .or_else(|| path.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Playlist segments as structure (clip id in the high bits, 45 kHz ticks in
/// the low ones), for duplicate and "play all" detection like DVD cells.
/// Empty on obfuscated discs: decoy playlists reuse the real clips, there
/// the obfuscation verdict (Task_25) decides.
fn bluray_structure(titles: &[Title]) -> Structure {
    let obfuscated = titles
        .iter()
        .any(|t| t.obfuscation.is_some() || t.bluray.as_ref().is_some_and(|b| b.obfuscated));
    if obfuscated {
        return Structure::new();
    }
    titles
        .iter()
        .filter_map(|t| {
            let b = t.bluray.as_ref()?;
            let segs: Option<Vec<(u64, u64)>> = b
                .segments
                .iter()
                .map(|s| {
                    let clip: u64 = s.clip.parse().ok()?;
                    let base = clip << 32;
                    Some((base + u64::from(s.in_ticks), base + u64::from(s.out_ticks)))
                })
                .collect();
            segs.filter(|v| !v.is_empty()).map(|v| (t.number, v))
        })
        .collect()
}

/// Blu-ray playlist numbers are often not in broadcast order: titles inside
/// the single "play all" playlist follow its segment order, all others keep
/// their place after them. Nothing changes without exactly one play all.
fn order_by_play_all(titles: &mut [Title], structure: &Structure) {
    let mut all = titles
        .iter()
        .filter(|t| t.flags.contains(&TitleFlag::PlayAll))
        .filter_map(|t| structure.get(&t.number));
    let (Some(order), None) = (all.next(), all.next()) else {
        return;
    };
    let order = order.clone();
    let pos = |t: &Title| -> usize {
        structure
            .get(&t.number)
            .and_then(|segs| segs.first())
            .filter(|_| !t.flags.contains(&TitleFlag::PlayAll))
            .and_then(|first| order.iter().position(|s| s == first))
            .unwrap_or(usize::MAX)
    };
    titles.sort_by_key(|t| (pos(t), t.number));
}

/// Enumerate `BDMV/PLAYLIST/*.mpls` into titles, without any decryption.
///
/// Returns the stream languages of each playlist (by playlist number), which
/// the probe cannot see.
fn read_bluray_titles(
    root: &Path,
    titles: &mut Vec<Title>,
    warnings: &mut Vec<String>,
    unreadable: &mut Vec<UnreadableTitle>,
    progress: &mut dyn FnMut(u32, u32),
    cancel: &CancelToken,
) -> Result<std::collections::HashMap<u32, PlaylistLangs>, SourceError> {
    use crate::bluray::mpls::Mpls;

    let mut langs = std::collections::HashMap::new();
    let dir = root.join(crate::bluray::PLAYLIST_DIR);
    if !dir.is_dir() {
        warnings.push("Keine Playlist-Daten gefunden – Titel folgen nach dem Öffnen.".into());
        return Ok(langs);
    }
    let mut files: Vec<(u32, PathBuf)> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("mpls") || e.eq_ignore_ascii_case("mpl")
                })
        })
        .filter_map(|p| Some((p.file_stem()?.to_str()?.parse::<u32>().ok()?, p)))
        .collect();
    files.sort_by_key(|(n, _)| *n);
    let total = files.len() as u32;

    for (i, (number, file)) in files.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(SourceError::Cancelled);
        }
        let parsed: Result<Mpls, String> = match std::fs::read(file) {
            Ok(bytes) => crate::bluray::mpls::parse_mpls(&bytes).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match parsed {
            Err(reason) => {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("{number:05}.mpls"));
                warnings.push(format!("Playlist {number:05} ist unlesbar: {reason}"));
                unreadable.push(UnreadableTitle {
                    number: *number,
                    name,
                    reason: format!("Playlist nicht lesbar: {reason}"),
                });
            }
            Ok(p) => {
                // Every playitem repeats the table; the first one names the streams.
                let table: PlaylistLangs = p
                    .playitems
                    .first()
                    .map(|item| {
                        item.streams
                            .iter()
                            .map(|s| (s.pid, s.lang.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                langs.insert(*number, table);
                titles.push(bluray_title(*number, root, p));
            }
        }
        progress(i as u32 + 1, total);
    }
    Ok(langs)
}

/// Playlists FFmpeg lists when it opens a disc without `-playlist`, as
/// `(number, seconds)` in listing order. The lines look like
/// `[bluray @ 0x…] playlist 00800.mpls (1:23:45)`; libbluray only reports
/// playlists of three minutes and more and skips repeats.
pub fn parse_bluray_listing(stderr: &str) -> Vec<(u32, f64)> {
    let mut listed: Vec<(u32, f64)> = Vec::new();
    for line in stderr.lines() {
        let Some((_, rest)) = line.split_once("] playlist ") else {
            continue;
        };
        let Some((name, time)) = rest.split_once(".mpls (") else {
            continue;
        };
        let Ok(number) = name.trim().parse::<u32>() else {
            continue;
        };
        let parts: Vec<&str> = time.trim_end().trim_end_matches(')').split(':').collect();
        let [h, m, sec] = parts.as_slice() else {
            continue;
        };
        let (Ok(h), Ok(m), Ok(sec)) = (h.parse::<f64>(), m.parse::<f64>(), sec.parse::<f64>())
        else {
            continue;
        };
        if !listed.iter().any(|(n, _)| *n == number) {
            listed.push((number, h * 3600.0 + m * 60.0 + sec));
        }
    }
    listed
}

/// What an image yielded: readable titles, titles that failed, notes on them.
struct ImageTitles {
    titles: Vec<Title>,
    unreadable: Vec<UnreadableTitle>,
    warnings: Vec<String>,
}

/// Titles of a Blu-ray image. The image cannot be read like a folder, so the
/// playlists come from FFmpeg's listing and every one is probed.
fn read_bluray_image(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    image: &Path,
    progress: &mut dyn FnMut(u32, u32),
    cancel: &CancelToken,
) -> Result<ImageTitles, SourceError> {
    let mut titles = Vec::new();
    let mut unreadable = Vec::new();
    let mut warnings = Vec::new();
    let mut url = OsString::from("bluray:");
    url.push(image);
    let command = crate::bluray::aacs::with_support(
        crate::process::CommandSpec::new(ffprobe)
            .args(["-hide_banner", "-v", "info"])
            .arg(url),
        ffprobe,
    );
    // Opening ends with an error when no stream is asked for; only the log counts.
    let out = runner.run(&command)?;
    let listed = parse_bluray_listing(&out.stderr);
    if listed.is_empty() {
        return Err(if looks_copy_protected(&out.stderr) {
            SourceError::BlurayProtected {
                disc_id: None,
                reason: protection_reason(&out.stderr),
            }
        } else {
            SourceError::BlurayImage(crate::bluray::aacs::last_error(&out.stderr))
        });
    }
    let total = listed.len() as u32;
    let mut first_reason = None;
    for (i, (playlist, duration)) in listed.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(SourceError::Cancelled);
        }
        let mut base = Title::empty(
            playlist,
            TitleInput::BlurayTitle {
                path: image.to_path_buf(),
                playlist,
            },
        );
        base.duration_secs = duration;
        match probe_bluray_title(runner, ffprobe, base, &[]) {
            Ok(t) => titles.push(t),
            Err((number, e, reason, _)) => {
                first_reason.get_or_insert(reason);
                warnings.push(format!(
                    "Titel {number}: {}",
                    bluray_protected_message(None, &reason)
                ));
                unreadable.push(UnreadableTitle {
                    number,
                    name: format!("Playlist {number:05}"),
                    reason: unreadable_reason(&e),
                });
            }
        }
        progress(i as u32 + 1, total);
    }
    if titles.is_empty() {
        return Err(SourceError::BlurayProtected {
            disc_id: None,
            reason: first_reason.unwrap_or(BlurayProtectionReason::Generic),
        });
    }
    Ok(ImageTitles {
        titles,
        unreadable,
        warnings,
    })
}

fn bluray_title(number: u32, root: &Path, p: crate::bluray::mpls::Mpls) -> Title {
    use crate::bluray::mpls::StreamKind;

    let duration = p.duration_secs();
    let starts: Vec<f64> = p.chapter_secs().collect();
    let chapters = starts
        .iter()
        .enumerate()
        .map(|(i, s)| Chapter {
            start_secs: *s,
            end_secs: starts.get(i + 1).copied().unwrap_or(duration),
            title: None,
        })
        .collect();

    let streams = || p.playitems.iter().flat_map(|pi| pi.streams.iter());
    let audio = streams()
        .filter(|s| s.kind == StreamKind::Audio)
        .enumerate()
        .map(|(i, s)| AudioTrack {
            stream_index: i as u32,
            codec: "unbekannt".into(),
            lang: s.lang.clone(),
            channels: 0,
            title: None,
        })
        .collect();
    let subtitles = streams()
        .filter(|s| s.kind == StreamKind::Subtitle)
        .enumerate()
        .map(|(i, s)| SubtitleTrack {
            stream_index: i as u32,
            codec: "unbekannt".into(),
            lang: s.lang.clone(),
            forced: false,
            title: None,
        })
        .collect();
    let mut clips: Vec<String> = p.playitems.iter().map(|i| i.clip_id.clone()).collect();
    clips.dedup();

    let mut title = Title::empty(
        number,
        TitleInput::BlurayTitle {
            path: root.to_path_buf(),
            playlist: number,
        },
    );
    title.duration_secs = duration;
    title.chapters = chapters;
    title.audio = audio;
    title.subtitles = subtitles;
    title.bluray = Some(BlurayTitleInfo {
        playlist: number,
        angles: p.playitems.iter().map(|i| i.angles).max().unwrap_or(1),
        playitems: p.playitems.len(),
        clips,
        obfuscated: false,
        segments: p
            .playitems
            .iter()
            .map(|i| BluraySegment {
                clip: i.clip_id.clone(),
                in_ticks: i.in_ticks,
                out_ticks: i.out_ticks,
            })
            .collect(),
    });
    title
}

/// Analyze a source: enumerate titles, probe each, flag unimportant ones.
/// `progress(done, total)` is called after each title (`total` = 0 if unknown).
/// Shown once when a 3D disc is analysed (Task_47).
const THREE_D_WARNING: &str = "3D-Blu-ray (MVC) erkannt: archiviert wird nur die Basis-View (2D). Für den 3D-Track das MakeMKV-Backend nutzen (erzeugt zwei Videospuren).";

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

/// AVCHD: try the normal Blu-ray playlist path first; camcorder clips shorter
/// than 180 s (FFmpeg's `bluray:` filters those out) fall back to the clip
/// sequence in `BDMV/STREAM`.
fn analyze_avchd(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    root: &Path,
    progress: &mut dyn FnMut(u32, u32),
    cancel: &CancelToken,
    rules: &FlagRules,
) -> Result<SourceAnalysis, SourceError> {
    const MIN_CLIP_SECS: f64 = 180.0;

    let mut warnings = Vec::new();
    let mut unreadable = Vec::new();
    let mut base_titles = Vec::new();
    let langs = read_bluray_titles(
        root,
        &mut base_titles,
        &mut warnings,
        &mut unreadable,
        progress,
        cancel,
    )?;
    let total = base_titles.len() as u32;
    let mut titles = Vec::new();
    for (i, base) in base_titles.into_iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(SourceError::Cancelled);
        }
        let table = langs
            .get(&base.number)
            .map(Vec::as_slice)
            .unwrap_or_default();
        match probe_bluray_title(runner, ffprobe, base, table) {
            Ok(t) => titles.push(t),
            Err((number, e, reason, _)) => {
                warnings.push(format!(
                    "Titel {number}: {}",
                    bluray_protected_message(None, &reason)
                ));
                unreadable.push(UnreadableTitle {
                    number,
                    name: format!("Playlist {number:05}"),
                    reason: unreadable_reason(&e),
                });
            }
        }
        progress(i as u32 + 1, total);
    }
    if !titles.is_empty() && titles.iter().any(|t| t.duration_secs >= MIN_CLIP_SECS) {
        flags::flag_titles_with_structure(&mut titles, rules, &Structure::new());
        for t in &titles {
            warnings.extend(crate::encode::uhd_warnings(t));
        }
        return Ok(SourceAnalysis {
            kind: "avchd".into(),
            name: display_name(root),
            path: root.to_path_buf(),
            titles,
            warnings,
            unreadable,
            empty: Vec::new(),
            meta_title: crate::bluray::meta_title(root),
            disc_id: None,
            needs_key: false,
            bdplus: None,
            bdplus_code: None,
            three_d: false,
            obfuscation: None,
            mkb_version: None,
            structural_protection: false,
            uhd: None,
        });
    }

    if cancel.is_cancelled() {
        return Err(SourceError::Cancelled);
    }
    let clips = crate::bluray::bdav::clips(root);
    if clips.is_empty() {
        return Err(SourceError::BdavNoClips);
    }
    let mut title = probe_title(
        runner,
        ffprobe,
        1,
        TitleInput::BluraySegments { files: clips },
    )?;
    title.chapters.clear();
    let mut titles = vec![title];
    flags::flag_titles_with_structure(&mut titles, rules, &Structure::new());
    progress(1, 1);
    Ok(SourceAnalysis {
        kind: "avchd".into(),
        name: display_name(root),
        path: root.to_path_buf(),
        titles,
        warnings: vec![crate::bluray::bdav::AVCHD_WARNING.into()],
        unreadable: Vec::new(),
        empty: Vec::new(),
        meta_title: None,
        disc_id: None,
        needs_key: false,
        bdplus: None,
        bdplus_code: None,
        three_d: false,
        obfuscation: None,
        mkb_version: None,
        structural_protection: false,
        uhd: None,
    })
}

/// Extra inputs for analysis (key database location, BD+ material).
#[derive(Debug, Clone)]
pub struct AnalyzeOptions {
    /// KEYDB path from the settings; `None` uses the environment.
    pub keydb: Option<PathBuf>,
    /// BD+ material folder (`%APPDATA%\bdplus`); `None` uses the environment.
    pub bdplus_dir: Option<PathBuf>,
    /// Allow BD+ titles without VM/tables (settings, default `true`).
    pub allow_bdplus_risk: bool,
    /// Remembered playlist choices; `None` uses `%APPDATA%\bluray`.
    pub overrides_path: Option<PathBuf>,
    /// Decryption backend (settings).
    pub backend: crate::bluray::makemkv::Backend,
    /// Found `makemkvcon`; `None` = not installed.
    pub makemkv_exe: Option<PathBuf>,
    /// Running background decrypters (Task_31); empty = none.
    pub decrypters: Vec<crate::bluray::decrypter::Decrypter>,
}

impl Default for AnalyzeOptions {
    fn default() -> Self {
        Self {
            keydb: None,
            bdplus_dir: None,
            allow_bdplus_risk: true,
            overrides_path: None,
            backend: crate::bluray::makemkv::Backend::Auto,
            makemkv_exe: None,
            decrypters: Vec::new(),
        }
    }
}

impl AnalyzeOptions {
    pub fn with_defaults() -> Self {
        Self::default()
    }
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
    analyze_source_options(
        runner,
        ffprobe,
        path,
        progress,
        cancel,
        rules,
        &AnalyzeOptions::default(),
    )
}

/// Full analysis with rules and options (KEYDB override).
pub fn analyze_source_options(
    runner: &dyn ProcessRunner,
    ffprobe: &Path,
    path: &Path,
    progress: &mut dyn FnMut(u32, u32),
    cancel: &CancelToken,
    rules: &FlagRules,
    options: &AnalyzeOptions,
) -> Result<SourceAnalysis, SourceError> {
    let kind = detect_source(path)?;
    if let SourceKind::BlurayFolder { root } | SourceKind::BlurayIso { path: root } = &kind {
        let mut warnings = Vec::new();
        let mut unreadable = Vec::new();
        let mut titles = Vec::new();
        let mut disc_id = None;
        let mut needs_key = false;
        let mut bdplus = None;
        let mut bdplus_code = None;
        let mut three_d = false;
        let mut obfuscation = None;
        let mut mkb_version = None;
        let mut uhd_info = None;
        let folder = matches!(kind, SourceKind::BlurayFolder { .. });
        if options.backend == crate::bluray::makemkv::Backend::Makemkv {
            if folder && let Some(exe) = options.makemkv_exe.as_deref() {
                let uhd = read_uhd_info(root, options);
                return analyze_makemkv(runner, ffprobe, root, exe, rules, uhd);
            }
            warnings.push(if folder {
                "MakeMKV ist nicht eingerichtet – nutze den freien Weg.".into()
            } else {
                "MakeMKV öffnet keine ISO-Abbilder – nutze FFmpeg.".into()
            });
        }
        if matches!(kind, SourceKind::BlurayIso { .. }) {
            warnings.push(
                "ISO: Aufgelistet werden nur Playlists ab drei Minuten Laufzeit; Kapitel und Sprachen kennt nur der Disc-Ordner."
                    .into(),
            );
            if let Some(info) = crate::bluray::inspect_iso(root) {
                mkb_version = info.mkb_version;
                bdplus_code = info.bdplus_code;
                three_d = info.is_3d;
                disc_id = info.disc_id.clone();
                if info.aacs {
                    warnings.push("AACS-verschlüsselte Blu-ray erkannt.".into());
                }
                if info.bdplus {
                    warnings.push("BD+ erkannt.".into());
                }
                if let Some(note) = info
                    .bdplus_code
                    .as_ref()
                    .and_then(crate::bluray::bdplus::generation_note)
                {
                    warnings.push(note);
                }
                if let Some(hint) = crate::bluray::uhd::v82_hint(info.mkb_version) {
                    warnings.push(hint);
                }
                if three_d {
                    warnings.push(THREE_D_WARNING.to_string());
                }
                let prepared = crate::bluray::aacs::prepare_iso(
                    root,
                    info.disc_id.clone(),
                    ffprobe,
                    options.keydb.as_deref(),
                );
                let blocked = blocking_reason(&prepared.state);
                if let Some(reason) = blocked {
                    needs_key = true;
                    warnings.push(bluray_protected_message(disc_id.as_deref(), &reason));
                }
                let bdplus_dir = options.bdplus_dir.clone().or_else(|| {
                    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("bdplus"))
                });
                let bd_state = crate::bluray::bdplus::state_known(
                    info.bdplus,
                    bdplus_dir.as_deref().unwrap_or(Path::new("")),
                    has_bdplus_dll(ffprobe),
                );
                bdplus = Some(bd_state);
                if bd_state == crate::bluray::bdplus::BdPlusState::NeededButUnavailable {
                    if !options.allow_bdplus_risk && blocked.is_none() {
                        return Err(SourceError::BlurayProtected {
                            disc_id,
                            reason: BlurayProtectionReason::BdPlusMissing,
                        });
                    }
                    warnings.push(
                        "BD+ erkannt, aber VM oder Konvertierungstabellen fehlen – das Bild kann Fehler haben."
                            .into(),
                    );
                }
                if let Some(u) = read_uhd_iso_info(root, options) {
                    if u.bus_encryption_risk
                        || (!u.unit_keys_known
                            && u.libredrive != crate::bluray::uhd::LibreDriveState::Enabled)
                    {
                        return Err(SourceError::BlurayProtected {
                            disc_id,
                            reason: BlurayProtectionReason::BusEncryption,
                        });
                    }
                    warnings.push("UHD-Blu-ray erkannt (experimentell).".into());
                    uhd_info = Some(u);
                }
            } else {
                warnings.push(
                    "ISO: Schutzmerkmale nicht lesbar (kein Blu-ray-UDF-Abbild) – Schlüssel und BD+ werden erst beim Öffnen des Images geprüft."
                        .into(),
                );
            }
            let image = match read_bluray_image(runner, ffprobe, root, progress, cancel) {
                Ok(image) => image,
                Err(SourceError::BlurayProtected {
                    disc_id: None,
                    reason,
                }) => {
                    return Err(SourceError::BlurayProtected { disc_id, reason });
                }
                Err(e) => return Err(e),
            };
            titles = image.titles;
            unreadable = image.unreadable;
            warnings.extend(image.warnings);
            flag_titles(&mut titles, rules);
            for t in &titles {
                warnings.extend(crate::encode::uhd_warnings(t));
            }
        } else {
            let info = crate::bluray::inspect(root);
            mkb_version = info.mkb_version;
            bdplus_code = info.bdplus_code;
            three_d = info.is_3d;
            if info.aacs {
                warnings.push("AACS-verschlüsselte Blu-ray erkannt.".into());
            }
            if info.bdplus {
                warnings.push("BD+ erkannt.".into());
            }
            if let Some(note) = info
                .bdplus_code
                .as_ref()
                .and_then(crate::bluray::bdplus::generation_note)
            {
                warnings.push(note);
            }
            if let Some(hint) = crate::bluray::uhd::v82_hint(info.mkb_version) {
                warnings.push(hint);
            }
            if three_d {
                warnings.push(THREE_D_WARNING.to_string());
            }
            if let Some(mut u) = read_uhd_info(root, options) {
                if let Some(exe) = options.makemkv_exe.as_deref()
                    && folder
                {
                    u.libredrive =
                        crate::bluray::uhd::libredrive_state(&libredrive_events(runner, exe, root));
                }
                if (u.bus_encryption_risk
                    || u.libredrive == crate::bluray::uhd::LibreDriveState::Enabled)
                    && options.backend != crate::bluray::makemkv::Backend::Libbluray
                    && let Some(exe) = options.makemkv_exe.as_deref()
                    && folder
                {
                    let mut a = analyze_makemkv(runner, ffprobe, root, exe, rules, Some(u))?;
                    a.warnings
                        .push("UHD: über MakeMKV entschlüsselt (experimentell).".into());
                    return Ok(a);
                }
                if u.bus_encryption_risk
                    || (!u.unit_keys_known
                        && u.libredrive != crate::bluray::uhd::LibreDriveState::Enabled)
                {
                    return Err(SourceError::BlurayProtected {
                        disc_id: info.disc_id,
                        reason: BlurayProtectionReason::BusEncryption,
                    });
                }
                warnings.push("UHD-Blu-ray erkannt (experimentell).".into());
                uhd_info = Some(u);
            }
            let playlist_langs = read_bluray_titles(
                root,
                &mut titles,
                &mut warnings,
                &mut unreadable,
                progress,
                cancel,
            )?;
            if titles.is_empty()
                && unreadable.is_empty()
                && root.join(crate::bluray::PLAYLIST_DIR).is_dir()
            {
                return Err(SourceError::Unsupported(root.display().to_string()));
            }

            let prepared = crate::bluray::aacs::prepare(root, ffprobe, options.keydb.as_deref());
            disc_id = prepared.disc_id.clone();
            let blocked = blocking_reason(&prepared.state);
            let mut first_reason = blocked;
            if blocked.is_some() {
                needs_key = true;
            }

            let bdplus_dir = options
                .bdplus_dir
                .clone()
                .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("bdplus")));
            let bdplus_dll = has_bdplus_dll(ffprobe);
            let bd_state = crate::bluray::bdplus::state(
                root,
                bdplus_dir.as_deref().unwrap_or(Path::new("")),
                bdplus_dll,
            );
            bdplus = Some(bd_state);
            let bd_risk = bd_state == crate::bluray::bdplus::BdPlusState::NeededButUnavailable;
            if bd_risk {
                if !options.allow_bdplus_risk && blocked.is_none() {
                    if let Some(exe) = options.makemkv_exe.as_deref()
                        && folder
                        && let Ok(mut a) = analyze_makemkv(runner, ffprobe, root, exe, rules, None)
                    {
                        a.warnings.push(BDPLUS_FALLBACK.into());
                        return Ok(a);
                    }
                    return Err(SourceError::BlurayProtected {
                        disc_id,
                        reason: BlurayProtectionReason::BdPlusMissing,
                    });
                }
                warnings.push(
                    "BD+ erkannt, aber VM oder Konvertierungstabellen fehlen – das Bild kann Fehler haben."
                        .into(),
                );
            }

            let total = titles.len() as u32;
            let playlist_titles = std::mem::take(&mut titles);
            let fallback_titles = playlist_titles.clone();
            // Playlists to rescue join only once a normal one was readable:
            // without any, the whole-disc fallbacks below decide.
            let mut pending: Vec<Title> = Vec::new();
            for (i, mut title) in playlist_titles.into_iter().enumerate() {
                if cancel.is_cancelled() {
                    return Err(SourceError::Cancelled);
                }
                title.bdplus_risk = bd_risk;
                if let Some(reason) = blocked {
                    title.needs_key = true;
                    let text = bluray_protected_message(disc_id.as_deref(), &reason);
                    warnings.push(format!("Titel {}: {text}", title.number));
                    unreadable.push(UnreadableTitle {
                        number: title.number,
                        name: format!("Playlist {:05}", title.number),
                        reason: text,
                    });
                } else {
                    let langs = playlist_langs
                        .get(&title.number)
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    let base = title.clone();
                    match probe_bluray_title(runner, ffprobe, title, langs) {
                        Ok(t) => titles.push(t),
                        Err((_, _, _, true))
                            if folder
                                && base.bluray.as_ref().is_some_and(|b| {
                                    !b.clips.is_empty() && segment_files(root, b).is_some()
                                }) =>
                        {
                            let mut t = base;
                            t.audio.clear();
                            t.subtitles.clear();
                            t.selected = true;
                            t.rescue = Some(
                                "Lesefehler, Disc evtl. verkratzt. Die Playlist wird Sektor für Sektor gerettet, nur unlesbare Stellen fehlen.".into(),
                            );
                            warnings.push(format!(
                                "Playlist {:05} konnte beim Analysieren nicht gelesen werden und wird beim Sichern Sektor für Sektor kopiert.",
                                t.number
                            ));
                            pending.push(t);
                        }
                        Err((number, e, reason, _)) => {
                            first_reason.get_or_insert(reason);
                            let text = bluray_protected_message(disc_id.as_deref(), &reason);
                            warnings.push(format!("Titel {number}: {text}"));
                            unreadable.push(UnreadableTitle {
                                number,
                                name: format!("Playlist {number:05}"),
                                reason: unreadable_reason(&e),
                            });
                        }
                    }
                }
                progress(i as u32 + 1, total);
            }
            if total > 0
                && titles.is_empty()
                && let Some(reason) = first_reason
            {
                if reason == BlurayProtectionReason::MissingKey
                    && folder
                    && !options.decrypters.is_empty()
                    && let Some((readable, failed, notes)) =
                        analyze_transparent(runner, ffprobe, root, &fallback_titles, bd_risk)
                {
                    unreadable.retain(|u| !readable.iter().any(|t| t.number == u.number));
                    titles = readable;
                    unreadable.extend(failed);
                    needs_key = false;
                    warnings.extend(notes);
                } else if let Some(exe) = options.makemkv_exe.as_deref()
                    && folder
                    && let Ok(mut a) = analyze_makemkv(runner, ffprobe, root, exe, rules, None)
                {
                    a.warnings.push(
                        "Freier Weg kam nicht weiter – MakeMKV als Ausweichweg genutzt.".into(),
                    );
                    return Ok(a);
                } else {
                    return Err(SourceError::BlurayProtected { disc_id, reason });
                }
            }
            if titles.is_empty() && !pending.is_empty() {
                let reason = BlurayProtectionReason::Generic;
                return Err(SourceError::BlurayProtected { disc_id, reason });
            }
            if !pending.is_empty() {
                titles.extend(pending);
                titles.sort_by_key(|t| t.number);
            }
            let structure = bluray_structure(&titles);
            flags::flag_titles_with_segments(&mut titles, rules, &structure);
            order_by_play_all(&mut titles, &structure);
            for t in &titles {
                warnings.extend(crate::encode::uhd_warnings(t));
            }
            if let (Some(u), Some(hdr)) = (
                uhd_info.as_mut(),
                titles
                    .iter()
                    .find_map(|t| t.video.as_ref().and_then(|v| v.hdr)),
            ) {
                u.hdr = Some(hdr);
            }

            if let Some(path) = options
                .overrides_path
                .clone()
                .or_else(crate::bluray::obfuscation::default_overrides_path)
            {
                let (map, warning) = crate::bluray::obfuscation::load_overrides(&path);
                if let Some(w) = warning {
                    warnings.push(w);
                }
                let remembered = disc_id.as_ref().and_then(|id| map.get(id).copied());
                let inf = crate::bluray::obfuscation::read_disc_inf(root);
                let hints = crate::bluray::obfuscation::bdj_hints(root);
                if let Some(verdict) =
                    crate::bluray::obfuscation::resolve(&titles, &inf.playlists, &hints, remembered)
                    && let Some(report) =
                        crate::bluray::obfuscation::apply_verdict(&mut titles, &verdict)
                {
                    if let Some(w) = &report.warning {
                        warnings.push(w.clone());
                    }
                    obfuscation = Some(report);
                }
            }
        }
        return Ok(SourceAnalysis {
            kind: "bluray".into(),
            name: display_name(root),
            path: root.clone(),
            titles,
            warnings,
            unreadable,
            empty: Vec::new(),
            meta_title: crate::bluray::meta_title(root),
            disc_id,
            needs_key,
            bdplus,
            bdplus_code,
            three_d,
            obfuscation,
            mkb_version,
            structural_protection: false,
            uhd: uhd_info,
        });
    }
    let mut titles = Vec::new();
    let mut warnings = Vec::new();
    let mut unreadable = Vec::new();
    let mut empty = Vec::new();
    let mut protected_failures = 0u32;
    let mut structural_protection = false;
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
                    Ok(mut title) => {
                        if title.structural_risk {
                            structural_protection = true;
                            warnings.push(structural_warning(t));
                        }
                        // DVDs often report no chapters: the IFO knows them.
                        if title.chapters.is_empty()
                            && let Some(ch) = crate::dvd::ifo::title_chapters(root, t)
                        {
                            title.chapters = ch
                                .into_iter()
                                .map(|(from, to)| Chapter {
                                    start_secs: from as f64 / 1000.0,
                                    end_secs: to as f64 / 1000.0,
                                    title: None,
                                })
                                .collect();
                        }
                        titles.push(title);
                    }
                    Err(e)
                        if matches!(e, SourceError::EmptyTitle(_))
                            || crate::dvd::ifo::is_padding_title(root, t) =>
                    {
                        empty.push(empty_title(t, crate::dvd::ifo::title_playback_ms(root, t)));
                    }
                    Err(e) if rescue_title(root, t, &e).is_some() => {
                        let title = rescue_title(root, t, &e).expect("checked");
                        warnings.push(format!(
                            "Titel {t} konnte beim Analysieren nicht gelesen werden und wird beim Sichern Sektor für Sektor kopiert."
                        ));
                        titles.push(title);
                    }
                    Err(e) => {
                        if matches!(e, SourceError::CopyProtected) {
                            protected_failures += 1;
                            warnings.push(format!(
                                "Titel {t} ist kopiergeschützt und konnte nicht entschlüsselt werden."
                            ));
                        } else if matches!(e, SourceError::StructuralProtection) {
                            structural_protection = true;
                            warnings.push(structural_warning(t));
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
            // Failed title waiting for the next one: kept only if a title follows.
            let mut pending_failure: Option<(UnreadableTitle, String)> = None;
            for t in 1..=MAX_DVD_TITLES {
                check(cancel)?;
                let input = TitleInput::DvdTitle {
                    path: iso.clone(),
                    title: t,
                };
                match probe_title(runner, ffprobe, t, input) {
                    Ok(title) => {
                        if title.structural_risk {
                            structural_protection = true;
                            warnings.push(structural_warning(t));
                        }
                        titles.push(title);
                    }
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
                    Err(e @ SourceError::StructuralProtection) => {
                        structural_protection = true;
                        warnings.push(structural_warning(t));
                        unreadable.push(UnreadableTitle {
                            number: t,
                            name: format!("Titel {t}"),
                            reason: unreadable_reason(&e),
                        });
                    }
                    Err(SourceError::EmptyTitle(_)) => empty.push(empty_title(t, None)),
                    // "Title N not found": the list is over.
                    Err(SourceError::Probe { ref message, .. })
                        if message.contains("not found") =>
                    {
                        break;
                    }
                    Err(e) => {
                        // An ISO has no title count up front: two failures in
                        // a row without a clear end message also end the list.
                        if pending_failure.take().is_some() {
                            break;
                        }
                        let u = UnreadableTitle {
                            number: t,
                            name: format!("Titel {t}"),
                            reason: unreadable_reason(&e),
                        };
                        pending_failure = Some((u, e.to_string()));
                    }
                }
                // A title followed the failed one: it was a real title.
                if pending_failure.as_ref().is_some_and(|(u, _)| u.number != t)
                    && let Some((u, w)) = pending_failure.take()
                {
                    unreadable.push(u);
                    warnings.push(w);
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
        SourceKind::Bdav { root } => {
            if options.backend == crate::bluray::makemkv::Backend::Makemkv {
                if let Some(exe) = options.makemkv_exe.as_deref() {
                    let mut a = analyze_makemkv(runner, ffprobe, root, exe, rules, None)?;
                    a.kind = "bdav".into();
                    a.warnings.push("BDAV über MakeMKV.".into());
                    return Ok(a);
                }
                warnings.push("MakeMKV nicht gefunden – nutze den freien Weg.".into());
            }
            if crate::bluray::bdav::is_encrypted(root) {
                return Err(SourceError::BdavEncrypted);
            }
            let clips = crate::bluray::bdav::clips(root);
            if clips.is_empty() {
                return Err(SourceError::BdavNoClips);
            }
            check(cancel)?;
            let mut title = probe_title(
                runner,
                ffprobe,
                1,
                TitleInput::BluraySegments { files: clips },
            )?;
            title.chapters.clear();
            warnings.push(crate::bluray::bdav::analysis_warning(false).into());
            titles.push(title);
            progress(1, 1);
            ("bdav", display_name(root), root.clone())
        }
        SourceKind::Avchd { root } => {
            return analyze_avchd(runner, ffprobe, root, progress, cancel, rules);
        }
        SourceKind::DvdVr { .. } => return Err(SourceError::DvdVr),
        SourceKind::BlurayFolder { .. } | SourceKind::BlurayIso { .. } => {
            unreachable!("handled above")
        }
    };

    if titles.is_empty() {
        return Err(if protected_failures > 0 {
            SourceError::CopyProtected
        } else if structural_protection {
            SourceError::StructuralProtection
        } else {
            SourceError::Unsupported(path.display().to_string())
        });
    }
    // DVD: the IFO tells which titles share cells (duplicates, play all).
    let structure = match &kind {
        SourceKind::DvdFolder { root } => {
            let numbers: Vec<u32> = titles
                .iter()
                .filter(|t| matches!(t.input, TitleInput::DvdTitle { .. }))
                .map(|t| t.number)
                .collect();
            crate::dvd::ifo::disc_structure(root, &numbers)
        }
        _ => Structure::new(),
    };
    flags::flag_titles_with_structure(&mut titles, rules, &structure);
    Ok(SourceAnalysis {
        kind: kind_name.into(),
        name,
        path: base,
        titles,
        warnings,
        unreadable,
        empty,
        meta_title: None,
        disc_id: None,
        needs_key: false,
        bdplus: None,
        bdplus_code: None,
        three_d: false,
        obfuscation: None,
        mkb_version: None,
        structural_protection,
        uhd: None,
    })
}
