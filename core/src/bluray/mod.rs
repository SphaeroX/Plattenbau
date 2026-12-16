//! Blu-ray detection, capabilities and key database.
//!
//! Playlists are readable without keys; streams need libaacs/libbdplus plus a
//! key from the community KEYDB. Everything here is read-only and testable
//! without a drive.

pub mod aacs;
pub mod bdav;
pub mod bdplus;
pub mod decrypter;
pub mod diagnostics;
pub mod fvonline;
pub mod keydb;
pub mod makemkv;
pub mod mpls;
pub mod obfuscation;
pub mod setup;
pub mod udf;
pub mod udf_write;
pub mod uhd;

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::process::CommandSpec;

pub const BDMV_DIR: &str = "BDMV";
pub const INDEX_FILE: &str = "BDMV/index.bdmv";
pub const PLAYLIST_DIR: &str = "BDMV/PLAYLIST";
pub const STREAM_DIR: &str = "BDMV/STREAM";
pub const AACS_DIR: &str = "AACS";
pub const MKB_FILE: &str = "AACS/MKB_RO.inf";
pub const UNIT_KEY_FILE: &str = "AACS/Unit_Key_RO.inf";
pub const CONTENT_CERT_FILE: &str = "AACS/Content000.cer";
pub const BDSVM_DIR: &str = "BDSVM";
pub const DISC_INF: &str = "disc.inf";

pub const AACS_DLL: &str = "libaacs.dll";
pub const BDPLUS_DLL: &str = "libbdplus.dll";
/// Marker for a statically linked libbluray inside the FFmpeg binary.
pub const LIBBLURAY_MARKER: &[u8] = b"libbluray";
const SCAN_CHUNK: usize = 4 * 1024 * 1024;

/// Facts about a Blu-ray tree, read without any key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlurayDiscInfo {
    pub has_bdmv: bool,
    /// `AACS/Unit_Key_RO.inf` exists (AACS-protected).
    pub aacs: bool,
    /// `BDSVM/*.svm` exists (BD+).
    pub bdplus: bool,
    /// MKB generation from the first four bytes.
    pub mkb_version: Option<u16>,
    /// SHA-1 of `AACS/Unit_Key_RO.inf`, if present.
    pub disc_id: Option<String>,
    /// An AnyDVD/Xreveal `disc.inf` is present.
    pub has_disc_inf: bool,
    /// BD+ code generation and date from the SVM header (Task_45).
    pub bdplus_code: Option<bdplus::BdPlusCode>,
    /// AACS generation named by the MKB type (`None` without a typed MKB head).
    pub aacs_version: Option<AacsVersion>,
    /// Bus-Encryption flag of `AACS/Content000.cer` (byte 1 bit 7); `None`
    /// without a readable content certificate. Not signature-checked here.
    pub bus_encryption_enabled: Option<bool>,
    /// 3D signals: `BDMV/STREAM/SSIF` directory, `index.bdmv` 3D flag or a
    /// playlist with a type-8 sub-path (Task_47).
    pub is_3d: bool,
}

/// True when `path` is a Blu-ray root (or the `BDMV` folder itself).
pub fn is_bluray_folder(path: &Path) -> bool {
    if path.join(INDEX_FILE).is_file() || path.join(PLAYLIST_DIR).is_dir() {
        return true;
    }
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("BDMV"))
        && (path.join("index.bdmv").is_file() || path.join("PLAYLIST").is_dir())
}

/// Read disc characteristics; never fails on a missing file.
pub fn inspect(root: &Path) -> BlurayDiscInfo {
    BlurayDiscInfo {
        has_bdmv: is_bluray_folder(root),
        aacs: root.join(UNIT_KEY_FILE).is_file(),
        bdplus: has_svm(root),
        mkb_version: mkb_version(root),
        disc_id: disc_id(root).map(hex),
        has_disc_inf: root.join(DISC_INF).is_file(),
        bdplus_code: bdplus::code_from_disc(root),
        aacs_version: mkb_header(root).map(|h| h.aacs_version),
        bus_encryption_enabled: content_cert(root).and_then(|c| c.bus_encryption_enabled),
        is_3d: ssif_dir(root)
            || index_info(root).is_some_and(|i| i.content_exists_3d)
            || any_3d_playlist(root),
    }
}

