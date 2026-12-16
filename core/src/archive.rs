//! Archive safety: free-space check, `.part` files, checksums manifest, verification
//! and an index of already archived episodes.
//!
//! Manifest: `<series or movie folder>/.plattenbau/manifest.json`.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Extra free space kept on the target drive.
pub const RESERVE_MB: f64 = 1024.0;
const MANIFEST_DIR: &str = ".plattenbau";
const MANIFEST: &str = "manifest.json";
const EXTRA_DIRS: [&str; 4] = ["extras", "featurettes", "behind the scenes", "trailers"];

pub trait DiskSpace: Send + Sync {
    /// Free bytes on the volume holding `path` (the path itself may not exist yet).
    fn free_bytes(&self, path: &Path) -> Option<u64>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemDiskSpace;

/// Nearest existing folder at or above `path`. A folder, not a file:
/// `GetDiskFreeSpaceExW` fails for a file path, and the target of a retried
/// job already exists as a file once its first episode was written.
fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|p| p.is_dir()).map(Path::to_path_buf)
}

impl DiskSpace for SystemDiskSpace {
    #[cfg(windows)]
    fn free_bytes(&self, path: &Path) -> Option<u64> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let dir = existing_ancestor(path)?;
        let wide: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free = 0u64;
        // SAFETY: valid NUL-terminated path; output pointers are valid or null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }

    #[cfg(not(windows))]
    fn free_bytes(&self, path: &Path) -> Option<u64> {
        existing_ancestor(path).map(|_| u64::MAX)
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum SpaceError {
    #[error(
        "Nicht genug Speicherplatz auf dem Ziel: benötigt ca. {needed_gb:.1} GB (+ 1 GB Reserve), frei {free_gb:.1} GB."
    )]
    NotEnough { needed_gb: f64, free_gb: f64 },
    #[error("Freier Speicherplatz für „{0}“ konnte nicht ermittelt werden.")]
    Unknown(String),
}

#[derive(Debug, Error, PartialEq)]
pub enum TargetError {
    #[error("Es ist kein Archiv-Ordner gewählt.")]
    NotChosen,
    #[error(
        "Der Archiv-Ordner „{0}“ existiert nicht. Ist die richtige Festplatte angeschlossen? Bitte den Ordner unter „Neue Disc“ neu wählen."
    )]
    Missing(String),
}

/// The archive root has to exist already. It is remembered between sessions,
/// and another drive can get the same letter: creating it silently would
/// rebuild a path from the old drive on the new one.
pub fn require_target_root(root: &Path) -> Result<(), TargetError> {
    if root.as_os_str().is_empty() {
        return Err(TargetError::NotChosen);
    }
    if root.is_dir() {
        Ok(())
    } else {
        Err(TargetError::Missing(root.display().to_string()))
    }
}

/// Create `dir` with its missing parents. Returns the folders that were new,
/// outermost first, so a failed run can take them away again.
pub fn create_dirs(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut created: Vec<PathBuf> = dir
        .ancestors()
        .take_while(|p| !p.as_os_str().is_empty() && !p.exists())
        .map(Path::to_path_buf)
        .collect();
    created.reverse();
    std::fs::create_dir_all(dir)?;
    Ok(created)
}

/// Remove the folders of [`create_dirs`] that are still empty, innermost
/// first. A folder that holds anything stays, and so do its parents.
pub fn remove_empty_dirs(created: &[PathBuf]) {
    for dir in created.iter().rev() {
        // `remove_dir` refuses a folder that is not empty.
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
    }
}

/// Ok if `needed_mb` plus reserve fit on the volume of `target`.
pub fn check_space(disk: &dyn DiskSpace, target: &Path, needed_mb: f64) -> Result<(), SpaceError> {
    let free = disk
        .free_bytes(target)
        .ok_or_else(|| SpaceError::Unknown(target.display().to_string()))?;
    let free_mb = free as f64 / 1_000_000.0;
    if free_mb < needed_mb + RESERVE_MB {
        return Err(SpaceError::NotEnough {
            needed_gb: needed_mb / 1000.0,
            free_gb: free_mb / 1000.0,
        });
    }
    Ok(())
}

/// Sum of all regular file sizes below `source`.
pub fn tree_size_bytes(source: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(source) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            total += tree_size_bytes(&path);
        } else {
            total += meta.len();
        }
    }
    total
}

/// Estimated ISO size in MB: source tree plus 5 %.
pub fn iso_estimate_mb(source: &Path) -> f64 {
    tree_size_bytes(source) as f64 / 1_000_000.0 * 1.05
}

/// Free-space check before an ISO export (source size + 5 %).
pub fn check_iso_space(
    disk: &dyn DiskSpace,
    source: &Path,
    target: &Path,
) -> Result<(), SpaceError> {
    check_space(disk, target, iso_estimate_mb(source))
}

