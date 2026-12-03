//! Proposal which DVD title (or part of it) is which episode – confirmed by the user.

use serde::{Deserialize, Serialize};

use crate::metadata::{Episode, Season};
use crate::source::{Title, UnreadableTitle};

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
    /// Like `Episodes`, but with a title typed by the user (overrides the metadata).
    NamedEpisodes {
        season: u32,
        numbers: Vec<u32>,
        title: String,
    },
    Extra {
        extra: ExtraKind,
        name: String,
    },
    Movie,
    Ignore,
    /// The title could not be read; it is shown greyed out and never exported.
    Unreadable {
        reason: String,
    },
}

impl Assignment {
    /// Season, episode numbers and the custom title (if typed by the user).
    pub fn episodes(&self) -> Option<(u32, &[u32], Option<&str>)> {
        match self {
            Assignment::Episodes { season, numbers } => Some((*season, numbers, None)),
            Assignment::NamedEpisodes {
                season,
                numbers,
                title,
            } => Some((*season, numbers, Some(title.as_str()))),
            _ => None,
        }
    }

    /// Does this item produce a file?
    pub fn is_exported(&self) -> bool {
        !matches!(self, Assignment::Ignore | Assignment::Unreadable { .. })
    }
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
/// `season_len` 0 = unknown (no episode list): no upper bound.
pub fn estimate_start_episode(titles: &[Title], disc: u32, season_len: u32) -> u32 {
    let per_disc = titles.iter().filter(|t| t.selected).count().max(1) as u32;
    let start = disc.saturating_sub(1) * per_disc + 1;
    if season_len == 0 {
        start.max(1)
    } else {
        start.clamp(1, season_len)
    }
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
    propose_series_with_unreadable(titles, &[], episodes, season, start_episode, rules)
}

/// Item shown for a title that could not be read.
fn unreadable_item(u: &UnreadableTitle) -> PlanItem {
    PlanItem {
        title_number: u.number,
        part: None,
        range: None,
        duration_secs: 0.0,
        assignment: Assignment::Unreadable {
            reason: u.reason.clone(),
        },
        confidence: 1.0,
        deviation_secs: None,
    }
}

/// Like [`propose_series`]; unreadable titles appear in the plan (title order) and,
/// when they lie between two selected titles, keep one episode slot free so the
/// numbering of the following titles stays right.
pub fn propose_series_with_unreadable(
    titles: &[Title],
    unreadable: &[UnreadableTitle],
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
    // No episode list at all (named by hand): number sequentially from the start episode.
    let mut next_manual = start_episode.max(1);

    let selected: Vec<&Title> = titles.iter().filter(|t| t.selected).collect();
    let first_sel = selected.iter().map(|t| t.number).min();
    let last_sel = selected.iter().map(|t| t.number).max();
    let mut pending: Vec<&UnreadableTitle> = unreadable.iter().collect();
    pending.sort_by_key(|u| u.number);
    let mut pending = pending.into_iter().peekable();

    for t in selected.iter().copied() {
        while let Some(u) = pending.next_if(|u| u.number < t.number) {
            items.push(unreadable_item(u));
            let inside =
                first_sel.is_some_and(|f| u.number > f) && last_sel.is_some_and(|l| u.number < l);
            if inside {
                cursor += 1;
                next_manual += 1;
            }
        }
        let dur = t.duration_secs;
        if eps.is_empty() {
            items.push(PlanItem {
                title_number: t.number,
                part: None,
                range: None,
                duration_secs: dur,
                assignment: Assignment::Episodes {
                    season,
                    numbers: vec![next_manual],
                },
                confidence: 0.5,
                deviation_secs: None,
            });
            next_manual += 1;
            continue;
        }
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
    items.extend(pending.map(unreadable_item));
    MatchPlan { items }
}

/// Copy of `season` whose episode titles are replaced by the titles typed by the user
/// (for NFO files); unknown episode numbers are added.
pub fn season_with_custom_titles(plan: &MatchPlan, season: &Season) -> Season {
    let mut out = season.clone();
    for item in &plan.items {
        let Assignment::NamedEpisodes {
            season: s,
            numbers,
            title,
        } = &item.assignment
        else {
            continue;
        };
        if title.trim().is_empty() {
            continue;
        }
        for n in numbers {
            match out
                .episodes
                .iter_mut()
                .find(|e| e.season == *s && e.number == *n)
            {
                Some(e) => e.title = title.trim().to_string(),
                None => out.episodes.push(Episode {
                    season: *s,
                    number: *n,
                    title: title.trim().to_string(),
                    overview: String::new(),
                    air_date: None,
                    runtime_mins: None,
                    still: None,
                    source: "manuell".into(),
                }),
            }
        }
    }
    out.episodes.sort_by_key(|e| (e.season, e.number));
    out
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

/// Like [`propose_movie`]; unreadable titles are inserted in title order.
pub fn propose_movie_with_unreadable(
    titles: &[Title],
    unreadable: &[UnreadableTitle],
) -> MatchPlan {
    let mut plan = propose_movie(titles);
    plan.items.extend(unreadable.iter().map(unreadable_item));
    plan.items.sort_by_key(|i| (i.title_number, i.part));
    plan
}

/// Export jobs for every item that is not ignored; `output_for` decides the file path.
pub fn jobs_from_plan(
    plan: &MatchPlan,
    titles: &[Title],
    output_for: impl Fn(&PlanItem) -> std::path::PathBuf,
) -> Vec<crate::export::ExportJob> {
    plan.items
        .iter()
        .filter(|i| i.assignment.is_exported())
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

/// Above this a kind guess is preselected and contradicting choices are questioned.
pub const CONFIDENT_KIND: f64 = 0.75;

/// Movie or series, judged from the titles of a disc (Task_35).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KindGuess {
    /// `None`: cannot tell.
    pub kind: Option<crate::metadata::MediaKind>,
    pub confidence: f64,
    /// Short German reason for the user.
    pub reason: String,
}

/// A feature is at least this long; episodes are shorter.
const FEATURE_SECS: f64 = 70.0 * 60.0;
/// Episodes are at least this long; shorter titles are extras.
const EPISODE_SECS: f64 = 15.0 * 60.0;
/// Titles shorter than this are menus and logos.
const NOISE_SECS: f64 = 120.0;

/// „1:52 h“ / „44 min“.
fn length_text(secs: f64) -> String {
    let mins = (secs / 60.0).round() as u64;
    if mins >= 60 {
        format!("{}:{:02} h", mins / 60, mins % 60)
    } else {
        format!("{mins} min")
    }
}

/// True when `d` is the length of at least two of `others` together
/// (a "play all" title the analysis did not flag).
fn is_sum_of(d: f64, others: &[f64]) -> bool {
    let parts: Vec<f64> = others.iter().copied().filter(|o| *o < d * 0.9).collect();
    parts.len() >= 2 && {
        let sum: f64 = parts.iter().sum();
        (sum - d).abs() <= (d * 0.03).max(60.0)
    }
}

/// Guess whether the disc holds a movie or a series from title lengths and
/// the disc label. Flagged titles (short, duplicate, play all) do not count.
pub fn guess_kind(titles: &[Title], label: &crate::disclabel::DiscGuess) -> KindGuess {
    use crate::metadata::MediaKind;
    use crate::source::TitleFlag;
    let guess = |kind, confidence, reason: String| KindGuess {
        kind,
        confidence,
        reason,
    };
    if let Some(s) = label.season {
        return guess(
            Some(MediaKind::Series),
            0.9,
            format!("Der Disc-Name nennt Staffel {s} – sieht nach einer Serie aus."),
        );
    }
    let lengths: Vec<f64> = titles
        .iter()
        .filter(|t| {
            !t.flags.iter().any(|f| {
                matches!(
                    f,
                    TitleFlag::Short | TitleFlag::Duplicate { .. } | TitleFlag::PlayAll
                )
            })
        })
        .map(|t| t.duration_secs)
        .filter(|d| *d >= NOISE_SECS)
        .collect();
    let relevant: Vec<f64> = lengths
        .iter()
        .copied()
        .filter(|d| !is_sum_of(*d, &lengths))
        .collect();
    if relevant.is_empty() {
        return guess(None, 0.0, "Keine verwertbaren Titel.".into());
    }
    let long: Vec<f64> = relevant
        .iter()
        .copied()
        .filter(|d| *d >= FEATURE_SECS)
        .collect();
    let mut eps: Vec<f64> = relevant
        .iter()
        .copied()
        .filter(|d| (EPISODE_SECS..FEATURE_SECS).contains(d))
        .collect();
    eps.sort_by(f64::total_cmp);
    let median = eps.get(eps.len() / 2).copied().unwrap_or(0.0);
    let similar = eps
        .iter()
        .filter(|d| (*d - median).abs() <= median * 0.25)
        .count();
    let series_reason = || {
        format!(
            "{similar} Titel mit je ca. {} – sieht nach einer Serie aus.",
            length_text(median)
        )
    };
    match long.len() {
        0 if similar >= 2 => guess(Some(MediaKind::Series), 0.85, series_reason()),
        0 => guess(
            None,
            0.3,
            "Nur kurze Titel – Film oder Serie lässt sich nicht sicher sagen.".into(),
        ),
        1 if similar >= 3 => guess(Some(MediaKind::Series), 0.6, series_reason()),
        1 => guess(
            Some(MediaKind::Movie),
            0.85,
            format!(
                "1 Titel mit {}, sonst nur kürzere Titel – sieht nach einem Film aus.",
                length_text(long[0])
            ),
        ),
        n => guess(
            None,
            0.3,
            format!("{n} lange Titel – Film oder Serie lässt sich nicht sicher sagen."),
        ),
    }
}