/// Disc facts of a Blu-ray ISO image, read from the UDF metadata partition.
///
/// Same fields as [`inspect`] for a folder; `None` when the image is not a
/// UDF tree with a `BDMV` directory or cannot be read.
pub fn inspect_iso(path: &Path) -> Option<BlurayDiscInfo> {
    use sha1::{Digest, Sha1};
    let img = udf::UdfImage::open(path).ok()?;
    let has_bdmv = img
        .list_dir(BDMV_DIR)
        .ok()
        .flatten()
        .is_some_and(|names| !names.is_empty());
    if !has_bdmv {
        return None;
    }
    let limit = 16 * 1024 * 1024;
    let unit = img
        .read_file_limited(UNIT_KEY_FILE, limit)
        .ok()
        .flatten()
        .or_else(|| {
            img.read_file_limited("AACS/DUPLICATE/Unit_Key_RO.inf", limit)
                .ok()
                .flatten()
        });
    let aacs = unit.is_some();
    let disc_id = unit.map(|bytes| {
        let digest = Sha1::digest(&bytes);
        let mut out = [0u8; 20];
        out.copy_from_slice(&digest);
        hex(out)
    });
    let mkb = img
        .read_file_prefix(MKB_FILE, 4096)
        .ok()
        .flatten()
        .and_then(|b| mkb_header_bytes(&b));
    let bdplus = img.list_dir(BDSVM_DIR).ok().flatten().is_some_and(|names| {
        names
            .iter()
            .any(|n| n.to_ascii_lowercase().ends_with(".svm"))
    });
    let has_disc_inf = img
        .read_file_limited(DISC_INF, 1 << 20)
        .ok()
        .flatten()
        .is_some();
    Some(BlurayDiscInfo {
        has_bdmv: true,
        aacs,
        bdplus,
        mkb_version: mkb.map(|h| h.version),
        disc_id,
        has_disc_inf,
        bdplus_code: img
            .read_file_limited("BDSVM/00000.svm", 16 * 1024 * 1024)
            .ok()
            .flatten()
            .and_then(|b| bdplus::code_from_bytes(&b)),
        aacs_version: mkb.as_ref().map(|h| h.aacs_version),
        bus_encryption_enabled: img
            .read_file_prefix(CONTENT_CERT_FILE, 2)
            .ok()
            .flatten()
            .map(|b| content_cert_bytes(&b).bus_encryption_enabled)
            .unwrap_or(None),
        is_3d: img
            .list_dir(SSIF_DIR)
            .ok()
            .flatten()
            .is_some_and(|entries| !entries.is_empty())
            || img
                .read_file_prefix(INDEX_FILE, 64)
                .ok()
                .flatten()
                .and_then(|b| index_info_bytes(&b))
                .is_some_and(|i| i.content_exists_3d)
            || any_3d_playlist_iso(&img),
    })
}

fn has_svm(root: &Path) -> bool {
    std::fs::read_dir(root.join(BDSVM_DIR))
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path().is_file()
                    && e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case("svm"))
            })
        })
        .unwrap_or(false)
}

/// AACS generation a file on the disc belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AacsGeneration {
    /// AACS 1: every normal Blu-ray.
    Aacs1,
    /// AACS 2.x: UHD Blu-ray.
    Aacs2,
}

/// AACS handbook generation named by the MKB type — not the MKB version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AacsVersion {
    Aacs1,
    Aacs20,
    Aacs21,
    /// MKB head without a known type (bare version file or short file).
    Unknown,
}

