//! Reduced KEYDB sync against the FindVUK online database (Task_43).
//!
//! The database offers a reduced full download (8.6 MB ZIP instead of 23.7 MB)
//! and deltas since a given change date. There is no per-disc VUK endpoint, so
//! a lookup is a local line search after syncing. Redirects are followed
//! manually because the change date header sits on the 302 answer, not on the
//! target.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default base URL; the settings may override it.
pub const DEFAULT_BASE: &str = "https://fvonline-db.bplaced.net";
const MAX_DB_BYTES: usize = 512 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Error)]
pub enum FvError {
    #[error("Netzwerkfehler: {0}")]
    Http(String),
    #[error("Unerwartete Antwort (HTTP {0})")]
    Status(u16),
    #[error("Ungültige Antwort: {0}")]
    Malformed(String),
    #[error("Archiv nicht lesbar: {0}")]
    Zip(String),
    #[error("Datei zu groß")]
    TooLarge,
    #[error("keine Tabelle in der Datenbank")]
    NoTable,
    #[error("Ungültiger Dateiname: {0}")]
    BadName(String),
}

/// What the server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetch {
    UpToDate {
        change_date: Option<String>,
    },
    Delta {
        change_date: Option<String>,
        keydb: String,
    },
    Full {
        change_date: Option<String>,
        keydb: String,
    },
}

/// Last known server change date, kept next to the app settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FvState {
    #[serde(default)]
    pub change_date: Option<String>,
}

impl FvState {
    /// Tolerant reader: a broken file means "no state" (full fetch).
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = part_path(path);
        std::fs::write(&part, serde_json::to_string(self).unwrap_or_default())?;
        std::fs::rename(part, path)
    }
}

/// Write `bytes` via `<path>.part` and rename, so a crash never leaves a
/// truncated file behind (the KEYDB cache is the base of the next delta).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = part_path(path);
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// `YYYYMMDDTHHMMSSZ` as sent by the server.
pub fn validate_change_date(s: &str) -> bool {
    s.len() == 16
        && s.as_bytes()[8] == b'T'
        && s.as_bytes()[15] == b'Z'
        && s[..8].bytes().all(|b| b.is_ascii_digit())
        && s[9..15].bytes().all(|b| b.is_ascii_digit())
}

pub struct FvOnline {
    base: String,
    client: reqwest::blocking::Client,
}

impl FvOnline {
    pub fn new(base: &str) -> Self {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .user_agent(format!(
                "Plattenbau/{} (DVD-Archivierung)",
                env!("CARGO_PKG_VERSION")
            ))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self {
            base: base.trim_end_matches('/').to_string(),
            client,
        }
    }

    /// Download URL for the reduced database, optionally since a change date.
    pub fn url(&self, since: Option<&str>) -> String {
        match since.filter(|s| validate_change_date(s)) {
            Some(s) => format!("{}/fv_download.php?reduced&deltadate={s}", self.base),
            None => format!("{}/fv_download.php?reduced", self.base),
        }
    }

    pub fn fetch(&self, since: Option<&str>) -> Result<Fetch, FvError> {
        let url = self.url(since);
        let resp = self
            .client
            .get(&url)
            .send()
            .map_err(|e| FvError::Http(e.to_string()))?;
        let status = resp.status().as_u16();
        let date = header_date(&resp)?;
        match status {
            204 => Ok(Fetch::UpToDate {
                change_date: since.map(str::to_string),
            }),
            200 => {
                let body = drain(resp)?;
                decode(&body, date)
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| FvError::Malformed("Weiterleitung ohne Ziel".into()))?;
                let base =
                    reqwest::Url::parse(&url).map_err(|e| FvError::Malformed(e.to_string()))?;
                let target = base
                    .join(location)
                    .map_err(|e| FvError::Malformed(e.to_string()))?;
                let second = self
                    .client
                    .get(target)
                    .send()
                    .map_err(|e| FvError::Http(e.to_string()))?;
                let status = second.status().as_u16();
                if status != 200 {
                    return Err(FvError::Status(status));
                }
                let body = drain(second)?;
                decode(&body, date)
            }
            other => Err(FvError::Status(other)),
        }
    }
}

fn header_date(resp: &reqwest::blocking::Response) -> Result<Option<String>, FvError> {
    let Some(value) = resp.headers().get("FVDB_ChangeDate_ISO") else {
        return Ok(None);
    };
    let text = value
        .to_str()
        .map_err(|_| FvError::Malformed("Änderungsdatum nicht lesbar".into()))?
        .trim()
        .to_string();
    if validate_change_date(&text) {
        Ok(Some(text))
    } else {
        Err(FvError::Malformed(format!("ungültiges Datum: {text}")))
    }
}

fn drain(resp: reqwest::blocking::Response) -> Result<Vec<u8>, FvError> {
    drain_limited(resp, MAX_DB_BYTES)
}

/// Read at most `limit` bytes; never buffers more than that from a server.
fn drain_limited(resp: reqwest::blocking::Response, limit: usize) -> Result<Vec<u8>, FvError> {
    use std::io::Read;
    if resp.content_length().is_some_and(|n| n > limit as u64) {
        return Err(FvError::TooLarge);
    }
    let mut bytes = Vec::new();
    resp.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| FvError::Http(e.to_string()))?;
    if bytes.len() > limit {
        return Err(FvError::TooLarge);
    }
    Ok(bytes)
}

