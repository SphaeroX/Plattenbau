//! Pre-flight key check for Blu-rays.
//!
//! libaacs only needs the disc id and a KEYDB entry; nothing here decrypts or
//! logs a key. The result explains the state to the caller before ffprobe runs.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::process::CommandSpec;

use super::{AACS_DLL, UNIT_KEY_FILE, disc_id, find_dll, hex, keydb, with_bluray_path};

/// Disc id of a nulled `Unit_Key_RO.inf` (unencrypted retail disc).
pub const UNENCRYPTED_DISC_ID: &str = "ec6afe5df8a1325068b95313f82bd72c09d4f963";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscKeyState {
    /// No `AACS` folder or a nulled key file.
    Unencrypted,
    KeyPresent {
        unit_keys: bool,
    },
    KeyMissing,
    NoKeydb,
    AacsUnavailable,
    Corrupt(String),
}

impl DiscKeyState {
    /// True when ffprobe can be attempted.
    pub fn can_probe(&self) -> bool {
        matches!(self, Self::Unencrypted | Self::KeyPresent { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedDisc {
    pub disc_id: Option<String>,
    pub state: DiscKeyState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscStatus {
    /// Disc id is not a secret; keys never appear here.
    pub disc_id: Option<String>,
    pub needs_key: bool,
    /// Eindeutiger Grundtext, falls ein Schlüssel fehlt.
    pub reason: Option<String>,
    /// `disc.inf` lag in der Disc-Wurzel (Hinweis eines Hintergrund-Entschlüsselers).
    #[serde(default)]
    pub disc_inf: bool,
}

fn all_zero(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    !bytes.is_empty() && bytes.iter().all(|b| *b == 0)
}

/// Read the disc markers, compute the id and check for a key. Never logs keys.
pub fn prepare(root: &Path, ffmpeg: &Path, keydb_override: Option<&Path>) -> PreparedDisc {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let programdata = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
    prepare_with(
        root,
        ffmpeg,
        keydb_override,
        appdata.as_deref(),
        programdata.as_deref(),
    )
}

/// Testable [`prepare`] with explicit environment roots.
pub fn prepare_with(
    root: &Path,
    ffmpeg: &Path,
    keydb_override: Option<&Path>,
    appdata: Option<&Path>,
    programdata: Option<&Path>,
) -> PreparedDisc {
    let unit = root.join(UNIT_KEY_FILE);
    if !unit.is_file() {
        return PreparedDisc {
            disc_id: None,
            state: DiscKeyState::Unencrypted,
        };
    }
    let Some(id) = disc_id(root).map(hex) else {
        return PreparedDisc {
            disc_id: None,
            state: DiscKeyState::Corrupt("Unit_Key_RO.inf nicht lesbar".into()),
        };
    };
    prepare_for_id(
        Some(id),
        all_zero(&unit),
        ffmpeg,
        keydb_override,
        appdata,
        programdata,
    )
}

/// Pre-flight for a disc whose id and key file are already known — the folder
/// and the ISO image both end here. `unit_all_zero` marks the nulled key file
/// of an unencrypted retail disc.
pub fn prepare_for_id(
    disc_id: Option<String>,
    unit_all_zero: bool,
    ffmpeg: &Path,
    keydb_override: Option<&Path>,
    appdata: Option<&Path>,
    programdata: Option<&Path>,
) -> PreparedDisc {
    let Some(id) = disc_id else {
        return PreparedDisc {
            disc_id: None,
            state: DiscKeyState::Unencrypted,
        };
    };
    if unit_all_zero || id == UNENCRYPTED_DISC_ID {
        return PreparedDisc {
            disc_id: Some(id),
            state: DiscKeyState::Unencrypted,
        };
    }
    let dirs: Vec<&Path> = ffmpeg.parent().into_iter().collect();
    if find_dll(&[AACS_DLL], &dirs).is_none() {
        return PreparedDisc {
            disc_id: Some(id),
            state: DiscKeyState::AacsUnavailable,
        };
    }
    let keydb_path: Option<PathBuf> = keydb_override
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| keydb::resolve_keydb_path(None, appdata, programdata));
    let Some(keydb_path) = keydb_path.filter(|p| p.is_file()) else {
        return PreparedDisc {
            disc_id: Some(id),
            state: DiscKeyState::NoKeydb,
        };
    };
    match keydb::lookup(&keydb_path, &id) {
        Some(entry) => PreparedDisc {
            disc_id: Some(id),
            state: DiscKeyState::KeyPresent {
                unit_keys: entry.has_unit_keys,
            },
        },
        None => PreparedDisc {
            disc_id: Some(id),
            state: DiscKeyState::KeyMissing,
        },
    }
}

/// Let libbluray find the DLLs: the FFmpeg folder first, then `PATH`.
pub fn with_support(command: CommandSpec, ffmpeg: &Path) -> CommandSpec {
    match ffmpeg.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => with_bluray_path(command, dir),
        _ => command,
    }
}

/// Last non-empty stderr line, for the message.
pub fn last_error(stderr: &str) -> String {
    stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Pre-flight for a Blu-ray ISO image: reads the unit key from the UDF tree
/// (fallback `AACS/DUPLICATE/`) and checks the KEYDB like a disc folder.
pub fn prepare_iso(
    image: &Path,
    disc_id: Option<String>,
    ffmpeg: &Path,
    keydb_override: Option<&Path>,
) -> PreparedDisc {
    let unit_zero = crate::bluray::udf::UdfImage::open(image)
        .ok()
        .and_then(|img| {
            img.read_file_limited(UNIT_KEY_FILE, 16 * 1024 * 1024)
                .ok()
                .flatten()
                .or_else(|| {
                    img.read_file_limited("AACS/DUPLICATE/Unit_Key_RO.inf", 16 * 1024 * 1024)
                        .ok()
                        .flatten()
                })
        })
        .is_some_and(|bytes| !bytes.is_empty() && bytes.iter().all(|b| *b == 0));
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let programdata = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
    prepare_for_id(
        disc_id,
        unit_zero,
        ffmpeg,
        keydb_override,
        appdata.as_deref(),
        programdata.as_deref(),
    )
}
