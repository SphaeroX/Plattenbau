//! Tolerant reader for the community `KEYDB.cfg`.
//!
//! Only presence flags are exposed, never keys themselves.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeydbEntry {
    pub disc_id: String,
    pub has_vuk: bool,
    pub has_unit_keys: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeydbSummary {
    pub path: Option<PathBuf>,
    pub exists: bool,
    pub entries: u64,
    pub with_vuk: u64,
    pub with_unit_keys: u64,
    /// Age in whole days, for the settings card.
    pub age_days: Option<u64>,
}

impl KeydbSummary {
    fn of(path: &Path) -> Self {
        Self {
            path: Some(path.to_path_buf()),
            ..Default::default()
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_hex32(s: &str) -> bool {
    let t = s.trim();
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Key value; accepts a `0x` prefix and the `<count>-` prefix of unit keys.
fn key_value(field: &str) -> Option<&str> {
    let t = field.trim();
    let t = t.split(';').next().unwrap_or(t).trim();
    let t = t.rsplit_once('-').map(|(_, k)| k).unwrap_or(t).trim();
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    is_hex32(t).then_some(t)
}

/// Parse one line; `None` for comments, blanks and malformed lines.
fn parse_line(line: &str) -> Option<KeydbEntry> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
        return None;
    }
    let (id, value) = line.split_once('=')?;
    let id = id.trim().to_ascii_lowercase();
    // Community files prefix ids with `0x`; accept both spellings.
    let id = id.strip_prefix("0x").unwrap_or(&id).to_string();
    if !valid_id(&id) {
        return None;
    }
    if value.contains('|') {
        let fields: Vec<&str> = value.split('|').collect();
        let mut has_vuk = false;
        let mut has_unit_keys = false;
        for (i, f) in fields.iter().enumerate().skip(1) {
            if key_value(f).is_none() {
                continue;
            }
            let prev = fields[i - 1].trim();
            if prev == "U" {
                has_unit_keys = true;
            } else if prev == "V" {
                has_vuk = true;
            } else if key_value(fields[i - 1]).is_some() {
                // Bare key after another key: first one is the VUK, the rest are unit keys.
                if has_vuk {
                    has_unit_keys = true;
                } else {
                    has_vuk = true;
                }
            } else if i == 1 {
                has_vuk = true;
            }
        }
        return Some(KeydbEntry {
            disc_id: id,
            has_vuk,
            has_unit_keys,
        });
    }
    let legacy: Vec<&str> = value.split(';').collect();
    Some(KeydbEntry {
        disc_id: id,
        has_vuk: legacy.get(1).is_some_and(|f| key_value(f).is_some()),
        has_unit_keys: false,
    })
}

/// Parse a whole text; malformed lines are skipped individually.
pub fn parse_keydb(text: &str) -> Vec<KeydbEntry> {
    text.lines().filter_map(parse_line).collect()
}

fn summary_of(path: &Path) -> KeydbSummary {
    let mut s = KeydbSummary::of(path);
    let Ok(file) = std::fs::File::open(path) else {
        return s;
    };
    s.exists = true;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if let Some(e) = parse_line(&line) {
            s.entries += 1;
            s.with_vuk += e.has_vuk as u64;
            s.with_unit_keys += e.has_unit_keys as u64;
        }
    }
    s
}

struct Cached {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
    summary: KeydbSummary,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

/// Cached summary; re-reads only when path, size or mtime changed.
pub fn summarize(path: &Path) -> KeydbSummary {
    let meta = std::fs::metadata(path);
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = meta.as_ref().ok().and_then(|m| m.modified().ok());
    let mut summary = if let Ok(guard) = CACHE.lock()
        && let Some(c) = guard.as_ref()
        && c.path == path
        && c.len == len
        && c.modified == modified
    {
        c.summary.clone()
    } else {
        let summary = summary_of(path);
        if let Ok(mut guard) = CACHE.lock() {
            *guard = Some(Cached {
                path: path.to_path_buf(),
                len,
                modified,
                summary: summary.clone(),
            });
        }
        summary
    };
    // Age is computed per call so it stays right while the file is unchanged.
    summary.age_days = modified.map(|m| {
        SystemTime::now()
            .duration_since(m)
            .map(|d| d.as_secs() / 86_400)
            .unwrap_or(0)
    });
    summary
}

/// Entry for one disc id, if present.
pub fn lookup(path: &Path, disc_id: &str) -> Option<KeydbEntry> {
    let id = disc_id.trim().to_ascii_lowercase();
    let file = std::fs::File::open(path).ok()?;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if let Some(e) = parse_line(&line)
            && e.disc_id == id
        {
            return Some(e);
        }
    }
    None
}

/// True when the KEYDB has a Unit Key for this disc (UHD without LibreDrive).
pub fn has_unit_keys(path: &Path, disc_id: &str) -> bool {
    lookup(path, disc_id).is_some_and(|e| e.has_unit_keys)
}

fn first_existing(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths.into_iter().find(|p| p.is_file())
}

/// Override first, then `%APPDATA%\aacs`, then `%ProgramData%\aacs`.
pub fn resolve_keydb_path(
    override_path: Option<&Path>,
    appdata: Option<&Path>,
    programdata: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(p) = override_path.filter(|p| !p.as_os_str().is_empty()) {
        return first_existing([p.to_path_buf()]);
    }
    first_existing(
        [
            appdata.map(|a| a.join("aacs/KEYDB.cfg")),
            programdata.map(|p| p.join("aacs/KEYDB.cfg")),
        ]
        .into_iter()
        .flatten(),
    )
}
