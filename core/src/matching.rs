//! Proposal which DVD title (or part of it) is which episode – confirmed by the user.

use serde::{Deserialize, Serialize};

use crate::metadata::Episode;
use crate::source::Title;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtraKind {
    Featurette,
    BehindTheScenes,
    Trailer,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Assignment {
    /// One file containing these consecutive episodes (two = double episode).
    Episodes {
        season: u32,
        numbers: Vec<u32>,
    },
    Extra {
        extra: ExtraKind,
        name: String,
    },
    Movie,
    Ignore,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub title_number: u32,
    /// Part index when one title is split (1-based).
    pub part: Option<u32>,
    /// Time range within the title for split parts.
    pub range: Option<(f64, f64)>,
    pub duration_secs: f64,
    pub assignment: Assignment,
    /// 0..1; below 0.7 the UI asks the user to check.
    pub confidence: f64,
    /// Title duration minus expected episode runtime.
    pub deviation_secs: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchPlan {
    pub items: Vec<PlanItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchRules {
    /// Relative tolerance for "same length".
    pub rel_tolerance: f64,
    /// Absolute minimum tolerance in seconds.
    pub abs_tolerance: f64,
    /// Titles shorter than this share of an episode are extras.
    pub extra_ratio: f64,
    /// Max distance of a chapter from the ideal split point.
    pub chapter_snap_secs: f64,
}

impl Default for MatchRules {
    fn default() -> Self {
        Self {
            rel_tolerance: 0.10,
            abs_tolerance: 180.0,
            extra_ratio: 0.5,
            chapter_snap_secs: 120.0,
        }
    }
}

pub const CONFIDENT: f64 = 0.7;

/// First episode number on disc `disc`, assuming every disc carries as many
/// episodes as this one has selected titles.
pub fn estimate_start_episode(titles: &[Title], disc: u32, season_len: u32) -> u32 {
    let per_disc = titles.iter().filter(|t| t.selected).count().max(1) as u32;
    (disc.saturating_sub(1) * per_disc + 1).clamp(1, season_len.max(1))
}

fn tolerance(expected: f64, rules: &MatchRules) -> f64 {
    (expected * rules.rel_tolerance).max(rules.abs_tolerance)
}

fn confidence(dev: f64, tol: f64) -> f64 {
    (1.0 - 0.3 * dev.abs() / tol).clamp(0.2, 1.0)
}

fn extra(name: String) -> Assignment {
    Assignment::Extra {
        extra: ExtraKind::Other,
        name,
    }
}

/// Chapter start closest to `target` (seconds) within `snap`.
fn snap_to_chapter(title: &Title, target: f64, snap: f64) -> Option<f64> {
    title
        .chapters
        .iter()
        .map(|c| c.start_secs)
        .filter(|s| *s > 0.0)
        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
        .filter(|s| (s - target).abs() <= snap)
}

pub fn propose_series(
    titles: &[Title],
    episodes: &[Episode],
    season: u32,
    start_episode: u32,
    rules: &MatchRules,
) -> MatchPlan {
    let mut eps: Vec<&Episode> = episodes.iter().filter(|e| e.season == season).collect();
    eps.sort_by_key(|e| e.number);
    let known: Vec<f64> = eps
        .iter()
        .filter_map(|e| e.runtime_mins)
        .map(|m| m as f64 * 60.0)
        .collect();
    let median = {
        let mut k = known.clone();
        k.sort_by(f64::total_cmp);
        k.get(k.len() / 2).copied()
    };
    let runtime = |e: &Episode| e.runtime_mins.map(|m| m as f64 * 60.0).or(median);

    let mut cursor = eps
        .iter()
        .position(|e| e.number >= start_episode)
        .unwrap_or(eps.len());
    let mut items = Vec::new();
    let mut extra_no = 0;

    for t in titles.iter().filter(|t| t.selected) {
        let dur = t.duration_secs;
        let Some(first) = eps.get(cursor) else {
            extra_no += 1;
            items.push(PlanItem {
                title_number: t.number,
                part: None,
                range: None,
                duration_secs: dur,
                assignment: extra(format!("Extra {extra_no}")),
                confidence: 0.2,
                deviation_secs: None,
            });
            continue;
        };

        let Some(rt) = runtime(first) else {
            // No runtimes at all: plain sequential mapping.
            items.push(PlanItem {
                title_number: t.number,
                part: None,
                range: None,
                duration_secs: dur,
                assignment: Assignment::Episodes {
                    season,
                    numbers: vec![first.number],
                },
                confidence: 0.5,
                deviation_secs: None,
            });
            cursor += 1;
            continue;
        };

        if dur < rt * rules.extra_ratio {
            extra_no += 1;
            items.push(PlanItem {
                title_number: t.number,
                part: None,
                range: None,
                duration_secs: dur,
                assignment: extra(format!("Extra {extra_no}")),
                confidence: 0.4,
                deviation_secs: None,
            });
            continue;
        }

        // Several episodes in one title? Try k = 2..=4 consecutive episodes.
        let single_dev = dur - rt;
        let mut multi: Option<(usize, f64)> = None;
        if single_dev > tolerance(rt, rules) {
            for k in 2..=4usize {
                let Some(group) = eps.get(cursor..cursor + k) else {
                    break;
                };
                let sum: f64 = group.iter().filter_map(|e| runtime(e)).sum();
                let dev = dur - sum;
                if dev.abs() <= tolerance(sum, rules) {
                    multi = Some((k, dev));
                    break;
                }
            }
        }

        match multi {
            Some((k, dev)) => {
                let group = &eps[cursor..cursor + k];
                let total: f64 = group.iter().filter_map(|e| runtime(e)).sum();
                let scale = dur / total;
                // Ideal split points scaled to the real title length, snapped to chapters.
                let mut cuts = Vec::new();
                let mut acc = 0.0;
                for e in &group[..k - 1] {
                    acc += runtime(e).unwrap_or(0.0) * scale;
                    cuts.push(snap_to_chapter(t, acc, rules.chapter_snap_secs));
                }
                let conf = confidence(dev, tolerance(total, rules)).min(0.9);
                if cuts.iter().all(Option::is_some) {
                    let mut bounds: Vec<f64> = vec![0.0];
                    bounds.extend(cuts.into_iter().flatten());
                    bounds.push(dur);
                    for (i, e) in group.iter().enumerate() {
                        let (s, en) = (bounds[i], bounds[i + 1]);
                        items.push(PlanItem {
                            title_number: t.number,
                            part: Some(i as u32 + 1),
                            range: Some((s, en)),
                            duration_secs: en - s,
                            assignment: Assignment::Episodes {
                                season,
                                numbers: vec![e.number],
                            },
                            confidence: conf,
                            deviation_secs: Some(dev),
                        });
                    }
                } else {
                    items.push(PlanItem {
                        title_number: t.number,
                        part: None,
                        range: None,
                        duration_secs: dur,
                        assignment: Assignment::Episodes {
                            season,
                            numbers: group.iter().map(|e| e.number).collect(),
                        },
                        confidence: conf,
                        deviation_secs: Some(dev),
                    });
                }
                cursor += k;
            }
            None => {
                items.push(PlanItem {
                    title_number: t.number,
                    part: None,
                    range: None,
                    duration_secs: dur,
                    assignment: Assignment::Episodes {
                        season,
                        numbers: vec![first.number],
                    },
                    confidence: confidence(single_dev, tolerance(rt, rules)),
                    deviation_secs: Some(single_dev),
                });
                cursor += 1;
            }
        }
    }
    MatchPlan { items }
}

/// Movie disc: the longest selected title is the movie, other selected titles are extras.
pub fn propose_movie(titles: &[Title]) -> MatchPlan {
    let selected: Vec<&Title> = titles.iter().filter(|t| t.selected).collect();
    let main = selected
        .iter()
        .max_by(|a, b| a.duration_secs.total_cmp(&b.duration_secs))
        .map(|t| t.number);
    let mut extra_no = 0;
    let items = selected
        .iter()
        .map(|t| {
            let is_main = Some(t.number) == main;
            PlanItem {
                title_number: t.number,
                part: None,
                range: None,
                duration_secs: t.duration_secs,
                assignment: if is_main {
                    Assignment::Movie
                } else {
                    extra_no += 1;
                    extra(format!("Extra {extra_no}"))
                },
                confidence: if is_main { 1.0 } else { 0.5 },
                deviation_secs: None,
            }
        })
        .collect();
    MatchPlan { items }
}

/// Export jobs for every item that is not ignored; `output_for` decides the file path.
pub fn jobs_from_plan(
    plan: &MatchPlan,
    titles: &[Title],
    output_for: impl Fn(&PlanItem) -> std::path::PathBuf,
) -> Vec<crate::export::ExportJob> {
    plan.items
        .iter()
        .filter(|i| i.assignment != Assignment::Ignore)
        .filter_map(|i| {
            let title = titles.iter().find(|t| t.number == i.title_number)?;
            Some(crate::export::ExportJob {
                title: title.clone(),
                output: output_for(i),
                range: i.range,
            })
        })
        .collect()
}
