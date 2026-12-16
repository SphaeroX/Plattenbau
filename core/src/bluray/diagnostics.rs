//! Support diagnostics for Blu-ray problems.
//!
//! Everything here is pure: paths and environment come in, a plain-text report
//! goes out. The report can be anonymized and never contains key material.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::bdplus::{BdPlusMaterial, TableState, VmState};
use super::makemkv::LicenseState;
use super::uhd::LibreDriveState;
use super::{inspect, keydb};
use crate::drive_profile::{DriveProfile, system_profile};

/// One DLL found on disk, with a hash for bug reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DllInfo {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct KeydbInfo {
    pub path: Option<PathBuf>,
    pub exists: bool,
    pub entries: u64,
    pub with_vuk: u64,
    pub with_unit_keys: u64,
    pub age_days: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BdPlusInfo {
    pub dir: Option<PathBuf>,
    pub dll: Option<PathBuf>,
    pub material: BdPlusMaterial,
}

impl Default for BdPlusInfo {
    fn default() -> Self {
        Self {
            dir: None,
            dll: None,
            material: BdPlusMaterial {
                vm: VmState::Missing,
                tables: TableState::Missing,
            },
        }
    }
}

/// Facts of the last analysed disc (never a key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DiscInfo {
    pub path: PathBuf,
    pub mkb_version: Option<u16>,
    pub aacs: bool,
    pub bdplus: bool,
    pub has_disc_inf: bool,
    pub disc_id: Option<String>,
    pub bdplus_generation: Option<u8>,
    pub bdplus_date: Option<String>,
    pub three_d: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Diagnostics {
    pub app: String,
    pub os: String,
    pub ffmpeg: PathBuf,
    pub ffmpeg_version: Option<String>,
    pub dlls: Vec<DllInfo>,
    pub keydb: KeydbInfo,
    pub bdplus: BdPlusInfo,
    pub drive: Option<String>,
    pub drive_profile: Option<DriveProfile>,
    pub libredrive: Option<LibreDriveState>,
    pub disc: Option<DiscInfo>,
    pub structural: bool,
    pub makemkv: Option<PathBuf>,
    pub makemkv_version: Option<String>,
    pub makemkv_license: Option<LicenseState>,
    pub notes: Vec<String>,
    appdata: Option<PathBuf>,
    user_profile: Option<PathBuf>,
}

/// Injected environment; no reads outside the given paths.
pub struct DiagnosticInput {
    pub app_version: String,
    pub os: String,
    pub ffmpeg: PathBuf,
    pub ffmpeg_version: Option<String>,
    pub dlls: Vec<PathBuf>,
    pub keydb: Option<PathBuf>,
    pub bdplus_dir: Option<PathBuf>,
    pub bdplus_dll: Option<PathBuf>,
    pub drive: Option<String>,
    pub disc_root: Option<PathBuf>,
    pub structural: bool,
    pub makemkv: Option<PathBuf>,
    pub makemkv_version: Option<String>,
    pub makemkv_license: Option<LicenseState>,
    pub appdata: Option<PathBuf>,
    pub user_profile: Option<PathBuf>,
    pub notes: Vec<String>,
}

fn sha256(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(bytes) => Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        Err(_) => "unlesbar".into(),
    }
}

fn dll(path: &Path) -> DllInfo {
    DllInfo {
        path: path.to_path_buf(),
        size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        sha256: sha256(path),
    }
}

fn keydb_info(path: Option<&Path>) -> KeydbInfo {
    match path {
        Some(p) => {
            let s = keydb::summarize(p);
            KeydbInfo {
                exists: s.exists,
                entries: s.entries,
                with_vuk: s.with_vuk,
                with_unit_keys: s.with_unit_keys,
                age_days: s.age_days,
                path: s.path,
            }
        }
        None => KeydbInfo {
            path: None,
            exists: false,
            entries: 0,
            with_vuk: 0,
            with_unit_keys: 0,
            age_days: None,
        },
    }
}

