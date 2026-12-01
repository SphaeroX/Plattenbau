//! Screen-Pass detection and resolution.
//!
//! Obfuscated discs ship many equally long playlists that replay the same
//! segments in another order. libbluray without Java cannot know the right one,
//! so this module collects honest signals (`disc.inf`, BD-J jump commands) and
//! falls back to a deterministic heuristic. Only signals count as confirmed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::source::Title;

use super::PLAYLIST_DIR;

/// Minimum size of a suspicious group.
const MIN_GROUP: usize = 5;
const DURATION_TOLERANCE_SECS: f64 = 1.0;
const MIN_OVERLAP: f64 = 0.5;

/// `disc.inf` values written by AnyDVD/Xreveal (never written by us).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscInf {
    /// Playlists in the preferred order (first = default).
    pub playlists: Vec<u32>,
    pub speedmenu: Option<bool>,
}

/// Whether the disc was recognized as obfuscated and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObfuscationSource {
    Override,
    DiscInf,
    BdjHint,
    Heuristic,
}

/// A playlist choice with its confidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Override(u32),
    DiscInf(u32),
    BdjHint(u32),
    Heuristic(u32, i32),
}

impl Verdict {
    pub fn playlist(self) -> u32 {
        match self {
            Verdict::Override(p)
            | Verdict::DiscInf(p)
            | Verdict::BdjHint(p)
            | Verdict::Heuristic(p, _) => p,
        }
    }

    pub fn source(self) -> ObfuscationSource {
        match self {
            Verdict::Override(_) => ObfuscationSource::Override,
            Verdict::DiscInf(_) => ObfuscationSource::DiscInf,
            Verdict::BdjHint(_) => ObfuscationSource::BdjHint,
            Verdict::Heuristic(_, _) => ObfuscationSource::Heuristic,
        }
    }
}

/// Playlists that look like rotations of the same content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistGroup {
    /// Indexes into the title slice, in disc order.
    pub indexes: Vec<usize>,
}

/// Report for the analysis and the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObfuscationReport {
    pub group_size: usize,
    pub source: ObfuscationSource,
    pub playlist: u32,
    /// Only heuristic picks warn.
    #[serde(default)]
    pub warning: Option<String>,
}

/// Parse a `disc.inf` tolerant of case, spacing and separators.
pub fn parse_disc_inf(text: &str) -> DiscInf {
    let mut inf = DiscInf::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "playlists" => {
                for token in value.split([',', ';', ' ', '\t']) {
                    let token = token.trim();
                    if !token.is_empty()
                        && token.len() <= 5
                        && token.bytes().all(|b| b.is_ascii_digit())
                        && let Ok(n) = token.parse::<u32>()
                        && n > 0
                        && !inf.playlists.contains(&n)
                    {
                        inf.playlists.push(n);
                    }
                }
            }
            "speedmenu" => match value.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" => inf.speedmenu = Some(true),
                "false" | "no" | "0" => inf.speedmenu = Some(false),
                _ => {}
            },
            _ => {}
        }
    }
    inf
}

/// Read `disc.inf` from the disc root; missing file → defaults.
pub fn read_disc_inf(root: &Path) -> DiscInf {
    std::fs::read_to_string(root.join(super::DISC_INF))
        .map(|t| parse_disc_inf(&t))
        .unwrap_or_default()
}

/// Extract `PlayPL` (0x51) playlist numbers from the movie object table.
///
/// Best effort: every problem yields an empty list instead of an error.
pub fn bdj_hints(root: &Path) -> Vec<u32> {
    let Ok(bytes) = std::fs::read(root.join(super::BDMV_DIR).join("MovieObject.bdmv")) else {
        return Vec::new();
    };
    if !bytes.starts_with(b"MOBJ") || bytes.get(4..8) != Some(b"0200") {
        return Vec::new();
    }
    let mut hints = Vec::new();
    for window in bytes[8..].windows(4) {
        if window[0] != 0x51 {
            continue;
        }
        let raw = (u32::from(window[1]) << 16) | (u32::from(window[2]) << 8) | u32::from(window[3]);
        // `disc.inf`-style files store a leading zero; real tables put the
        // playlist first and padding behind it.
        let playlist = if raw > u32::from(u16::MAX) {
            raw >> 8
        } else {
            raw
        };
        if playlist > 0 && !hints.contains(&playlist) {
            hints.push(playlist);
        }
    }
    hints
}

fn segments(t: &Title) -> &[crate::source::BluraySegment] {
    t.bluray
        .as_ref()
        .map(|b| b.segments.as_slice())
        .unwrap_or(&[])
}

fn durations_agree(a: &Title, b: &Title) -> bool {
    (a.duration_secs - b.duration_secs).abs() <= DURATION_TOLERANCE_SECS
}

/// Share of `a`'s segments that occur in `b` (same clip, overlapping range).
fn overlap(a: &Title, b: &Title) -> f64 {
    let (x, y) = (segments(a), segments(b));
    if x.is_empty() || y.is_empty() {
        return 0.0;
    }
    let hit = x
        .iter()
        .filter(|s| {
            y.iter()
                .any(|o| o.clip == s.clip && s.in_ticks < o.out_ticks && o.in_ticks < s.out_ticks)
        })
        .count();
    hit as f64 / x.len() as f64
}

fn similar(a: &Title, b: &Title) -> bool {
    durations_agree(a, b) && overlap(a, b) >= MIN_OVERLAP && overlap(b, a) >= MIN_OVERLAP
}

