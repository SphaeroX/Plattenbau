//! Support diagnostics for Blu-ray problems.
//!
//! Everything here is pure: paths and environment come in, a plain-text report
//! goes out. The report can be anonymized and never contains key material.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::bdplus::{BdPlusMaterial, TableState, VmState};
use super::makemkv::LicenseState;
use super::{inspect, keydb};

/// One DLL found on disk, with a hash for bug reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DllInfo {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeydbInfo {
    pub path: Option<PathBuf>,
    pub exists: bool,
    pub entries: u64,
    pub with_vuk: u64,
    pub with_unit_keys: u64,
    pub age_days: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BdPlusInfo {
    pub dir: Option<PathBuf>,
    pub dll: Option<PathBuf>,
    pub material: BdPlusMaterial,
}

/// Facts of the last analysed disc (never a key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscInfo {
    pub path: PathBuf,
    pub mkb_version: Option<u16>,
    pub aacs: bool,
    pub bdplus: bool,
    pub has_disc_inf: bool,
    pub disc_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostics {
    pub app: String,
    pub os: String,
    pub ffmpeg: PathBuf,
    pub ffmpeg_version: Option<String>,
    pub dlls: Vec<DllInfo>,
    pub keydb: KeydbInfo,
    pub bdplus: BdPlusInfo,
    pub drive: Option<String>,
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
        }
    });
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
        match &self.disc {
            Some(d) => {
                let _ = writeln!(
                    t,
                    "Disc {} | MKB: {} | AACS: {} | BD+: {} | disc.inf: {} | Disc-ID: {}",
                    d.path.display(),
                    d.mkb_version.map(|v| v.to_string()).unwrap_or_default(),
                    yes(d.aacs),
                    yes(d.bdplus),
                    yes(d.has_disc_inf),
                    d.disc_id.as_deref().unwrap_or("unbekannt")
                );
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