/// Drive letter from a diagnostics label like `E: LABEL` or `E:`. Other
/// strings (e.g. a model name) are not treated as a drive.
fn drive_letter(drive: &str) -> Option<String> {
    let s = drive.trim();
    let mut chars = s.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    match chars.next() {
        Some(':') => Some(format!("{}:", first.to_ascii_uppercase())),
        None => Some(first.to_ascii_uppercase().to_string()),
        _ => None,
    }
}

pub fn collect(input: &DiagnosticInput) -> Diagnostics {
    let material = match input.bdplus_dir.as_deref() {
        Some(dir) => BdPlusMaterial::read(dir),
        None => BdPlusMaterial {
            vm: VmState::Missing,
            tables: TableState::Missing,
        },
    };
    let disc = input.disc_root.as_deref().map(|root| {
        let info = inspect(root);
        DiscInfo {
            path: root.to_path_buf(),
            mkb_version: info.mkb_version,
            aacs: info.aacs,
            bdplus: info.bdplus,
            has_disc_inf: info.has_disc_inf,
            disc_id: info.disc_id,
            bdplus_generation: info.bdplus_code.map(|c| c.generation),
            bdplus_date: info
                .bdplus_code
                .map(|c| format!("{:04}-{:02}-{:02}", c.year, c.month, c.day)),
            three_d: info.is_3d,
        }
    });
    let drive_profile = input
        .drive
        .as_deref()
        .and_then(drive_letter)
        .and_then(|letter| system_profile(&letter));
    Diagnostics {
        app: input.app_version.clone(),
        os: input.os.clone(),
        ffmpeg: input.ffmpeg.clone(),
        ffmpeg_version: input.ffmpeg_version.clone(),
        dlls: input.dlls.iter().map(|p| dll(p)).collect(),
        keydb: keydb_info(input.keydb.as_deref()),
        bdplus: BdPlusInfo {
            dir: input.bdplus_dir.clone(),
            dll: input.bdplus_dll.clone(),
            material,
        },
        drive: input.drive.clone(),
        drive_profile,
        libredrive: None,
        disc,
        structural: input.structural,
        makemkv: input.makemkv.clone(),
        makemkv_version: input.makemkv_version.clone(),
        makemkv_license: input.makemkv_license,
        notes: input.notes.clone(),
        appdata: input.appdata.clone(),
        user_profile: input.user_profile.clone(),
    }
}

/// Replace `name` where it is a whole path component (after a separator,
/// not followed by a letter or digit). A short profile name would otherwise
/// eat into ordinary words of the report.
fn replace_path_component(text: &str, name: &str, with: &str) -> String {
    if name.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(name) {
        let after = &rest[at + name.len()..];
        let starts_component = matches!(rest[..at].chars().next_back(), Some('\\' | '/'));
        let ends_component = after.chars().next().is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&rest[..at]);
        out.push_str(if starts_component && ends_component {
            with
        } else {
            name
        });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn yes(b: bool) -> &'static str {
    if b { "ja" } else { "nein" }
}

fn optional_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "ja",
        Some(false) => "nein",
        None => "unbekannt",
    }
}

fn profile_name(code: u16) -> &'static str {
    match code {
        0x0008 => "CD-ROM",
        0x0009 => "CD-R",
        0x000A => "CD-RW",
        0x0010 | 0x0080 => "DVD-ROM",
        0x0011 => "DVD-R",
        0x0012 => "DVD-RAM",
        0x0013 => "DVD-RW",
        0x0014 => "DVD-RW (Restricted Overwrite)",
        0x0015 => "DVD-R DL",
        0x001A => "DVD+RW",
        0x001B => "DVD+R",
        0x002A => "DVD+RW DL",
        0x002B => "DVD+R DL",
        0x0040 => "BD-ROM",
        0x0041 => "BD-R",
        0x0042 => "BD-R",
        0x0043 => "BD-RE",
        0x0050 => "HD DVD-ROM",
        0x0051 => "HD DVD-R",
        0x0052 => "HD DVD-RW",
        0x0053 => "HD DVD-RAM",
        _ => "unbekannt",
    }
}