/// Decide from the ZIP entry name whether this is a delta or the full database.
fn decode(body: &[u8], date: Option<String>) -> Result<Fetch, FvError> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(body))
        .map_err(|e| FvError::Zip(e.to_string()))?;
    let mut found: Option<(bool, String, String)> = None;
    for i in 0..archive.len().min(8) {
        let mut file = archive
            .by_index(i)
            .map_err(|e| FvError::Zip(e.to_string()))?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().to_string();
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".cfg") {
            continue;
        }
        let mut raw = Vec::new();
        file.by_ref()
            .take(MAX_DB_BYTES as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|e| FvError::Zip(e.to_string()))?;
        if raw.len() > MAX_DB_BYTES {
            return Err(FvError::TooLarge);
        }
        let text = String::from_utf8_lossy(&raw)
            .trim_start_matches('\u{feff}')
            .to_string();
        found = Some((lower.contains("delta"), name, text));
        break;
    }
    let Some((is_delta, _name, keydb)) = found else {
        return Err(FvError::Zip("kein KEYDB-Eintrag im Archiv".into()));
    };
    if keydb.trim().is_empty() {
        return Err(FvError::Zip("KEYDB-Eintrag ist leer".into()));
    }
    Ok(if is_delta {
        Fetch::Delta {
            change_date: date,
            keydb,
        }
    } else {
        Fetch::Full {
            change_date: date,
            keydb,
        }
    })
}

/// Disc id of one KEYDB line (`0x` optional, case-insensitive).
fn key_of(line: &str) -> Option<String> {
    let l = line.trim();
    if l.is_empty() || l.starts_with(';') || l.starts_with('#') {
        return None;
    }
    let (left, _) = l.split_once('=')?;
    let id = left.trim().to_ascii_lowercase();
    let id = id.strip_prefix("0x").unwrap_or(&id).to_string();
    (id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

/// Merge delta lines into an existing KEYDB text: by disc id, replace or
/// append; comments and the order of existing lines survive. Key lines
/// without a disc id (`| PK |`, `| DK |`, `| HC |`) are taken over when the
/// existing text does not have them yet.
pub fn merge_delta(existing: &str, delta: &str) -> String {
    let mut out: Vec<String> = existing.lines().map(str::to_string).collect();
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, line) in out.iter().enumerate() {
        if let Some(id) = key_of(line) {
            index.insert(id, i);
        }
    }
    for line in delta.lines() {
        let l = line.trim();
        let Some(id) = key_of(l) else {
            if l.starts_with('|') && !out.iter().any(|o| o.trim() == l) {
                out.push(l.to_string());
            }
            continue;
        };
        match index.get(&id).copied() {
            Some(i) => out[i] = l.to_string(),
            None => {
                index.insert(id, out.len());
                out.push(l.to_string());
            }
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Complete KEYDB line for one disc id, if present.
pub fn lookup_line(text: &str, disc_id: &str) -> Option<String> {
    let want = disc_id.trim().to_ascii_lowercase();
    let want = want.strip_prefix("0x").unwrap_or(&want);
    if want.len() != 40 || !want.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    text.lines().find_map(|line| {
        let id = key_of(line)?;
        (id == want).then(|| line.trim().to_string())
    })
}

/// BD+ conversion table as delivered by `fv_bdplus.php`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BdPlusDownload {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// 40 hex characters, optional `0x`, case-insensitive → lowercase id.
fn normalize_disc_id(disc_id: &str) -> Option<String> {
    let id = disc_id.trim().to_ascii_lowercase();
    let id = id.strip_prefix("0x").unwrap_or(&id).to_string();
    (id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

/// File name libbdplus expects: 32 hex digits of the media key first, at least
/// 36 characters, ending in `.bin`, no path separators.
pub fn valid_table_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if name.len() < 36
        || !lower.ends_with(".bin")
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':') // Windows: Alternate Data Stream
        || name.contains("..")
    {
        return false;
    }
    name.as_bytes()[..32].iter().all(u8::is_ascii_hexdigit)
}

fn table_file_name(resp: &reqwest::blocking::Response) -> Option<String> {
    for value in resp.headers().get_all("content-disposition") {
        let Ok(text) = value.to_str() else { continue };
        let lower = text.to_ascii_lowercase();
        let Some(at) = lower.find("filename=") else {
            continue;
        };
        let after = &text[at + "filename=".len()..];
        let raw = after.split(';').next().unwrap_or(after).trim();
        let name = raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw)
            .trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

impl FvOnline {
    /// Per-disc endpoint for BD+ conversion tables.
    pub fn bdplus_url(&self, disc_id: &str) -> Result<String, FvError> {
        let id = normalize_disc_id(disc_id).ok_or_else(|| FvError::BadName("Disc-ID".into()))?;
        Ok(format!("{}/fv_bdplus.php?discid={id}", self.base))
    }

    pub fn fetch_bdplus_table(&self, disc_id: &str) -> Result<BdPlusDownload, FvError> {
        let url = self.bdplus_url(disc_id)?;
        let resp = self
            .client
            .get(&url)
            .send()
            .map_err(|e| FvError::Http(e.to_string()))?;
        match resp.status().as_u16() {
            200 => {
                let name =
                    table_file_name(&resp).ok_or_else(|| FvError::BadName("fehlt".into()))?;
                if !valid_table_name(&name) {
                    return Err(FvError::BadName(name));
                }
                let bytes = drain_limited(resp, 4 * 1024 * 1024)?;
                if !(2..=4 * 1024 * 1024).contains(&bytes.len()) {
                    return Err(FvError::Malformed("Tabelle hat unzulässige Größe".into()));
                }
                Ok(BdPlusDownload {
                    file_name: name,
                    bytes,
                })
            }
            404 => Err(FvError::NoTable),
            other => Err(FvError::Status(other)),
        }
    }
}
