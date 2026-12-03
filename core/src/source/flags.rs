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

/// Like [`flag_titles`], but uses the disc structure where it is known:
/// titles with the same segments are duplicates (whatever their length),
/// titles with different segments never are, and a title made of the
/// segments of others is "play all". Titles without structure fall back to
/// the length rules.
pub fn flag_titles_with_structure(titles: &mut [Title], rules: &FlagRules, structure: &Structure) {
    for t in titles.iter_mut() {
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

    let candidates: Vec<(usize, f64)> = titles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.flags.is_empty())
        .map(|(i, t)| (i, t.duration_secs))
        .collect();
    let short: Vec<u32> = titles
        .iter()
        .filter(|t| !t.flags.is_empty())
        .map(|t| t.number)
        .collect();
    let mut play_all = Vec::new();
    for &(i, dur) in &candidates {
        if structure.contains_key(&titles[i].number) {
            // Known structure decides; no guessing from lengths.
            if structural_play_all(titles[i].number, structure, &short) {
                play_all.push(i);
            }
            continue;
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
    for i in play_all {
        titles[i].flags.push(TitleFlag::PlayAll);
    }

    for t in titles.iter_mut() {
        t.selected = t.flags.is_empty();
    }
}
