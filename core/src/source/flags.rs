//! Heuristics that mark titles a user usually does not want to archive.

use serde::{Deserialize, Serialize};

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
        let dup = titles[..i].iter().find(|o| {
            o.flags.is_empty()
                && (o.duration_secs - titles[i].duration_secs).abs()
                    <= rules.duplicate_tolerance_secs
                && o.chapters.len() == titles[i].chapters.len()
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
    let mut play_all = Vec::new();
    for &(i, dur) in &candidates {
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