/// Head of `AACS/MKB_RO.inf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MkbHeader {
    pub version: u16,
    /// `None` when the file does not start with a Type-and-Version record.
    pub generation: Option<AacsGeneration>,
    /// `Aacs20`/`Aacs21` for the category-C MKB types, else `Aacs1`/`Unknown`.
    pub aacs_version: AacsVersion,
}

/// Content certificate facts of `AACS/Content000.cer` (no signature check).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContentCert {
    pub generation: Option<AacsGeneration>,
    /// Byte 1 bit 7: bus encryption enabled flag.
    pub bus_encryption_enabled: Option<bool>,
}

/// First record of a real MKB: record type 0x10, record length 12.
const MKB_TYPE_AND_VERSION: [u8; 4] = [0x10, 0x00, 0x00, 0x0C];
/// MKB types of AACS 2.0/2.1 (category C); everything else is AACS 1.
const MKB_TYPES_AACS2: [u32; 2] = [0x4814_1003, 0x4815_1003];

/// Read the MKB head. A real file starts with the Type-and-Version record
/// (MKB type at byte 4, version at byte 8, as in libaacs `mkb.c`). Anything
/// else is read as a bare 4-byte version without a known generation.
pub fn mkb_header(root: &Path) -> Option<MkbHeader> {
    let mut head = [0u8; 12];
    let mut f = File::open(root.join(MKB_FILE)).ok()?;
    let mut filled = 0;
    while filled < head.len() {
        match f.read(&mut head[filled..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => filled += n,
        }
    }
    mkb_header_bytes(&head[..filled])
}

/// [`mkb_header`] on bytes already read (folder or ISO image).
pub fn mkb_header_bytes(head: &[u8]) -> Option<MkbHeader> {
    if head.len() >= 12 && head[..4] == MKB_TYPE_AND_VERSION {
        let kind = u32::from_be_bytes([head[4], head[5], head[6], head[7]]);
        let version = u32::from_be_bytes([head[8], head[9], head[10], head[11]]);
        let aacs_version = match kind {
            0x4814_1003 => AacsVersion::Aacs20,
            0x4815_1003 => AacsVersion::Aacs21,
            _ => AacsVersion::Aacs1,
        };
        return Some(MkbHeader {
            version: u16::try_from(version).unwrap_or(u16::MAX),
            generation: Some(if MKB_TYPES_AACS2.contains(&kind) {
                AacsGeneration::Aacs2
            } else {
                AacsGeneration::Aacs1
            }),
            aacs_version,
        });
    }
    (head.len() >= 4).then(|| MkbHeader {
        version: u16::from_be_bytes([head[2], head[3]]),
        generation: None,
        aacs_version: AacsVersion::Unknown,
    })
}

fn mkb_version(root: &Path) -> Option<u16> {
    mkb_header(root).map(|h| h.version)
}

/// Generation named by the content certificate `AACS/Content000.cer`. Every
/// AACS disc has one; its first byte is the certificate type (0x00 = AACS 1,
/// 0x10 = AACS 2). `None` without a file or with an unknown type.
pub fn content_cert_generation(root: &Path) -> Option<AacsGeneration> {
    let mut kind = [0u8; 1];
    File::open(root.join(CONTENT_CERT_FILE))
        .ok()?
        .read_exact(&mut kind)
        .ok()?;
    content_cert_generation_bytes(&kind)
}

/// [`content_cert_generation`] on the first byte of `Content000.cer`.
pub fn content_cert_generation_bytes(bytes: &[u8]) -> Option<AacsGeneration> {
    match bytes.first()? {
        0x00 => Some(AacsGeneration::Aacs1),
        0x10 => Some(AacsGeneration::Aacs2),
        _ => None,
    }
}

/// Generation and bus-encryption flag from the first bytes of `Content000.cer`.
pub fn content_cert_bytes(bytes: &[u8]) -> ContentCert {
    ContentCert {
        generation: content_cert_generation_bytes(bytes),
        bus_encryption_enabled: bytes.get(1).map(|b| b & 0x80 != 0),
    }
}

/// `AACS/Content000.cer` of a folder, if readable.
pub fn content_cert(root: &Path) -> Option<ContentCert> {
    let mut head = [0u8; 2];
    let mut file = File::open(root.join(CONTENT_CERT_FILE)).ok()?;
    let mut filled = 0;
    while filled < head.len() {
        match file.read(&mut head[filled..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => filled += n,
        }
    }
    (filled >= 1).then(|| content_cert_bytes(&head[..filled]))
}

/// SHA-1 over `AACS/Unit_Key_RO.inf`.
pub fn disc_id(root: &Path) -> Option<[u8; 20]> {
    use sha1::{Digest, Sha1};
    let bytes = std::fs::read(root.join(UNIT_KEY_FILE)).ok()?;
    let digest = Sha1::digest(bytes);
    let mut out = [0u8; 20];
    out.copy_from_slice(&digest);
    Some(out)
}

pub fn hex(bytes: [u8; 20]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Install-wide capability. The level is derived, never guessed upwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlurayCapability {
    pub libbluray: bool,
    pub aacs_dll: Option<PathBuf>,
    pub bdplus_dll: Option<PathBuf>,
    pub keydb: keydb::KeydbSummary,
    pub bdplus_vm: bool,
    pub bdplus_tables: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BlurayLevel {
    None,
    MetadataOnly,
    Aacs,
    AacsBdPlus,
    Full,
    /// UHD with LibreDrive or Unit Keys (experimental).
    Uhd,
}

impl BlurayCapability {
    pub fn level(&self) -> BlurayLevel {
        self.level_with(None)
    }

    /// Level including an optional UHD disc; `Uhd` only with a workable path.
    pub fn level_with(&self, uhd: Option<&uhd::UhdInfo>) -> BlurayLevel {
        if let Some(u) = uhd
            && (u.libredrive == uhd::LibreDriveState::Enabled || u.unit_keys_known)
        {
            return BlurayLevel::Uhd;
        }
        if !self.libbluray {
            return BlurayLevel::None;
        }
        if self.aacs_dll.is_none() {
            return BlurayLevel::MetadataOnly;
        }
        if self.bdplus_dll.is_none() {
            return BlurayLevel::Aacs;
        }
        if self.bdplus_vm || self.bdplus_tables > 0 {
            return BlurayLevel::Full;
        }
        BlurayLevel::AacsBdPlus
    }

    /// Concrete, non-technical hints for missing pieces.
    pub fn hints(&self) -> Vec<String> {
        let mut h = Vec::new();
        if !self.libbluray {
            h.push("FFmpeg enthält kein libbluray – bitte den Plattenbau-FFmpeg verwenden.".into());
        }
        if self.aacs_dll.is_none() {
            h.push("libaacs.dll fehlt – Blu-rays bleiben im Metadatenmodus.".into());
        }
        if self.bdplus_dll.is_none() {
            h.push("libbdplus.dll fehlt – BD+-Discs sind nicht entschlüsselbar.".into());
        }
        if self.aacs_dll.is_some() && !self.keydb.exists {
            h.push("Keine KEYDB gefunden – bitte Schlüsseldatenbank einrichten.".into());
        } else if self.keydb.entries > 0 && self.keydb.with_vuk == 0 {
            h.push("KEYDB enthält keinen einzigen VUK – Blu-rays bleiben unlesbar.".into());
        }
        if self.bdplus_dll.is_some() && !self.bdplus_vm && self.bdplus_tables == 0 {
            h.push("BD+ erkannt, aber VM und Tabellen fehlen – Bilder können Fehler haben.".into());
        }
        h
    }
}

/// Look for `names` in the given directories, in order.
pub fn find_dll(names: &[&str], dirs: &[&Path]) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Prepend `dir` to `PATH` (same mechanism as libdvdcss).
pub fn with_bluray_path(command: CommandSpec, dir: &Path) -> CommandSpec {
    let path = match std::env::var_os("PATH") {
        Some(old) if !old.is_empty() => {
            let mut joined = dir.as_os_str().to_owned();
            joined.push(";");
            joined.push(old);
            joined
        }
        _ => dir.as_os_str().to_owned(),
    };
    command.env("PATH", path)
}

fn bdplus_tables(bdplus_dir: &Path) -> u32 {
    std::fs::read_dir(bdplus_dir.join("convtab"))
        .map(|e| {
            e.flatten()
                .filter(|x| {
                    x.path().is_file()
                        && x.path()
                            .extension()
                            .and_then(|x| x.to_str())
                            .is_some_and(|x| x.eq_ignore_ascii_case("bin"))
                })
                .count() as u32
        })
        .unwrap_or(0)
}

/// Capability from the actual installation folders and environment.
pub fn capability(
    ffmpeg: &Path,
    exe_dir: Option<&Path>,
    keydb_override: Option<&Path>,
) -> BlurayCapability {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let programdata = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
    capability_with(
        ffmpeg,
        exe_dir,
        keydb_override,
        appdata.as_deref(),
        programdata.as_deref(),
    )
}

/// Testable [`capability`] with explicit environment roots.
pub fn capability_with(
    ffmpeg: &Path,
    exe_dir: Option<&Path>,
    keydb_override: Option<&Path>,
    appdata: Option<&Path>,
    programdata: Option<&Path>,
) -> BlurayCapability {
    let dirs: Vec<&Path> = exe_dir.into_iter().chain(ffmpeg.parent()).collect();
    let bdplus_dir = appdata.map(|a| a.join("bdplus"));
    let keydb_path = keydb::resolve_keydb_path(keydb_override, appdata, programdata);
    BlurayCapability {
        libbluray: crate::ffmpeg::has_bluray_support(ffmpeg),
        aacs_dll: find_dll(&[AACS_DLL], &dirs),
        bdplus_dll: find_dll(&[BDPLUS_DLL], &dirs),
        keydb: match &keydb_path {
            Some(p) => keydb::summarize(p),
            None => keydb::KeydbSummary::default(),
        },
        bdplus_vm: bdplus_dir.as_ref().is_some_and(|d| d.join("vm0").is_dir()),
        bdplus_tables: bdplus_dir.as_deref().map(bdplus_tables).unwrap_or(0),
    }
}

/// Serializable status for the settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlurayStatus {
    pub level: BlurayLevel,
    pub libbluray: bool,
    pub aacs_dll: Option<String>,
    pub bdplus_dll: Option<String>,
    pub keydb: keydb::KeydbSummary,
    pub bdplus_vm: bool,
    pub bdplus_tables: u32,
    pub bdplus_vm_state: bdplus::VmState,
    pub bdplus_table_state: bdplus::TableState,
    pub hints: Vec<String>,
    /// Zustand der zuletzt analysierten Disc (Disk-ID ist kein Geheimnis).
    #[serde(default)]
    pub last_disc: Option<aacs::DiscStatus>,
    /// Optionales MakeMKV-Backend: Pfad, Version, Lizenz.
    #[serde(default)]
    pub makemkv: Option<String>,
    #[serde(default)]
    pub makemkv_version: Option<String>,
    #[serde(default)]
    pub makemkv_license: makemkv::LicenseState,
    /// Aktive Hintergrund-Entschlüsseler (Task_31), nur erkannt.
    #[serde(default)]
    pub decrypters: Vec<decrypter::Decrypter>,
}

impl BlurayStatus {
    pub fn from_capability(cap: BlurayCapability) -> Self {
        Self::from_capability_with(cap, None)
    }

    pub fn from_capability_with(
        cap: BlurayCapability,
        last_disc: Option<aacs::DiscStatus>,
    ) -> Self {
        let hints = cap.hints();
        Self {
            level: cap.level(),
            libbluray: cap.libbluray,
            aacs_dll: cap.aacs_dll.map(|p| p.display().to_string()),
            bdplus_dll: cap.bdplus_dll.map(|p| p.display().to_string()),
            keydb: cap.keydb,
            bdplus_vm: cap.bdplus_vm,
            bdplus_tables: cap.bdplus_tables,
            bdplus_vm_state: if cap.bdplus_vm {
                bdplus::VmState::Ready
            } else {
                bdplus::VmState::Missing
            },
            bdplus_table_state: if cap.bdplus_tables > 0 {
                bdplus::TableState::Ready(cap.bdplus_tables)
            } else {
                bdplus::TableState::Missing
            },
            hints,
            last_disc,
            makemkv: None,
            makemkv_version: None,
            makemkv_license: makemkv::LicenseState::Unknown,
            decrypters: Vec::new(),
        }
    }

    /// Attach facts of the optional MakeMKV backend.
    pub fn with_makemkv(
        mut self,
        path: Option<String>,
        version: Option<String>,
        license: makemkv::LicenseState,
    ) -> Self {
        self.makemkv = path;
        self.makemkv_version = version;
        self.makemkv_license = license;
        self
    }

    /// Attach detected background decrypters and their hint.
    pub fn with_decrypters(mut self, found: Vec<decrypter::Decrypter>) -> Self {
        if !found.is_empty() {
            let names: Vec<&str> = found.iter().map(|d| d.kind.label()).collect();
            self.hints.push(format!(
                "Hintergrund-Entschlüsseler aktiv ({}). Plattenbau nutzt zuerst den eigenen Weg; bei fehlendem Schlüssel wird transparent gelesen.",
                names.join(", ")
            ));
        }
        self.decrypters = found;
        self
    }
}

/// Bounded ISO marker scan (first 64 MiB). DVD wins over Blu-ray.
pub fn iso_markers(path: &Path) -> Option<&'static str> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; SCAN_CHUNK];
    let mut read_total: u64 = 0;
    let mut dvd = false;
    let mut dvdvr = false;
    let mut bd = false;
    let mut carry = Vec::new();
    while read_total < LIMIT {
        let want = (LIMIT - read_total).min(SCAN_CHUNK as u64) as usize;
        let n = f.read(&mut buf[..want]).ok()?;
        if n == 0 {
            break;
        }
        read_total += n as u64;
        let mut window = std::mem::take(&mut carry);
        window.extend_from_slice(&buf[..n]);
        dvd |= window.windows(8).any(|w| w == b"VIDEO_TS");
        dvdvr |= window.windows(8).any(|w| w == b"DVD_RTAV");
        bd |= window.windows(4).any(|w| w == b"BDMV");
        if dvd {
            return Some("dvd");
        }
        carry = window[window.len().saturating_sub(7)..].to_vec();
    }
    if dvdvr {
        return Some("dvdvr");
    }
    bd.then_some("bluray")
}

/// `PATH` value with the app's own folder first.
pub fn app_path_with(dir: &Path) -> OsString {
    match std::env::var_os("PATH") {
        Some(old) if !old.is_empty() => {
            let mut joined = dir.as_os_str().to_owned();
            joined.push(";");
            joined.push(old);
            joined
        }
        _ => dir.as_os_str().to_owned(),
    }
}

/// Disc title from `BDMV/META/DL/bdmt_*.xml` (German first, then English,
/// then any), without format suffixes like "- Blu-ray™". `None` without one.
pub fn meta_title(root: &Path) -> Option<String> {
    let dir = root.join("BDMV/META/DL");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.to_ascii_lowercase().starts_with("bdmt_")
                    && n.to_ascii_lowercase().ends_with(".xml")
            })
        })
        .collect();
    let rank = |p: &PathBuf| {
        let n = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if n.contains("_ger") || n.contains("_deu") {
            0
        } else if n.contains("_eng") {
            1
        } else {
            2
        }
    };
    files.sort_by_key(|p| (rank(p), p.clone()));
    files.iter().find_map(|f| {
        let text = std::fs::read_to_string(f).ok()?;
        let start = text.find("<di:name>")? + "<di:name>".len();
        let end = start + text[start..].find("</di:name>")?;
        clean_meta_title(&decode_entities(&text[start..end]))
    })
}

