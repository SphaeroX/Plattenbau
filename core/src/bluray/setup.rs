//! Paths and maintenance for the Blu-ray key data.
//!
//! libaacs only looks in `%APPDATA%\aacs` and `%ProgramData%\aacs`, libbdplus
//! in `%APPDATA%\bdplus`. The settings path is an override only. Nothing here
//! logs a key.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use thiserror::Error;

use crate::metadata::HttpClient;

/// Upper bound for a downloaded database (a real KEYDB is < 100 MiB).
pub const MAX_KEYDB_BYTES: usize = 512 * 1024 * 1024;

/// The database is tens of MiB from a slow community host; the 20 s limit of
/// metadata requests would cut the download off.
pub const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Error)]
pub enum SetupError {
    #[error("Die Schlüsseldatenbank ist zu groß (mehr als 512 MiB).")]
    TooLarge,
    #[error("Der Download enthält keine gültige KEYDB: {0}")]
    Format(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Result of a key database update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeydbUpdate {
    Updated { entries: u64 },
    Fresh { age_days: u64 },
    Failed(String),
}

/// Root folders plus optional override, resolved once for one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupPaths {
    pub appdata: PathBuf,
    pub programdata: Option<PathBuf>,
    pub keydb_override: Option<PathBuf>,
}

impl SetupPaths {
    pub fn new(
        appdata: PathBuf,
        programdata: Option<PathBuf>,
        keydb_override: Option<PathBuf>,
    ) -> Self {
        Self {
            appdata,
            programdata,
            keydb_override,
        }
    }

    /// From the environment; `None` without `%APPDATA%`.
    pub fn from_env(keydb_override: Option<&Path>) -> Option<Self> {
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from)?;
        let programdata = std::env::var_os("PROGRAMDATA").map(PathBuf::from);
        Some(Self::new(
            appdata,
            programdata,
            keydb_override
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf),
        ))
    }

    pub fn aacs_dir(&self) -> PathBuf {
        self.appdata.join("aacs")
    }

    pub fn bdplus_dir(&self) -> PathBuf {
        self.appdata.join("bdplus")
    }

    pub fn vm_dir(&self) -> PathBuf {
        self.bdplus_dir().join("vm0")
    }

    pub fn convtab_dir(&self) -> PathBuf {
        self.bdplus_dir().join("convtab")
    }

    /// Existing database (override, then `%APPDATA%`, then `%ProgramData%`).
    pub fn keydb_path(&self) -> Option<PathBuf> {
        crate::bluray::keydb::resolve_keydb_path(
            self.keydb_override.as_deref(),
            Some(&self.appdata),
            self.programdata.as_deref(),
        )
        .or_else(|| {
            self.keydb_override
                .clone()
                .filter(|p| !p.as_os_str().is_empty())
        })
    }

    /// Where a fresh database is written (override wins).
    pub fn target_keydb_path(&self) -> PathBuf {
        match &self.keydb_override {
            Some(p) if !p.as_os_str().is_empty() => p.clone(),
            _ => self.aacs_dir().join("KEYDB.cfg"),
        }
    }

    /// Create the folders libaacs/libbdplus expect.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.aacs_dir())?;
        std::fs::create_dir_all(self.vm_dir())?;
        std::fs::create_dir_all(self.convtab_dir())
    }
}

/// True when `modified` is older than `days` (0 = always stale).
pub fn is_stale(modified: SystemTime, now: SystemTime, days: u64) -> bool {
    if days == 0 {
        return true;
    }
    now.duration_since(modified).unwrap_or(Duration::ZERO) > Duration::from_secs(days * 86_400)
}

fn valid_text(text: &str) -> bool {
    !crate::bluray::keydb::parse_keydb(text).is_empty()
}

fn unpack_zip(bytes: &[u8]) -> Result<Vec<u8>, SetupError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| SetupError::Format(e.to_string()))?;
    let index = (0..archive.len()).find(|i| {
        archive
            .by_index(*i)
            .map(|f| {
                f.name()
                    .rsplit(['/', '\\'])
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("KEYDB.cfg"))
            })
            .unwrap_or(false)
    });
    let mut file = archive
        .by_index(index.ok_or_else(|| SetupError::Format("keine KEYDB.cfg im Archiv".into()))?)
        .map_err(|e| SetupError::Format(e.to_string()))?;
    let mut out = Vec::new();
    file.by_ref()
        .take(MAX_KEYDB_BYTES as u64 + 1)
        .read_to_end(&mut out)?;
    Ok(out)
}

