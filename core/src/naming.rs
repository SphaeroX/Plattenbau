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
}

impl Default for NamingConfig {
    fn default() -> Self {
        Self {
            series_template: "{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}".into(),
            movie_template: "{titel} ({jahr})".into(),
            series_dir: "Serien".into(),
            movies_dir: "Filme".into(),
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
    let (base_dir, folder) = match media {
        MediaRef::Series { title, year } => (root.join(&cfg.series_dir), show_folder(title, *year)),
        MediaRef::Movie { title, year } => (root.join(&cfg.movies_dir), show_folder(title, *year)),
    };
    let media_dir = base_dir.join(folder);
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
    match media {
        MediaRef::Series { title, year } => {
            root.join(&cfg.series_dir).join(show_folder(title, *year))
        }
        MediaRef::Movie { title, year } => {
            root.join(&cfg.movies_dir).join(show_folder(title, *year))
        }
    }
}
