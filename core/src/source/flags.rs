//! Heuristics that mark titles a user usually does not want to archive.

use serde::{Deserialize, Serialize};

use std::collections::{HashMap, HashSet};

use super::{Title, TitleFlag};

/// Thresholds (configurable later in the settings, Task_15).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FlagRules {
    /// Titles shorter than this are `Short`.
    pub min_secs: f64,
    /// Max difference for `Duplicate`.
    pub duplicate_tolerance_secs: f64,
    /// Relative tolerance for `PlayAll` sums.
    pub play_all_tolerance: f64,
}

impl Default for FlagRules {
    fn default() -> Self {
        Self {
            min_secs: 120.0,
            duplicate_tolerance_secs: 1.0,
            play_all_tolerance: 0.02,
        }
    }
}

/// True if some subset of `parts` sums to `target` within `tol` seconds.
fn subset_sum_matches(parts: &[u64], target: u64, tol: u64) -> bool {
    let max = (target + tol) as usize;
    let mut reach = vec![false; max + 1];
    reach[0] = true;
    for &p in parts {
        let p = p as usize;
        if p == 0 || p > max {
            continue;
        }
        for s in (p..=max).rev() {
            if reach[s - p] {
                reach[s] = true;
            }
        }
    }
    let lo = target.saturating_sub(tol) as usize;
    (lo.max(1)..=max).any(|s| reach[s])
}

/// Set `flags` and `selected` on every title.
pub fn flag_titles(titles: &mut [Title], rules: &FlagRules) {
    flag_titles_with_structure(titles, rules, &HashMap::new());
}

/// Physical segments of a title in play order (DVD: absolute cell sector
/// ranges from the IFO), by title number.
pub type Structure = HashMap<u32, Vec<(u64, u64)>>;

/// Is `t` made of exactly the segments of at least two other titles?
/// (A "play all" title; shared segments such as a common intro may repeat.)
fn structural_play_all(n: u32, structure: &Structure, skip: &[u32]) -> bool {
    let Some(own) = structure.get(&n) else {
        return false;
    };
    let own_set: HashSet<_> = own.iter().collect();
    let mut covered: HashSet<&(u64, u64)> = HashSet::new();
    let mut parts = 0;
    for (m, segs) in structure {
        if *m == n || skip.contains(m) || segs.is_empty() || segs == own {
            continue;
        }
        if segs.iter().all(|s| own_set.contains(s)) {
            parts += 1;
            covered.extend(segs.iter());
        }
    }
    parts >= 2 && covered.len() == own_set.len()
}

fn seg_len(s: &(u64, u64)) -> u64 {
    s.1.saturating_sub(s.0) + 1
}

/// Is `outer` exactly `inner` plus cells before and/or after it?
fn wraps(outer: &[(u64, u64)], inner: &[(u64, u64)]) -> bool {
    !inner.is_empty() && outer.len() > inner.len() && outer.windows(inner.len()).any(|w| w == inner)
}

/// A title that is another one plus leading or trailing cells adding less
/// than a second (filler of the authoring, e.g. a 0.48 s cell before every
/// episode) is the same content, not another cut: `Duplicate` of the title
/// without the filler, which stays selected. FFmpeg's `dvdvideo` stopped
/// reading such titles after seconds (Two and a Half Men S12 D1).
fn flag_padded_duplicates(titles: &mut [Title], structure: &Structure) {
    let padding_secs = crate::dvd::ifo::PADDING_MS as f64 / 1000.0;
    let free: Vec<(u32, f64)> = titles
        .iter()
        .filter(|t| t.flags.is_empty())
        .map(|t| (t.number, t.duration_secs))
        .collect();
    let mut found: Vec<(u32, u32)> = Vec::new();
    for &(n, dur) in &free {
        let Some(own) = structure.get(&n) else {
            continue;
        };
        let inner = free.iter().find(|&&(m, d)| {
            m != n
                && (dur - d).abs() < padding_secs
                && structure.get(&m).is_some_and(|other| wraps(own, other))
        });
        if let Some(&(m, _)) = inner {
            found.push((n, m));
        }
    }
    for (n, of) in found {
        if let Some(t) = titles.iter_mut().find(|t| t.number == n) {
            t.flags.push(TitleFlag::Duplicate { of });
        }
    }
}