/// Group playlists that share duration and segments; only groups of five or more.
pub fn group_playlists(titles: &[Title]) -> Vec<PlaylistGroup> {
    // A pair is always worth scoring (two cuts), but only five or more equal
    // playlists count as suspicious.
    let minimum = if titles.len() <= 2 {
        titles.len()
    } else {
        MIN_GROUP
    };
    let usable = |t: &Title| !segments(t).is_empty();
    let mut used = vec![false; titles.len()];
    let mut groups = Vec::new();
    for i in 0..titles.len() {
        if used[i] || !usable(&titles[i]) {
            continue;
        }
        let mut indexes = vec![i];
        for (j, other) in titles.iter().enumerate().skip(i + 1) {
            if !used[j] && usable(other) && similar(&titles[i], other) {
                indexes.push(j);
            }
        }
        if indexes.len() >= minimum {
            for &k in &indexes {
                used[k] = true;
            }
            groups.push(PlaylistGroup { indexes });
        }
    }
    groups
}

/// Plausibility: monotone clip order, few repeats, many clips, more audio tracks.
pub fn score(titles: &[Title], group: &PlaylistGroup, index: usize) -> i32 {
    let Some(title) = titles.get(index) else {
        return i32::MIN;
    };
    let segs = segments(title);
    let mut score = 0;
    let mut previous: Option<&str> = None;
    let mut seen: HashSet<&str> = HashSet::new();
    for seg in segs {
        if let Some(prev) = previous {
            if prev < seg.clip.as_str() {
                score += 2;
            } else if prev == seg.clip.as_str() {
                score -= 1;
            } else {
                score -= 3;
            }
        }
        if !seen.insert(seg.clip.as_str()) {
            score -= 1;
        }
        previous = Some(seg.clip.as_str());
    }
    score += seen.len() as i32 * 2;
    score += title.audio.len() as i32 * 3;
    score += title.chapters.len() as i32;

    let all: HashSet<&str> = group
        .indexes
        .iter()
        .flat_map(|&i| segments(&titles[i]))
        .map(|s| s.clip.as_str())
        .collect();
    score -= all.difference(&seen).count() as i32 * 3;
    score
}

/// Choose a playlist: override > `disc.inf` > BD-J hint > heuristic.
pub fn resolve(
    titles: &[Title],
    disc_inf: &[u32],
    hints: &[u32],
    override_playlist: Option<u32>,
) -> Option<Verdict> {
    if let Some(p) = override_playlist
        && titles.iter().any(|t| t.number == p)
    {
        return Some(Verdict::Override(p));
    }
    if let Some(&p) = disc_inf
        .iter()
        .find(|p| titles.iter().any(|t| t.number == **p))
        .or_else(|| disc_inf.first())
    {
        return Some(Verdict::DiscInf(p));
    }
    if let Some(&p) = hints
        .iter()
        .find(|p| titles.iter().any(|t| t.number == **p))
        .or_else(|| hints.first())
    {
        return Some(Verdict::BdjHint(p));
    }
    let best = group_playlists(titles)
        .into_iter()
        .flat_map(|g| {
            g.indexes
                .iter()
                .map(|&i| (i, score(titles, &g, i)))
                .collect::<Vec<_>>()
        })
        .max_by_key(|(_, s)| *s)?;
    Some(Verdict::Heuristic(titles[best.0].number, best.1))
}

/// Apply a verdict: select the pick, keep alternatives visible but deselected.
pub fn apply_verdict(titles: &mut [Title], verdict: &Verdict) -> Option<ObfuscationReport> {
    let playlist = verdict.playlist();
    let picked = titles.iter().position(|t| t.number == playlist)?;
    let groups = group_playlists(titles);
    let members: Vec<usize> = groups
        .iter()
        .find(|g| g.indexes.contains(&picked))
        .map(|g| g.indexes.clone())
        .unwrap_or_else(|| vec![picked]);
    let source = verdict.source();
    let chosen = if source == ObfuscationSource::Heuristic {
        crate::source::ObfuscationVerdict::Suspected
    } else {
        crate::source::ObfuscationVerdict::Confirmed
    };
    for &i in &members {
        if let Some(info) = titles[i].bluray.as_mut() {
            info.obfuscated = true;
        }
        titles[i].selected = i == picked;
        titles[i].obfuscation = Some(if i == picked {
            chosen
        } else {
            crate::source::ObfuscationVerdict::Alternative
        });
    }
    Some(ObfuscationReport {
        group_size: members.len(),
        source,
        playlist,
        warning: (source == ObfuscationSource::Heuristic)
            .then(|| "Playlist-Verschleierung erkannt, bitte prüfen.".to_string()),
    })
}

/// `%APPDATA%\bluray\playlists.json`.
pub fn default_overrides_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("bluray").join("playlists.json"))
}

/// Read remembered choices; a broken file is empty plus a warning.
pub fn load_overrides(path: &Path) -> (HashMap<String, u32>, Option<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (HashMap::new(), None);
    };
    match serde_json::from_str::<HashMap<String, u32>>(&text) {
        Ok(map) => (map, None),
        Err(_) => (
            HashMap::new(),
            Some(format!(
                "{} ist beschädigt und wird ignoriert.",
                path.display()
            )),
        ),
    }
}

/// Remember a playlist for a disc id, atomically.
pub fn set_override(disc_id: &str, playlist: u32, path: &Path) -> std::io::Result<()> {
    let (mut map, _) = load_overrides(path);
    map.insert(disc_id.to_string(), playlist);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(&map).unwrap_or_else(|_| "{}".into());
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

/// Convenience: is this a Blu-ray playlist directory?
pub fn has_playlists(root: &Path) -> bool {
    root.join(PLAYLIST_DIR).is_dir()
}