/// `file.mkv` → `file.mkv.part` (written by FFmpeg, renamed on success).
pub fn part_path(output: &Path) -> PathBuf {
    let mut s = output.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Remove leftover `*.part` files and MakeMKV work folders (`*.part`
/// directories) below `dir` (crashes, power loss). Returns the count.
pub fn cleanup_parts(dir: &Path) -> usize {
    let mut removed = 0;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    for e in entries.flatten() {
        let p = e.path();
        let is_part = p.extension().is_some_and(|x| x == "part");
        if p.is_dir() {
            if is_part {
                removed += usize::from(std::fs::remove_dir_all(&p).is_ok());
            } else {
                removed += cleanup_parts(&p);
            }
        } else if is_part && std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Series folder (parent of `Season XX` / extras folder) or movie folder of a file.
pub fn media_dir_for(file: &Path) -> PathBuf {
    let parent = file.parent().unwrap_or(Path::new(""));
    let name = parent
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.starts_with("season ") || EXTRA_DIRS.contains(&name.as_str()) {
        parent.parent().unwrap_or(parent).to_path_buf()
    } else {
        parent.to_path_buf()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ManifestKind {
    #[default]
    Title,
    Backup,
    Iso,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    /// Relative to the media folder, forward slashes.
    pub file: String,
    pub size: u64,
    pub blake3: String,
    pub season: Option<u32>,
    pub episodes: Vec<u32>,
    pub source: String,
    pub profile: String,
    pub created: u64,
    /// Title jobs are normal exports; a full-disc backup never blocks them.
    #[serde(default)]
    pub kind: ManifestKind,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Manifest {
    entries: Vec<ManifestEntry>,
}

fn relative_file(path: &Path) -> String {
    path.strip_prefix(media_dir_for(path))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn tree_entries(
    dir: &Path,
    base: &Path,
    out: &mut Vec<(String, u64, bool)>,
) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let meta = entry.metadata()?;
        let rel = path
            .strip_prefix(base)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if meta.is_dir() {
            out.push((rel, 0, true));
            tree_entries(&path, base, out)?;
        } else {
            out.push((rel, meta.len(), false));
        }
    }
    Ok(())
}

/// Size and metadata hash of a backup tree (paths and sizes, not the
/// gigabytes of video). Fast enough to finish a 100 GB backup.
fn backup_tree(dir: &Path) -> std::io::Result<(u64, String)> {
    let mut entries = Vec::new();
    tree_entries(dir, dir, &mut entries)?;
    let mut hasher = blake3::Hasher::new();
    let mut size = 0u64;
    for (rel, len, is_dir) in entries {
        hasher.update(rel.as_bytes());
        hasher.update(&[u8::from(is_dir)]);
        hasher.update(&len.to_le_bytes());
        if !is_dir {
            size += len;
        }
    }
    Ok((size, hasher.finalize().to_hex().to_string()))
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

impl ManifestEntry {
    /// Hash and describe an archived file.
    pub fn describe(
        file: &Path,
        season: Option<u32>,
        episodes: Vec<u32>,
        source: &str,
        profile: &str,
    ) -> std::io::Result<Self> {
        let rel = relative_file(file);
        Ok(Self {
            file: rel,
            size: std::fs::metadata(file)?.len(),
            blake3: hash_file(file)?,
            season,
            episodes,
            source: source.into(),
            profile: profile.into(),
            created: now_secs(),
            kind: ManifestKind::Title,
        })
    }

    /// Describe a completed full-disc backup folder.
    pub fn describe_backup(dir: &Path, source: &str) -> std::io::Result<Self> {
        let (size, blake3) = backup_tree(dir)?;
        Ok(Self {
            file: relative_file(dir),
            size,
            blake3,
            season: None,
            episodes: Vec::new(),
            source: source.into(),
            profile: "MakeMKV-Backup".into(),
            created: now_secs(),
            kind: ManifestKind::Backup,
        })
    }

    /// Describe a completed ISO image (hash of the image file itself).
    pub fn describe_iso(iso_path: &Path, source: &str) -> std::io::Result<Self> {
        Ok(Self {
            file: relative_file(iso_path),
            size: std::fs::metadata(iso_path)?.len(),
            blake3: hash_file(iso_path)?,
            season: None,
            episodes: Vec::new(),
            source: source.into(),
            profile: "ISO".into(),
            created: now_secs(),
            kind: ManifestKind::Iso,
        })
    }

    /// Marker for a backup that has started but is not complete yet. It lets
    /// "Erneut" recognise an incomplete backup it may remove.
    pub fn backup_marker(dir: &Path, source: &str) -> Self {
        Self {
            file: relative_file(dir),
            size: 0,
            blake3: String::new(),
            season: None,
            episodes: Vec::new(),
            source: source.into(),
            profile: "MakeMKV-Backup".into(),
            created: now_secs(),
            kind: ManifestKind::Backup,
        }
    }
}

fn manifest_path(media_dir: &Path) -> PathBuf {
    media_dir.join(MANIFEST_DIR).join(MANIFEST)
}

fn load_manifest(media_dir: &Path) -> Manifest {
    std::fs::read_to_string(manifest_path(media_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_manifest(media_dir: &Path, m: &Manifest) -> std::io::Result<()> {
    let path = manifest_path(media_dir);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let text = serde_json::to_string_pretty(m).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

/// Add/replace the entry of `file` in its media folder's manifest.
pub fn add_to_manifest(file: &Path, entry: ManifestEntry) -> std::io::Result<()> {
    let dir = media_dir_for(file);
    let mut m = load_manifest(&dir);
    m.entries.retain(|e| e.file != entry.file);
    m.entries.push(entry);
    save_manifest(&dir, &m)
}

/// Remove the entry of `file` again. An empty manifest (and its hidden
/// folder) disappears so a failed start leaves the archive unchanged.
pub fn remove_from_manifest(file: &Path) -> std::io::Result<()> {
    let dir = media_dir_for(file);
    let rel = relative_file(file);
    let mut m = load_manifest(&dir);
    let before = m.entries.len();
    m.entries.retain(|e| e.file != rel);
    if m.entries.len() == before {
        return Ok(());
    }
    if m.entries.is_empty() {
        let path = manifest_path(&dir);
        let _ = std::fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        return Ok(());
    }
    save_manifest(&dir, &m)
}

/// Is `dir` recorded only by the start marker of a backup that never finished
/// (no hash yet)? Only such a folder may be cleaned up without asking.
pub fn has_unfinished_backup_marker(dir: &Path) -> bool {
    let media = media_dir_for(dir);
    let rel = relative_file(dir);
    load_manifest(&media)
        .entries
        .iter()
        .any(|e| e.kind == ManifestKind::Backup && e.file == rel && e.blake3.is_empty())
}

/// Is `dir` recorded as a full-disc backup in its media folder's manifest?
pub fn has_backup_manifest(dir: &Path) -> bool {
    let media = media_dir_for(dir);
    let rel = relative_file(dir);
    load_manifest(&media)
        .entries
        .iter()
        .any(|e| e.kind == ManifestKind::Backup && e.file == rel)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "path", rename_all = "camelCase")]
pub enum VerifyIssue {
    Missing(PathBuf),
    Changed(PathBuf),
}

fn find_manifests(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == MANIFEST_DIR) {
                if p.join(MANIFEST).is_file() {
                    out.push(dir.to_path_buf());
                }
            } else {
                find_manifests(&p, out);
            }
        }
    }
}

/// Recompute all checksums below `root` and report changed or missing files.
pub fn verify_archive(root: &Path) -> Vec<VerifyIssue> {
    let mut dirs = Vec::new();
    find_manifests(root, &mut dirs);
    let mut issues = Vec::new();
    for dir in dirs {
        for e in load_manifest(&dir).entries {
            let f = dir.join(&e.file);
            match e.kind {
                ManifestKind::Title | ManifestKind::Iso => match hash_file(&f) {
                    Err(_) => issues.push(VerifyIssue::Missing(f)),
                    Ok(h) if h != e.blake3 => issues.push(VerifyIssue::Changed(f)),
                    Ok(_) => {}
                },
                ManifestKind::Backup => match backup_tree(&f) {
                    Err(_) => issues.push(VerifyIssue::Missing(f)),
                    Ok((_, h)) if h != e.blake3 => issues.push(VerifyIssue::Changed(f)),
                    Ok(_) => {}
                },
            }
        }
    }
    issues
}

/// `(season, episode)` pairs already archived in a series folder.
pub fn archived_episodes(media_dir: &Path) -> BTreeSet<(u32, u32)> {
    load_manifest(media_dir)
        .entries
        .into_iter()
        .filter(|e| e.kind == ManifestKind::Title && media_dir.join(&e.file).is_file())
        .flat_map(|e| {
            let s = e.season;
            e.episodes
                .into_iter()
                .filter_map(move |n| s.map(|s| (s, n)))
        })
        .collect()
}

/// First episode after the highest archived one of `season` (1 if none).
pub fn next_unarchived_episode(done: &BTreeSet<(u32, u32)>, season: u32) -> u32 {
    done.iter()
        .filter(|(s, _)| *s == season)
        .map(|(_, e)| e + 1)
        .max()
        .unwrap_or(1)
}