/// `Part` and `Variant` from the structure, among titles without a flag.
fn flag_variants_and_parts(titles: &mut [Title], structure: &Structure) {
    let free: Vec<u32> = titles
        .iter()
        .filter(|t| t.flags.is_empty())
        .map(|t| t.number)
        .collect();
    let mut found: Vec<(u32, TitleFlag)> = Vec::new();
    for &n in &free {
        let Some(own) = structure.get(&n).filter(|s| !s.is_empty()) else {
            continue;
        };
        let own_set: HashSet<_> = own.iter().collect();
        let own_len: u64 = own_set.iter().map(|s| seg_len(s)).sum();
        for &m in &free {
            let Some(other) = structure.get(&m).filter(|s| !s.is_empty()) else {
                continue;
            };
            if m == n || other == own {
                continue;
            }
            let other_set: HashSet<_> = other.iter().collect();
            let other_len: u64 = other_set.iter().map(|s| seg_len(s)).sum();
            let shared: u64 = own_set.intersection(&other_set).map(|s| seg_len(s)).sum();
            if shared == own_len && own_len * 2 < other_len {
                found.push((n, TitleFlag::Part { of: m }));
                break;
            }
            if m < n && shared * 5 >= own_len * 4 && shared * 5 >= other_len * 4 {
                found.push((n, TitleFlag::Variant { of: m }));
                break;
            }
        }
    }
    for (n, f) in found {
        if let Some(t) = titles.iter_mut().find(|t| t.number == n) {
            t.flags.push(f);
        }
    }
}

/// Like [`flag_titles`], but uses the disc structure where it is known:
/// titles with the same segments are duplicates (whatever their length),
/// titles with different segments never are, and a title made of the
/// segments of others is "play all". Titles without structure fall back to
/// the length rules.
pub fn flag_titles_with_structure(titles: &mut [Title], rules: &FlagRules, structure: &Structure) {
    flag_with_structure(titles, rules, structure, false);
}

/// Blu-ray: like [`flag_titles_with_structure`], but a title the structure
/// does not show as "play all" may still be one by length, because discs
/// often carry a separately encoded reel of all extras (own clip).
pub fn flag_titles_with_segments(titles: &mut [Title], rules: &FlagRules, structure: &Structure) {
    flag_with_structure(titles, rules, structure, true);
}

fn flag_with_structure(
    titles: &mut [Title],
    rules: &FlagRules,
    structure: &Structure,
    length_play_all: bool,
) {
    for t in titles.iter_mut() {
        t.structure_known = structure.contains_key(&t.number);
        t.flags.clear();
        if t.duration_secs < rules.min_secs {
            t.flags.push(TitleFlag::Short);
        }
    }

    for i in 0..titles.len() {
        if !titles[i].flags.is_empty() {
            continue;
        }
        let mine = structure.get(&titles[i].number);
        let dup = titles[..i].iter().find(|o| {
            if !o.flags.is_empty() {
                return false;
            }
            match (structure.get(&o.number), mine) {
                (Some(a), Some(b)) => a == b,
                _ => {
                    (o.duration_secs - titles[i].duration_secs).abs()
                        <= rules.duplicate_tolerance_secs
                        && o.chapters.len() == titles[i].chapters.len()
                }
            }
        });
        if let Some(o) = dup {
            let of = o.number;
            titles[i].flags.push(TitleFlag::Duplicate { of });
        }
    }

    flag_padded_duplicates(titles, structure);

    let candidates: Vec<(usize, f64)> = titles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.flags.is_empty())
        .map(|(i, t)| (i, t.duration_secs))
        .collect();
    // Short titles may be parts of a play all (deleted scenes); duplicates
    // only repeat another title's segments.
    let duplicates: Vec<u32> = titles
        .iter()
        .filter(|t| {
            t.flags
                .iter()
                .any(|f| matches!(f, TitleFlag::Duplicate { .. }))
        })
        .map(|t| t.number)
        .collect();
    let mut play_all = Vec::new();
    for &(i, dur) in &candidates {
        if structure.contains_key(&titles[i].number) {
            // Known structure decides; no guessing from lengths (DVD).
            if structural_play_all(titles[i].number, structure, &duplicates) {
                play_all.push(i);
                continue;
            }
            if !length_play_all {
                continue;
            }
        }
        // Parts must be clearly shorter, so any matching subset has at least two titles.
        let parts: Vec<u64> = candidates
            .iter()
            .filter(|&&(j, d)| j != i && d < dur * 0.9)
            .map(|&(_, d)| d.round() as u64)
            .collect();
        if parts.len() < 2 {
            continue;
        }
        let tol = ((dur * rules.play_all_tolerance).round() as u64).max(5);
        if subset_sum_matches(&parts, dur.round() as u64, tol) {
            play_all.push(i);
        }
    }
    // Short titles inside a structural play all carry content that is lost
    // once the play all is deselected (deleted scenes): keep them.
    let mut keep_short: HashSet<u32> = HashSet::new();
    for &i in &play_all {
        if let Some(own) = structure.get(&titles[i].number) {
            let own_set: HashSet<_> = own.iter().collect();
            for t in titles.iter() {
                if t.flags == [TitleFlag::Short]
                    && let Some(segs) = structure.get(&t.number)
                    && !segs.is_empty()
                    && segs.iter().all(|s| own_set.contains(s))
                {
                    keep_short.insert(t.number);
                }
            }
        }
    }
    for i in play_all {
        titles[i].flags.push(TitleFlag::PlayAll);
    }
    flag_variants_and_parts(titles, structure);

    for t in titles.iter_mut() {
        // Another cut is still wanted.
        t.selected = keep_short.contains(&t.number)
            || t.flags
                .iter()
                .all(|f| matches!(f, TitleFlag::Variant { .. }));
    }
}
