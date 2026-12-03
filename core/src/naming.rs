//! Jellyfin/Kodi file and folder names for archived titles.
//!
//! Series: `<root>/Serien/<Serie> (<Jahr>)/Season SS/<Serie> (<Jahr>) - SxxEyy - <Titel>.mkv`
//! Movies: `<root>/Filme/<Titel> (<Jahr>)/<Titel> (<Jahr>).mkv`
//! Extras: subfolders `featurettes`, `behind the scenes`, `trailers`, `extras`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::matching::{Assignment, ExtraKind, PlanItem};
use crate::metadata::Episode;

/// Longest path we produce (Windows MAX_PATH 260 minus headroom for `.part` etc.).
pub const MAX_PATH_CHARS: usize = 240;

const PLACEHOLDERS: [&str; 7] = [
    "{serie}",
    "{jahr}",
    "{staffel}",
    "{staffel:02}",
    "{episode}",
    "{episode:02}",
    "{titel}",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NamingConfig {
    pub series_template: String,
    pub movie_template: String,
    pub series_dir: String,
    pub movies_dir: String,
    /// Year in the series/movie folder name (`Lost (2004)` vs. `Lost`).
    pub folder_year: bool,
}

impl Default for NamingConfig {
    fn default() -> Self {
        Self {
            series_template: "{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}".into(),
            movie_template: "{titel} ({jahr})".into(),
            series_dir: "Serien".into(),
            movies_dir: "Filme".into(),
            folder_year: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MediaRef {
    Series { title: String, year: Option<i32> },
    Movie { title: String, year: Option<i32> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Collision {
    Skip,
    Overwrite,
    Rename,
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Make one path component valid on Windows while keeping it readable.
pub fn sanitize_file_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        match c {
            ':' => out.push_str(" -"),
            '/' | '\\' => out.push('-'),
            '<' | '>' | '|' | '*' => out.push(' '),
            '?' | '"' => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_end_matches(['.', ' ']).trim().to_string();
    if trimmed.is_empty() {
        return "_".into();
    }
    let (stem, ext) = match trimmed.split_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (trimmed.clone(), String::new()),
    };
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem.trim())) {
        return format!("{stem}_{ext}");
    }
    trimmed
}

/// Check that a template only uses known placeholders and is not empty.
pub fn validate_template(t: &str) -> Result<(), String> {
    if t.trim().is_empty() {
        return Err("Die Vorlage ist leer.".into());
    }
    let mut rest = t;
    while let Some(start) = rest.find('{') {
        let Some(len) = rest[start..].find('}') else {
            return Err("Eine geschweifte Klammer ist nicht geschlossen.".into());
        };
        let ph = &rest[start..start + len + 1];
        if !PLACEHOLDERS.contains(&ph) {
            return Err(format!(
                "Unbekannter Platzhalter {ph}. Erlaubt: {}",
                PLACEHOLDERS.join(", ")
            ));
        }
        rest = &rest[start + len + 1..];
    }
    Ok(())
}

/// Fill a template. Empty groups like ` ()` and dangling ` - ` are removed.
pub fn render_template(
    t: &str,
    show: &str,
    year: Option<i32>,
    season: u32,
    episodes: &[u32],
    title: &str,
) -> String {
    let first = episodes.first().copied().unwrap_or(0);
    let ep02 = match episodes {
        [] => String::new(),
        [one] => format!("{one:02}"),
        [a, .., b] => format!("{a:02}-E{b:02}"),
    };
    let s = t
        .replace("{serie}", show)
        .replace("{jahr}", &year.map(|y| y.to_string()).unwrap_or_default())
        .replace("{staffel:02}", &format!("{season:02}"))
        .replace("{staffel}", &season.to_string())
        .replace("{episode:02}", &ep02)
        .replace("{episode}", &first.to_string())
        .replace("{titel}", title);
    let s = s.replace(" ()", "").replace("()", "");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = s.trim().to_string();
    while s.ends_with(" -") || s.ends_with('-') {
        s = s.trim_end_matches('-').trim_end().to_string();
    }
    s.trim_start_matches("- ").to_string()
}

fn show_folder(title: &str, year: Option<i32>) -> String {
    sanitize_file_name(&match year {
        Some(y) => format!("{title} ({y})"),
        None => title.to_string(),
    })
}

fn extra_folder(kind: ExtraKind) -> &'static str {
    match kind {
        ExtraKind::Featurette => "featurettes",
        ExtraKind::BehindTheScenes => "behind the scenes",
        ExtraKind::Trailer => "trailers",
        ExtraKind::Other => "extras",
    }
}

/// Join `dir` + `<name>.<ext>`, shortening `name` so the full path fits [`MAX_PATH_CHARS`].
fn fit(dir: PathBuf, name: &str, ext: &str) -> PathBuf {
    let base = dir.to_string_lossy().chars().count() + 1 + ext.len() + 1;
    let budget = MAX_PATH_CHARS.saturating_sub(base).max(8);
    let mut n: String = name.chars().take(budget).collect();
    if n.chars().count() < name.chars().count() {
        n = sanitize_file_name(n.trim_end());
    }
    dir.join(format!("{n}.{ext}"))
}

/// Target path of a plan item, `None` for ignored items.
pub fn item_path(
    root: &Path,
    cfg: &NamingConfig,
    media: &MediaRef,
    item: &PlanItem,
    episodes: &[Episode],
    ext: &str,
) -> Option<PathBuf> {
    item_path_in(
        &media_folder(root, cfg, media),
        cfg,
        media,
        item,
        episodes,
        ext,
    )
}

/// Like [`item_path`], with the series/movie folder given (an existing or
/// hand-picked one).
pub fn item_path_in(
    media_dir: &Path,
    cfg: &NamingConfig,
    media: &MediaRef,
    item: &PlanItem,
    episodes: &[Episode],
    ext: &str,
) -> Option<PathBuf> {
    let media_dir = media_dir.to_path_buf();
    match (&item.assignment, media) {
        (Assignment::Ignore, _) => None,
        (Assignment::Extra { extra, name }, _) => Some(fit(
            media_dir.join(extra_folder(*extra)),
            &sanitize_file_name(name),
            ext,
        )),
        (Assignment::Unreadable { .. }, _) => None,
        (
            a @ (Assignment::Episodes { .. } | Assignment::NamedEpisodes { .. }),
            MediaRef::Series { title, year },
        ) => {
            let (season, numbers, custom) = a.episodes()?;
            let titles: Vec<&str> = match custom.map(str::trim).filter(|c| !c.is_empty()) {
                Some(c) => vec![c],
                None => numbers
                    .iter()
                    .filter_map(|n| {
                        episodes
                            .iter()
                            .find(|e| e.season == season && e.number == *n)
                    })
                    .map(|e| e.title.as_str())
                    .filter(|t| !t.is_empty())
                    .collect(),
            };
            let ep_title = sanitize_file_name(&titles.join(" & "));
            let ep_title = if titles.is_empty() {
                String::new()
            } else {
                ep_title
            };
            let name = render_template(
                &cfg.series_template,
                title,
                *year,
                season,
                numbers,
                &ep_title,
            );
            let dir = media_dir.join(format!("Season {season:02}"));
            Some(fit(dir, &sanitize_file_name(&name), ext))
        }
        (_, MediaRef::Movie { title, year })
        | (Assignment::Movie, MediaRef::Series { title, year }) => {
            let name = render_template(&cfg.movie_template, title, *year, 0, &[], title);
            Some(fit(media_dir, &sanitize_file_name(&name), ext))
        }
    }
}

/// Apply the collision strategy: `None` = skip this file.
pub fn resolve_collision(path: &Path, strategy: Collision) -> Option<PathBuf> {
    if !path.exists() {
        return Some(path.to_path_buf());
    }
    match strategy {
        Collision::Skip => None,
        Collision::Overwrite => Some(path.to_path_buf()),
        Collision::Rename => {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ext = path
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            let dir = path.parent().unwrap_or(Path::new(""));
            (2..1000)
                .map(|i| dir.join(format!("{stem} ({i}){ext}")))
                .find(|p| !p.exists())
        }
    }
}

/// Series or movie folder for `media` below `root` (where the manifest lives).
pub fn media_folder(root: &Path, cfg: &NamingConfig, media: &MediaRef) -> PathBuf {
    let (MediaRef::Series { title, year } | MediaRef::Movie { title, year }) = media;
    let year = year.filter(|_| cfg.folder_year);
    media_base(root, cfg, media).join(show_folder(title, year))
}

/// Archive subfolder (`Serien`/`Filme`) for `media`.
fn media_base(root: &Path, cfg: &NamingConfig, media: &MediaRef) -> PathBuf {
    match media {
        MediaRef::Series { .. } => root.join(&cfg.series_dir),
        MediaRef::Movie { .. } => root.join(&cfg.movies_dir),
    }
}

/// Folder name without a trailing year, lowercase, letters and digits only.
fn name_key(name: &str) -> String {
    let n = name.trim();
    let n = match n.rfind(" (") {
        Some(i)
            if n.ends_with(')')
                && n[i + 2..n.len() - 1].len() == 4
                && n[i + 2..n.len() - 1].chars().all(|c| c.is_ascii_digit()) =>
        {
            &n[..i]
        }
        _ => n,
    };
    n.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `(type, value)` of every `<uniqueid type="…">…</uniqueid>` in an NFO.
fn nfo_ids(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<uniqueid") {
        rest = &rest[i..];
        let Some(close) = rest.find('>') else { break };
        let head = &rest[..close];
        let kind = head
            .split("type=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap_or("")
            .to_lowercase();
        let body = &rest[close + 1..];
        let Some(end) = body.find("</uniqueid>") else {
            break;
        };
        out.push((kind, body[..end].trim().to_string()));
        rest = &body[end..];
    }
    out
}

/// IDs found in the NFO files of a media folder (`None` = no NFO).
fn folder_ids(dir: &Path) -> Option<Vec<(String, String)>> {
    let mut ids = Vec::new();
    let mut any = false;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("nfo"))
            && let Ok(xml) = std::fs::read_to_string(&p)
        {
            any = true;
            ids.extend(nfo_ids(&xml));
        }
    }
    any.then_some(ids)
}

/// An existing archive folder for `media`: same provider ID in its NFO, or
/// else the same name ignoring the year (only if its NFO names no other
/// show and exactly one folder matches).
pub fn find_media_folder(
    root: &Path,
    cfg: &NamingConfig,
    media: &MediaRef,
    ids: &crate::metadata::ExternalIds,
) -> Option<PathBuf> {
    let base = media_base(root, cfg, media);
    let wanted: Vec<(&str, &str)> = [
        ("tmdb", &ids.tmdb),
        ("imdb", &ids.imdb),
        ("tvdb", &ids.tvdb),
        ("tvmaze", &ids.tvmaze),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.as_deref().map(|v| (k, v)))
    .collect();
    let (MediaRef::Series { title, .. } | MediaRef::Movie { title, .. }) = media;
    let key = name_key(&sanitize_file_name(title));
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&base)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut by_name = Vec::new();
    for d in dirs {
        let found = folder_ids(&d);
        if let Some(found) = &found
            && found
                .iter()
                .any(|(k, v)| wanted.iter().any(|(wk, wv)| k == wk && v == wv))
        {
            return Some(d);
        }
        let name = d.file_name().map(|n| n.to_string_lossy().into_owned());
        if name.is_some_and(|n| !key.is_empty() && name_key(&n) == key) {
            // An NFO with IDs of the same provider but other values = other show.
            let conflict =
                found.is_some_and(|f| f.iter().any(|(k, _)| wanted.iter().any(|(wk, _)| k == wk)));
            if !conflict {
                by_name.push(d);
            }
        }
    }
    (by_name.len() == 1).then(|| by_name.remove(0))
}

/// Folder for `media`: `custom` (a name below `Serien`/`Filme` or an
/// absolute path) or else the default from [`media_folder`].
pub fn resolve_media_folder(
    root: &Path,
    cfg: &NamingConfig,
    media: &MediaRef,
    custom: Option<&str>,
) -> PathBuf {
    match custom.map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) if Path::new(c).is_absolute() => PathBuf::from(c),
        Some(c) => media_base(root, cfg, media).join(sanitize_file_name(c)),
        None => media_folder(root, cfg, media),
    }
}