fn decode_entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let ent = &tail[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn clean_meta_title(raw: &str) -> Option<String> {
    let mut t: String = raw
        .chars()
        .filter(|c| !matches!(c, '™' | '®' | '©'))
        .collect();
    for suffix in [
        "(Blu-ray)",
        "Blu-ray 3D",
        "Blu-ray",
        "4K Ultra HD",
        "Ultra HD",
    ] {
        if let Some(at) = t.to_lowercase().rfind(&suffix.to_lowercase())
            && at > 0
        {
            t.truncate(at);
        }
    }
    let t = t
        .trim()
        .trim_end_matches(['-', '–', ':', ' '])
        .trim()
        .to_string();
    (!t.is_empty()).then_some(t)
}

/// `BDMV/STREAM/SSIF`: 3D streams (belt and braces; the folder may also hold
/// only `.ssif.smap` leftovers from a broken backup).
pub const SSIF_DIR: &str = "BDMV/STREAM/SSIF";
/// `BDMV/PLAYLIST`.
const PLAYLIST_DIR_LOCAL: &str = "BDMV/PLAYLIST";

fn ssif_dir(root: &Path) -> bool {
    root.join(SSIF_DIR).is_dir()
}

/// Facts from `BDMV/index.bdmv` (libbluray `index_parse.c`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexInfo {
    pub version: String,
    /// `content_exist_flag` (bit 5 of the byte at offset 44).
    pub content_exists_3d: bool,
    /// `initial_output_mode_preference` (bit 6): `Some(true)` = 3D preferred.
    pub initial_output_mode: Option<bool>,
}