fn libre_drive_text(state: LibreDriveState) -> &'static str {
    match state {
        LibreDriveState::Enabled => "Enabled",
        LibreDriveState::PossibleNotEnabled => "Possible, not yet enabled",
        LibreDriveState::PossiblePatchedFirmware => "Possible (mit gepatchter Firmware)",
        LibreDriveState::Unavailable => "Nicht verfügbar",
        LibreDriveState::Unknown => "Unbekannt",
    }
}

impl Diagnostics {
    /// Plain text for the clipboard. `anonymize` shortens user paths and the
    /// profile name; the disc id stays because it is not a secret.
    pub fn to_text(&self, anonymize: bool) -> String {
        let mut t = String::new();
        let _ = writeln!(t, "Plattenbau {}", self.app);
        let _ = writeln!(t, "System: {}", self.os);
        let _ = writeln!(
            t,
            "FFmpeg: {} ({})",
            self.ffmpeg_version
                .as_deref()
                .unwrap_or("Version unbekannt"),
            self.ffmpeg.display()
        );
        if self.dlls.is_empty() {
            let _ = writeln!(t, "DLLs: keine gefunden");
        }
        for d in &self.dlls {
            let _ = writeln!(
                t,
                "DLL {} | {} Bytes | SHA-256 {}",
                d.path.display(),
                d.size,
                d.sha256
            );
        }
        match (&self.keydb.path, self.keydb.exists) {
            (_, true) => {
                let _ = writeln!(
                    t,
                    "KEYDB {} | Einträge: {} | mit VUK: {} | mit Unit Keys: {} | Alter: {}",
                    self.keydb
                        .path
                        .as_deref()
                        .unwrap_or(Path::new(""))
                        .display(),
                    self.keydb.entries,
                    self.keydb.with_vuk,
                    self.keydb.with_unit_keys,
                    self.keydb
                        .age_days
                        .map(|d| format!("{d} Tage"))
                        .unwrap_or_else(|| "unbekannt".into())
                );
            }
            (Some(p), false) => {
                let _ = writeln!(t, "KEYDB {} fehlt", p.display());
            }
            (None, false) => {
                let _ = writeln!(t, "KEYDB: keine KEYDB gefunden");
            }
        }
        let _ = writeln!(
            t,
            "BD+-VM: {} | Tabellen: {} | DLL: {} | Ordner: {}",
            match self.bdplus.material.vm {
                VmState::Ready => "bereit".to_string(),
                VmState::Partial => "unvollständig".to_string(),
                VmState::Missing => "fehlt".to_string(),
            },
            match self.bdplus.material.tables {
                TableState::Ready(n) => n.to_string(),
                TableState::Missing => "fehlt".to_string(),
            },
            self.bdplus
                .dll
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "fehlt".into()),
            self.bdplus
                .dir
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "unbekannt".into())
        );
        let _ = writeln!(
            t,
            "Benutzerprofil: {}",
            self.user_profile
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "unbekannt".into())
        );
        match &self.drive {
            Some(d) => {
                let _ = writeln!(t, "Laufwerk: {d}");
            }
            None => {
                let _ = writeln!(t, "Laufwerk: kein optisches Laufwerk gefunden");
            }
        }
        if let Some(p) = &self.drive_profile {
            let _ = writeln!(t, "[Laufwerk]");
            let _ = writeln!(t, "Hersteller: {}", p.vendor);
            let _ = writeln!(t, "Modell: {}", p.product);
            let _ = writeln!(t, "Revision: {}", p.revision);
            let _ = writeln!(
                t,
                "Firmware-Datum: {}",
                p.firmware_date.as_deref().unwrap_or("unbekannt")
            );
            if let Some(serial) = p.serial.as_deref() {
                if anonymize {
                    let _ = writeln!(t, "Seriennummer: (ausgeblendet)");
                } else {
                    let _ = writeln!(t, "Seriennummer: {serial}");
                }
            }
            let _ = writeln!(
                t,
                "AACS-Version: {}",
                p.aacs_version
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "unbekannt".into())
            );
            let _ = writeln!(t, "AACS active: {}", optional_bool(p.aacs_active));
            let _ = writeln!(
                t,
                "Bus-Encryption-Unterstützung: {}",
                optional_bool(p.bus_encryption_support)
            );
            let _ = writeln!(t, "Read-Drive-Cert: {}", optional_bool(p.read_drive_cert));
            let _ = writeln!(
                t,
                "AGID-Anzahl: {}",
                p.agid_count
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "unbekannt".into())
            );
            let _ = writeln!(
                t,
                "Current Profile: {}",
                match p.current_profile {
                    Some(code) => format!("0x{code:04X} ({})", profile_name(code)),
                    None => "unbekannt".into(),
                }
            );
        }
        if let Some(state) = self.libredrive {
            let _ = writeln!(t, "LibreDrive: {}", libre_drive_text(state));
        }
        match &self.disc {
            Some(d) => {
                let _ = writeln!(
                    t,
                    "Disc {} | MKB: {} | AACS: {} | BD+: {} | 3D: {} | disc.inf: {} | Disc-ID: {}",
                    d.path.display(),
                    d.mkb_version.map(|v| v.to_string()).unwrap_or_default(),
                    yes(d.aacs),
                    yes(d.bdplus),
                    yes(d.three_d),
                    yes(d.has_disc_inf),
                    d.disc_id.as_deref().unwrap_or("unbekannt")
                );
                if let Some(generation) = d.bdplus_generation {
                    let _ = writeln!(
                        t,
                        "BD+ Gen {} ({})",
                        generation,
                        d.bdplus_date.as_deref().unwrap_or("Datum unbekannt")
                    );
                }
            }
            None => {
                let _ = writeln!(t, "Disc: keine Disc analysiert");
            }
        }
        match (&self.makemkv, self.makemkv_license) {
            (Some(p), Some(l)) => {
                let _ = writeln!(
                    t,
                    "MakeMKV: {} ({}) | Lizenz: {l:?}",
                    self.makemkv_version
                        .as_deref()
                        .unwrap_or("Version unbekannt"),
                    p.display()
                );
            }
            _ => {
                let _ = writeln!(t, "MakeMKV: nicht gefunden");
            }
        }
        let _ = writeln!(t, "DVD-Strukturschutz: {}", yes(self.structural));
        for n in &self.notes {
            let _ = writeln!(t, "Hinweis: {n}");
        }
        if anonymize {
            let _ = writeln!(t, "anonymisiert: Benutzerpfade ersetzt.");
        } else {
            let _ = writeln!(t, "nicht anonymisiert: enthält Benutzerpfade.");
        }
        if anonymize { self.anonymize(t) } else { t }
    }

    fn anonymize(&self, mut t: String) -> String {
        if let Some(appdata) = &self.appdata {
            t = t.replace(&appdata.display().to_string(), "%APPDATA%");
        }
        if let Some(profile) = &self.user_profile {
            t = t.replace(&profile.display().to_string(), "%USER%");
            if let Some(name) = profile.file_name().and_then(|n| n.to_str()) {
                t = replace_path_component(&t, name, "%USER%");
            }
        }
        if let Some(base) = self.common_base() {
            t = t.replace(&base.display().to_string(), "%ROOT%");
        }
        t
    }

    /// Deepest folder that all reported paths share, shortened to `%ROOT%`.
    fn common_base(&self) -> Option<PathBuf> {
        use std::path::Component;
        let mut dirs: Vec<&Path> = Vec::new();
        dirs.push(self.ffmpeg.parent()?);
        for d in &self.dlls {
            dirs.push(d.path.parent()?);
        }
        for p in [&self.keydb.path, &self.bdplus.dir, &self.bdplus.dll]
            .into_iter()
            .flatten()
        {
            dirs.push(p.parent()?);
        }
        if let Some(d) = &self.disc {
            dirs.push(&d.path);
        }
        if let Some(m) = &self.makemkv {
            dirs.push(m.parent()?);
        }
        let first: Vec<Component> = dirs.first()?.components().collect();
        let mut len = first.len();
        for dir in &dirs[1..] {
            let comps: Vec<Component> = dir.components().collect();
            len = len.min(comps.iter().zip(&first).take_while(|(a, b)| a == b).count());
        }
        if len == 0 {
            return None;
        }
        let base: PathBuf = first[..len].iter().collect();
        (!base.as_os_str().is_empty()).then_some(base)
    }
}
