//! UHD recognition and honest gating (AACS 2.x, bus encryption, HDR).
//!
//! UHD is experimental: without LibreDrive or known Unit Keys the archive is
//! refused instead of silently producing garbage.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use super::inspect;
use super::makemkv::RobotEvent;
use super::{AacsGeneration, CONTENT_CERT_FILE, UNIT_KEY_FILE, keydb};

/// HDR format found in the video stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HdrFormat {
    Hdr10,
    Hdr10Plus,
    DolbyVision,
    Hlg,
}

/// Whether the drive can turn bus encryption off (MakeMKV/LibreDrive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibreDriveState {
    Available,
    Unavailable,
    #[default]
    Unknown,
}

/// UHD facts of one disc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UhdInfo {
    pub aacs_version: Option<u16>,
    pub bus_encryption_risk: bool,
    pub unit_keys_known: bool,
    pub libredrive: LibreDriveState,
    /// HDR of the first title, filled after probing.
    #[serde(default)]
    pub hdr: Option<HdrFormat>,
}

/// True when the folder looks like a UHD disc.
///
/// Markers: MKB generation ≥ 0x40, `AACS/Content000.cer`, or a Unit Key file
/// whose size is a plausible multiple of the 64-byte AACS 2 record. `BDMV`
/// must exist in every case.
///
/// A real MKB and a real content certificate name the AACS generation and
/// decide alone: every AACS disc has `Content000.cer`, and normal Blu-rays
/// reach MKB versions far above 0x40. The markers above only count for trees
/// without such a head.
pub fn is_uhd(root: &Path) -> bool {
    let info = inspect(root);
    if !info.has_bdmv {
        return false;
    }
    if let Some(generation) = super::mkb_header(root)
        .and_then(|h| h.generation)
        .or_else(|| super::content_cert_generation(root))
    {
        return generation == AacsGeneration::Aacs2;
    }
    if info.mkb_version.is_some_and(|v| v >= 0x40) {
        return true;
    }
    if root.join(CONTENT_CERT_FILE).is_file() {
        return true;
    }
    std::fs::metadata(root.join(UNIT_KEY_FILE))
        .map(|m| m.len() > 0 && m.len() % 64 == 0 && !all_zero(&root.join(UNIT_KEY_FILE)))
        .unwrap_or(false)
}

fn all_zero(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    !bytes.is_empty() && bytes.iter().all(|b| *b == 0)
}

/// UHD facts for a disc, with the KEYDB used for Unit Key lookup.
pub fn inspect_with(root: &Path, keydb_path: Option<&Path>) -> Option<UhdInfo> {
    if !is_uhd(root) {
        return None;
    }
    let info = inspect(root);
    let unit_keys_known = match (&info.disc_id, keydb_path) {
        (Some(id), Some(path)) => keydb::has_unit_keys(path, id),
        _ => false,
    };
    Some(UhdInfo {
        aacs_version: info.mkb_version,
        bus_encryption_risk: !unit_keys_known,
        unit_keys_known,
        libredrive: LibreDriveState::Unknown,
        hdr: None,
    })
}

/// [`inspect_with`], with the KEYDB found the way libaacs finds it: the
/// override, then `%APPDATA%\aacs`, then `%ProgramData%\aacs`.
pub fn inspect_resolved(
    root: &Path,
    keydb_override: Option<&Path>,
    appdata: Option<&Path>,
    programdata: Option<&Path>,
) -> Option<UhdInfo> {
    let path = keydb::resolve_keydb_path(keydb_override, appdata, programdata);
    inspect_with(root, path.as_deref())
}

/// HDR from ffprobe `color_transfer` plus side-data text.
pub fn hdr_of(transfer: &str, side_data: &str) -> Option<HdrFormat> {
    let side = side_data.to_ascii_lowercase();
    if side.contains("dovi") || side.contains("dolby vision") {
        return Some(HdrFormat::DolbyVision);
    }
    if side.contains("smpte2094-40") || side.contains("hdr10+") {
        return Some(HdrFormat::Hdr10Plus);
    }
    match transfer {
        "smpte2084" => Some(HdrFormat::Hdr10),
        "arib-std-b67" => Some(HdrFormat::Hlg),
        _ => None,
    }
}

/// LibreDrive state from MakeMKV robot messages.
pub fn libredrive_state(events: &[RobotEvent]) -> LibreDriveState {
    for e in events {
        let RobotEvent::Message(text) = e else {
            continue;
        };
        let t = text.to_ascii_lowercase();
        if t.contains("libredrive") {
            return if t.contains("not possible")
                || t.contains("not available")
                || t.contains("unavailable")
            {
                LibreDriveState::Unavailable
            } else {
                LibreDriveState::Available
            };
        }
    }
    LibreDriveState::Unknown
}

/// Hint for discs of the AACS v82 generation.
pub fn v82_hint(version: Option<u16>) -> Option<String> {
    let v = version?;
    (v >= 0x52).then(|| {
        "AACS v82 erkannt: nicht jede MakeMKV-/libaacs-Version kann diese Disc lesen. Aktualisieren Sie zuerst das Backend.".to_string()
    })
}
