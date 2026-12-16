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

/// LibreDrive state reported by MakeMKV (a RAM microcode loaded from SDF).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibreDriveState {
    Enabled,
    PossibleNotEnabled,
    PossiblePatchedFirmware,
    Unavailable,
    #[default]
    Unknown,
}

/// UHD facts of one disc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UhdInfo {
    /// MKB version (hex digits read as decimal, e.g. `0x52` → 82). Not an
    /// AACS handbook version — see `bluray::AacsVersion` for that.
    pub mkb_version: Option<u16>,
    pub bus_encryption_risk: bool,
    pub unit_keys_known: bool,
    /// Bus-Encryption flag of `Content000.cer`; `None` without a certificate.
    pub bus_encryption_enabled: Option<bool>,
    /// libaacs' Read Data Key cache holds a key for this drive/disc pair.
    pub read_data_key_cached: bool,
    /// MMC feature tells whether the drive can do Bus Encryption; `None` when
    /// the drive was not queried (inspection never talks to the drive).
    pub bus_encryption_capable: Option<bool>,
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
    let unit = std::fs::metadata(root.join(UNIT_KEY_FILE))
        .ok()
        .map(|m| (m.len(), all_zero(&root.join(UNIT_KEY_FILE))));
    uhd_by_markers(
        super::mkb_header(root).and_then(|h| h.generation),
        super::content_cert_generation(root),
        info.mkb_version,
        root.join(CONTENT_CERT_FILE).is_file(),
        unit,
    )
}

/// Shared UHD decision: a real MKB or content certificate names the AACS
/// generation and decides alone; the coarse markers only count without them.
fn uhd_by_markers(
    mkb_generation: Option<AacsGeneration>,
    cert_generation: Option<AacsGeneration>,
    mkb_version: Option<u16>,
    cert_present: bool,
    unit: Option<(u64, bool)>,
) -> bool {
    if let Some(generation) = mkb_generation.or(cert_generation) {
        return generation == AacsGeneration::Aacs2;
    }
    if mkb_version.is_some_and(|v| v >= 0x40) {
        return true;
    }
    if cert_present {
        return true;
    }
    unit.is_some_and(|(len, zero)| len > 0 && len % 64 == 0 && !zero)
}

fn all_zero(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    !bytes.is_empty() && bytes.iter().all(|b| *b == 0)
}

/// Bus-Encryption risk. Unit Keys (VUK/CPS) never lift Bus Encryption (BEE);
/// they only decrypt without AACS. Only a clean MMC flag disables the risk.
///
/// Without a content certificate (flag unknown) the old conservative rule is
/// kept: unsolved Unit Keys are treated as a risk.
pub fn bus_risk(
    enabled: Option<bool>,
    libredrive: LibreDriveState,
    unit_keys_known: bool,
    rdk_cached: bool,
    capable: Option<bool>,
) -> bool {
    match enabled {
        Some(bee) => {
            bee && libredrive != LibreDriveState::Enabled && !rdk_cached && capable != Some(false)
        }
        None => !unit_keys_known && libredrive != LibreDriveState::Enabled,
    }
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
    let bee = info.bus_encryption_enabled;
    Some(UhdInfo {
        mkb_version: info.mkb_version,
        bus_encryption_risk: bus_risk(bee, LibreDriveState::Unknown, unit_keys_known, false, None),
        unit_keys_known,
        bus_encryption_enabled: bee,
        read_data_key_cached: false,
        bus_encryption_capable: None,
        libredrive: LibreDriveState::Unknown,
        hdr: None,
    })
}