/// Turn a download into KEYDB text: plain file or the official ZIP.
pub fn keydb_text(bytes: &[u8]) -> Result<Vec<u8>, SetupError> {
    if bytes.len() > MAX_KEYDB_BYTES {
        return Err(SetupError::TooLarge);
    }
    let raw = if bytes.starts_with(b"PK\x03\x04") {
        unpack_zip(bytes)?
    } else {
        bytes.to_vec()
    };
    if raw.len() > MAX_KEYDB_BYTES {
        return Err(SetupError::TooLarge);
    }
    let text = String::from_utf8_lossy(&raw);
    let text = text.trim_start_matches('\u{feff}');
    if !valid_text(text) {
        return Err(SetupError::Format("keine gültige Schlüsselzeile".into()));
    }
    Ok(text.as_bytes().to_vec())
}

/// Validate and install atomically; the previous file survives failures.
pub fn install_keydb(bytes: &[u8], path: &Path) -> Result<u64, SetupError> {
    let text = keydb_text(bytes)?;
    let entries = crate::bluray::keydb::parse_keydb(&String::from_utf8_lossy(&text)).len() as u64;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = part_path(path);
    std::fs::write(&part, &text)?;
    if path.is_file() {
        std::fs::copy(path, backup_path(path))?;
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&part, path)?;
    Ok(entries)
}

fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

fn age_days(modified: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(modified)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0)
}

/// Outcome of the reduced delta sync (Task_43).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FvSync {
    Updated { entries: u64, delta: bool },
    UpToDate,
    Failed(String),
}

/// Fetch the reduced KEYDB (full once, then deltas since the known change
/// date), keep a local cache and merge the result into the real `KEYDB.cfg`.
pub fn sync_keydb_reduced(
    fv: &crate::bluray::fvonline::FvOnline,
    state: &mut crate::bluray::fvonline::FvState,
    state_path: &Path,
    cache_path: &Path,
    keydb_path: &Path,
) -> FvSync {
    use crate::bluray::fvonline::{Fetch, merge_delta, validate_change_date};
    let cached = std::fs::read_to_string(cache_path)
        .ok()
        .filter(|t| !t.trim().is_empty());
    let since = match &cached {
        Some(_) => state
            .change_date
            .clone()
            .filter(|d| validate_change_date(d)),
        None => None,
    };
    let fetch = match fv.fetch(since.as_deref()) {
        Ok(f) => f,
        Err(e) => return FvSync::Failed(e.to_string()),
    };
    let (change_date, text, delta) = match fetch {
        Fetch::UpToDate { change_date } => {
            if let Some(d) = change_date {
                state.change_date = Some(d);
                let _ = state.save(state_path);
            }
            return FvSync::UpToDate;
        }
        Fetch::Delta { change_date, keydb } => {
            let base = cached.unwrap_or_default();
            (change_date, merge_delta(&base, &keydb), true)
        }
        Fetch::Full { change_date, keydb } => (change_date, keydb, false),
    };
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = super::fvonline::write_atomic(cache_path, text.as_bytes()) {
        return FvSync::Failed(e.to_string());
    }
    let existing = std::fs::read_to_string(keydb_path).unwrap_or_default();
    let merged = merge_delta(&existing, &text);
    let entries = match install_keydb(merged.as_bytes(), keydb_path) {
        Ok(n) => n,
        Err(e) => return FvSync::Failed(e.to_string()),
    };
    if let Some(d) = change_date {
        state.change_date = Some(d);
        let _ = state.save(state_path);
    }
    FvSync::Updated { entries, delta }
}

/// Download, validate and install; only writes when stale.
pub fn download_keydb(http: &HttpClient, url: &str, stale_days: u64, path: &Path) -> KeydbUpdate {
    if let Ok(meta) = std::fs::metadata(path)
        && let Ok(modified) = meta.modified()
        && !is_stale(modified, SystemTime::now(), stale_days)
    {
        return KeydbUpdate::Fresh {
            age_days: age_days(modified),
        };
    }
    match http.get_bytes_with_timeout(url, DOWNLOAD_TIMEOUT) {
        Ok(bytes) => match install_keydb(&bytes, path) {
            Ok(entries) => KeydbUpdate::Updated { entries },
            Err(e) => KeydbUpdate::Failed(e.to_string()),
        },
        Err(e) => KeydbUpdate::Failed(e.to_string()),
    }
}

/// Does libaacs' Read Data Key cache hold a key for this drive/disc pair?
///
/// libaacs stores RDK files as `<cache_home>/aacs/rdk/<40 hex drive cert
/// hash>/<40 hex disc id>` with exactly 16 bytes. `cache_home` is the platform
/// cache folder libaacs uses for `aacs/` (Windows: `%LOCALAPPDATA%`-style
/// folder from `file_get_cache_home`, not `%APPDATA%`).
pub fn rdk_cached(cache_home: &std::path::Path, drive_cert_hash: &str, disc_id: &str) -> bool {
    let is_hex40 = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
    if !is_hex40(drive_cert_hash) || !is_hex40(disc_id) {
        return false;
    }
    let path = cache_home
        .join("aacs")
        .join("rdk")
        .join(drive_cert_hash.to_ascii_lowercase())
        .join(disc_id.to_ascii_lowercase());
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.len() == 16)
        .unwrap_or(false)
}