/// Parse the head of an `index.bdmv` (at least the 48 bytes through AppInfo).
pub fn index_info_bytes(bytes: &[u8]) -> Option<IndexInfo> {
    if bytes.len() < 48 || &bytes[0..4] != b"INDX" {
        return None;
    }
    if !bytes[4..8].iter().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let app_len = u32::from_be_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    if app_len < 34 {
        return None;
    }
    let flags = bytes[44];
    Some(IndexInfo {
        version: String::from_utf8_lossy(&bytes[4..8]).into_owned(),
        content_exists_3d: flags & 0x20 != 0,
        initial_output_mode: Some(flags & 0x40 != 0),
    })
}

/// `BDMV/index.bdmv` of a folder, if readable.
pub fn index_info(root: &Path) -> Option<IndexInfo> {
    let mut head = [0u8; 48];
    let mut file = File::open(root.join(INDEX_FILE)).ok()?;
    let mut filled = 0;
    while filled < head.len() {
        match file.read(&mut head[filled..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => filled += n,
        }
    }
    index_info_bytes(&head[..filled])
}

/// Any playlist in the folder with a type-8 sub-path (3D).
pub fn any_3d_playlist(root: &Path) -> bool {
    let Ok(dir) = std::fs::read_dir(root.join(PLAYLIST_DIR_LOCAL)) else {
        return false;
    };
    dir.filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("mpls"))
        })
        .take(64)
        .any(|p| {
            std::fs::read(&p)
                .ok()
                .and_then(|b| mpls::parse_mpls(&b).ok())
                .is_some_and(|m| m.is_3d())
        })
}

/// [`any_3d_playlist`] through the UDF tree of an ISO image.
fn any_3d_playlist_iso(img: &udf::UdfImage) -> bool {
    let Ok(Some(names)) = img.list_dir(PLAYLIST_DIR_LOCAL) else {
        return false;
    };
    names
        .iter()
        .filter(|n| n.to_ascii_lowercase().ends_with(".mpls"))
        .take(64)
        .any(|name| {
            img.read_file_limited(&format!("{PLAYLIST_DIR_LOCAL}/{name}"), 512 * 1024)
                .ok()
                .flatten()
                .and_then(|b| mpls::parse_mpls(&b).ok())
                .is_some_and(|m| m.is_3d())
        })
}