/// UHD facts of an ISO image; reads the same markers through the UDF tree.
pub fn inspect_iso_with(path: &Path, keydb_path: Option<&Path>) -> Option<UhdInfo> {
    let info = super::inspect_iso(path)?;
    let img = super::udf::UdfImage::open(path).ok()?;
    let mkb_gen = img
        .read_file_prefix(super::MKB_FILE, 64)
        .ok()
        .flatten()
        .and_then(|b| super::mkb_header_bytes(&b))
        .and_then(|h| h.generation);
    let cert = img.read_file_prefix(CONTENT_CERT_FILE, 2).ok().flatten();
    let cert_gen = cert
        .as_deref()
        .and_then(super::content_cert_generation_bytes);
    let bee = cert
        .as_deref()
        .and_then(|b| super::content_cert_bytes(b).bus_encryption_enabled);
    let unit = img
        .read_file_limited(UNIT_KEY_FILE, 64 * 1024)
        .ok()
        .flatten()
        .map(|b| (b.len() as u64, !b.is_empty() && b.iter().all(|x| *x == 0)));
    if !uhd_by_markers(mkb_gen, cert_gen, info.mkb_version, cert.is_some(), unit) {
        return None;
    }
    let unit_keys_known = match (&info.disc_id, keydb_path) {
        (Some(id), Some(p)) => keydb::has_unit_keys(p, id),
        _ => false,
    };
    Some(UhdInfo {
        mkb_version: info.mkb_version,
        bus_encryption_risk: bus_risk(bee, LibreDriveState::Unknown, unit_keys_known, false, None),
        unit_keys_known,
        bus_encryption_enabled: bee,
        read_data_key_cached: false,
        bus_encryption_capable: None,
        libredrive: LibreDriveState::Unknown,
        hdr: None,
    })
}

/// [`inspect_iso_with`] with the KEYDB found like libaacs does.
pub fn inspect_iso_resolved(
    path: &Path,
    keydb_override: Option<&Path>,
    appdata: Option<&Path>,
    programdata: Option<&Path>,
) -> Option<UhdInfo> {
    let resolved = keydb::resolve_keydb_path(keydb_override, appdata, programdata);
    inspect_iso_with(path, resolved.as_deref())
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

/// LibreDrive state from MakeMKV robot messages and `f --info` text lines.
///
/// The status strings come from MakeMKV/SDF (`Status: …`, `Firmware support:
/// No`, …); they are undocumented and can change with MakeMKV updates. The
/// tests cover the known variants; an unrecognised line yields `Unknown`,
/// never `Enabled`.
pub fn libredrive_state(events: &[RobotEvent]) -> LibreDriveState {
    events
        .iter()
        .find_map(|e| match e {
            RobotEvent::Message(text) => classify_libredrive_line(text),
            _ => None,
        })
        .unwrap_or(LibreDriveState::Unknown)
}

fn classify_libredrive_line(text: &str) -> Option<LibreDriveState> {
    let t = text.trim().to_ascii_lowercase();
    if t.is_empty() {
        return None;
    }
    // Negative phrases appear in many MakeMKV messages; only lines of the
    // LibreDrive block (or naming LibreDrive) say something about it.
    let libredrive_line =
        t.contains("libredrive") || t.starts_with("status:") || t.starts_with("firmware support:");
    if t.contains("firmware support: no")
        || (libredrive_line
            && (t.contains("not possible")
                || t.contains("not available")
                || t.contains("not supported")
                || t.contains("unavailable")))
    {
        return Some(LibreDriveState::Unavailable);
    }
    if t.contains("possible (with patched firmware)") {
        return Some(LibreDriveState::PossiblePatchedFirmware);
    }
    if t.contains("possible, not yet enabled") {
        return Some(LibreDriveState::PossibleNotEnabled);
    }
    if t.contains("status: enabled") && !t.contains("not yet enabled") {
        return Some(LibreDriveState::Enabled);
    }
    // MSG:5032 "LibreDrive possible" only names the possibility, not "enabled".
    if t.contains("libredrive") && t.contains("possible") {
        return Some(LibreDriveState::PossibleNotEnabled);
    }
    None
}

/// Hint for discs of the AACS v82 generation.
pub fn v82_hint(version: Option<u16>) -> Option<String> {
    let v = version?;
    (v >= 0x52).then(|| {
        "MKBv82 erkannt: nicht jede MakeMKV-/libaacs-Version kann diese Disc lesen. MakeMKV aktualisieren (≥ 1.18.0) oder KEYDB-Eintrag nutzen.".to_string()
    })
}
