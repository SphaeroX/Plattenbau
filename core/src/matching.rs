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
/// episodes as this one has selected episode-length titles.
/// `season_len` 0 = unknown (no episode list): no upper bound.
pub fn estimate_start_episode(titles: &[Title], disc: u32, season_len: u32) -> u32 {
    // Only episode-like titles count: extras (under half the typical length)
    // would push later discs too far.
    let mut durs: Vec<f64> = titles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.duration_secs)
        .collect();
    durs.sort_by(f64::total_cmp);
    let typical = durs.get(durs.len() / 2).copied().unwrap_or(0.0);
    let per_disc = durs.iter().filter(|d| **d >= typical * 0.5).count().max(1) as u32;
    let start = disc.saturating_sub(1) * per_disc + 1;
    if season_len == 0 {
        start.max(1)
    } else {
        start.clamp(1, season_len)
    }
}

/// Check `estimate` against the episode runtimes: the selected, episode-like
/// titles in order are compared with every run of consecutive episodes. A
/// clearly better and unique run (distinctive lengths such as a double
/// episode) wins; otherwise the estimate stays.
pub fn refine_start_by_runtime(titles: &[Title], episodes: &[Episode], estimate: u32) -> u32 {
    let mut durs: Vec<f64> = titles
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.duration_secs)
        .collect();
    let mut sorted = durs.clone();
    sorted.sort_by(f64::total_cmp);
    let typical = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    durs.retain(|d| *d >= typical * 0.5);
    let mut eps: Vec<&Episode> = episodes.iter().collect();
    eps.sort_by_key(|e| e.number);
    let n = durs.len();
    if n < 2 || eps.len() < n || eps.iter().any(|e| e.runtime_mins.is_none()) {
        return estimate;
    }
    let cost = |start: usize| -> f64 {
        durs.iter()
            .zip(&eps[start..start + n])
            .map(|(d, e)| {
                let rt = f64::from(e.runtime_mins.unwrap_or(1).max(1)) * 60.0;
                ((d - rt) / rt).abs()
            })
            .sum::<f64>()
            / n as f64
    };
    let costs: Vec<(u32, f64)> = (0..=eps.len() - n)
        .map(|i| (eps[i].number, cost(i)))
        .collect();
    let Some(&(best, best_cost)) = costs.iter().min_by(|a, b| a.1.total_cmp(&b.1)) else {
        return estimate;
    };
    let unique = costs.iter().filter(|(_, c)| *c <= best_cost + 0.03).count() == 1;
    let at_estimate = costs
        .iter()
        .find(|(k, _)| *k == estimate)
        .map_or(f64::INFINITY, |c| c.1);
    if unique && best_cost < 0.05 && at_estimate > best_cost + 0.1 {
        best
    } else {
        estimate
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

/// Cost of declaring a title in episode length an extra (relative deviation units).
/// Above the deviation of a long cut (~30 %), so an outlier stays an episode.
const SKIP_TITLE_COST: f64 = 0.5;
/// Cost of an episode missing from the disc before or between its titles.
/// Episodes after the last title are free: the disc simply ends there.
const SKIP_EPISODE_COST: f64 = 0.4;
/// Small extra cost for one title holding several episodes, so a single
/// episode wins when both fit.
const MULTI_COST: f64 = 0.05;
/// Confidence of a title placed after skipped episodes: the gap is a guess.
const AFTER_GAP_CONFIDENCE: f64 = 0.6;

/// One entry of the disc in title order.
enum Token<'a> {
    /// Selected title that may become an episode.
    Title(&'a Title),
    /// Selected title that is clearly no episode (too short, or "play all").
    Fixed(&'a Title, Assignment),
    /// Unreadable title between selected titles: keeps one episode slot.
    Slot(&'a UnreadableTitle),
    /// Unreadable title before the first or after the last selected title.
    Unread(&'a UnreadableTitle),
}

#[derive(Clone, Copy)]
enum Step {
    /// Episode `j` skipped (missing on the disc).
    SkipEpisode,
    /// Token handled without consuming episodes (extra, fixed, unread).
    Pass,
    /// Token took `k` episodes starting at the previous `j`.
    Take(usize),
}

/// Like [`propose_series`]; unreadable titles appear in the plan (title order) and,
/// when they lie between two selected titles, keep one episode slot free so the
/// numbering of the following titles stays right.
///
/// With episode runtimes the titles are aligned to the episodes by dynamic
/// programming (monotone; steps: one title = one episode, one title = 2–4
/// episodes, title is an extra, episode is missing) instead of greedily, so one
/// bonus title or one missing episode does not shift the rest of the disc.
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
    let median = {
        let mut k: Vec<f64> = eps
            .iter()
            .filter_map(|e| e.runtime_mins)
            .map(|m| m as f64 * 60.0)
            .collect();
        k.sort_by(f64::total_cmp);
        k.get(k.len() / 2).copied()
    };
    let cursor = eps
        .iter()
        .position(|e| e.number >= start_episode)
        .unwrap_or(eps.len());

    let selected: Vec<&Title> = titles.iter().filter(|t| t.selected).collect();
    let mut tokens = tokenize(&selected, unreadable, median, rules);
    let mut scale = 1.0;
    if let Some(typical) = median {
        let durs: Vec<f64> = tokens
            .iter()
            .filter_map(|t| match t {
                Token::Title(t) => Some(t.duration_secs),
                _ => None,
            })
            .collect();
        scale = runtime_scale(&durs, typical);
        if scale != 1.0 {
            tokens = tokenize(&selected, unreadable, Some(typical * scale), rules);
        }
    }

    match median {
        Some(typical) if !eps.is_empty() => {
            let runtime =
                |e: &Episode| e.runtime_mins.map(|m| m as f64 * 60.0).unwrap_or(typical) * scale;
            align(&tokens, &eps[cursor..], season, rules, &runtime)
        }
        _ => sequential(
            &tokens,
            &eps[cursor.min(eps.len())..],
            season,
            start_episode,
        ),
    }
}

/// Factor for metadata runtimes that are broadcast slots, not real lengths
/// (TVmaze: 30 min for a 21-minute sitcom). Only when at least three episode
/// titles agree (small spread) and are clearly shorter than the metadata
/// (55–90 %); otherwise 1.0. Double episodes (~2×) and PAL speed-up (~0.96,
/// inside the tolerance) stay untouched.
fn runtime_scale(durs: &[f64], typical: f64) -> f64 {
    if durs.len() < 3 || typical <= 0.0 {
        return 1.0;
    }
    let med = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let m = med(durs.to_vec());
    let spread = med(durs.iter().map(|d| (d / m - 1.0).abs()).collect());
    let r = m / typical;
    if (0.55..=0.9).contains(&r) && spread < 0.08 {
        r
    } else {
        1.0
    }
}

/// Merge selected and unreadable titles in title order and classify them.
fn tokenize<'a>(
    selected: &[&'a Title],
    unreadable: &'a [UnreadableTitle],
    typical: Option<f64>,
    rules: &MatchRules,
) -> Vec<Token<'a>> {
    let first_sel = selected.iter().map(|t| t.number).min();
    let last_sel = selected.iter().map(|t| t.number).max();
    let short = |t: &Title| typical.is_some_and(|rt| t.duration_secs < rt * rules.extra_ratio);
    let candidates: Vec<f64> = selected
        .iter()
        .filter(|t| !short(t))
        .map(|t| t.duration_secs)
        .collect();

    let mut tokens: Vec<(u32, Token)> = Vec::new();
    let mut extra_no = 0;
    for t in selected.iter().copied() {
        let tok = if short(t) {
            extra_no += 1;
            Token::Fixed(t, extra(format!("Extra {extra_no}")))
        } else if typical.is_some()
            && !t.structure_known
            && is_sum_of_parts(t.duration_secs, &candidates, 3)
        {
            Token::Fixed(t, Assignment::Ignore)
        } else {
            Token::Title(t)
        };
        tokens.push((t.number, tok));
    }
    for u in unreadable {
        let inside =
            first_sel.is_some_and(|f| u.number > f) && last_sel.is_some_and(|l| u.number < l);
        tokens.push((
            u.number,
            if inside {
                Token::Slot(u)
            } else {
                Token::Unread(u)
            },
        ));
    }
    tokens.sort_by_key(|(n, _)| *n);
    tokens.into_iter().map(|(_, t)| t).collect()
}

fn plain_item(t: &Title, assignment: Assignment, confidence: f64, dev: Option<f64>) -> PlanItem {
    PlanItem {
        title_number: t.number,
        part: None,
        range: None,
        duration_secs: t.duration_secs,
        assignment,
        confidence,
        deviation_secs: dev,
    }
}

/// No runtimes (or no episode list): titles take the episodes in order.
fn sequential(tokens: &[Token], eps: &[&Episode], season: u32, start_episode: u32) -> MatchPlan {
    let mut items = Vec::new();
    let mut cursor = 0;
    let mut next_manual = start_episode.max(1);
    let mut extra_no = 0;
    for tok in tokens {
        match tok {
            Token::Slot(u) => {
                items.push(unreadable_item(u));
                cursor += 1;
                next_manual += 1;
            }
            Token::Unread(u) => items.push(unreadable_item(u)),
            Token::Fixed(t, _) | Token::Title(t) => {
                let (assignment, conf) = if eps.is_empty() {
                    next_manual += 1;
                    (
                        Assignment::Episodes {
                            season,
                            numbers: vec![next_manual - 1],
                        },
                        0.5,
                    )
                } else if let Some(e) = eps.get(cursor) {
                    cursor += 1;
                    (
                        Assignment::Episodes {
                            season,
                            numbers: vec![e.number],
                        },
                        0.5,
                    )
                } else {
                    extra_no += 1;
                    (extra(format!("Extra {extra_no}")), 0.2)
                };
                items.push(plain_item(t, assignment, conf, None));
            }
        }
    }
    MatchPlan { items }
}

fn rel(dur: f64, expected: f64) -> f64 {
    (dur - expected).abs() / expected.max(1.0)
}

/// Monotone alignment of tokens to episodes with minimal total cost.
fn align(
    tokens: &[Token],
    eps: &[&Episode],
    season: u32,
    rules: &MatchRules,
    runtime: &dyn Fn(&Episode) -> f64,
) -> MatchPlan {
    let (nt, ne) = (tokens.len(), eps.len());
    let mut cost = vec![vec![f64::INFINITY; ne + 1]; nt + 1];
    let mut from: Vec<Vec<Option<Step>>> = vec![vec![None; ne + 1]; nt + 1];
    cost[0][0] = 0.0;
    let relax = |cost: &mut Vec<Vec<f64>>,
                 from: &mut Vec<Vec<Option<Step>>>,
                 i: usize,
                 j: usize,
                 c: f64,
                 s: Step| {
        if c < cost[i][j] {
            cost[i][j] = c;
            from[i][j] = Some(s);
        }
    };
    for i in 0..=nt {
        for j in 0..=ne {
            let here = cost[i][j];
            if !here.is_finite() {
                continue;
            }
            if j < ne && i < nt {
                relax(
                    &mut cost,
                    &mut from,
                    i,
                    j + 1,
                    here + SKIP_EPISODE_COST,
                    Step::SkipEpisode,
                );
            }
            let Some(tok) = tokens.get(i) else { continue };
            match tok {
                Token::Slot(_) if j < ne => {
                    relax(&mut cost, &mut from, i + 1, j + 1, here, Step::Take(1))
                }
                Token::Slot(_) | Token::Unread(_) | Token::Fixed(..) => {
                    relax(&mut cost, &mut from, i + 1, j, here, Step::Pass)
                }
                Token::Title(t) => {
                    let dur = t.duration_secs;
                    if j < ne {
                        let c = here + rel(dur, runtime(eps[j]));
                        relax(&mut cost, &mut from, i + 1, j + 1, c, Step::Take(1));
                    }
                    for k in 2..=4usize {
                        if j + k > ne {
                            break;
                        }
                        let sum: f64 = eps[j..j + k].iter().map(|e| runtime(e)).sum();
                        let c = here + rel(dur, sum) + MULTI_COST;
                        relax(&mut cost, &mut from, i + 1, j + k, c, Step::Take(k));
                    }
                    relax(
                        &mut cost,
                        &mut from,
                        i + 1,
                        j,
                        here + SKIP_TITLE_COST,
                        Step::Pass,
                    );
                }
            }
        }
    }

    // Walk back from the cheapest end state.
    let mut j = (0..=ne)
        .min_by(|a, b| cost[nt][*a].total_cmp(&cost[nt][*b]))
        .unwrap_or(0);
    let mut i = nt;
    let mut path: Vec<(usize, usize, Step)> = Vec::new(); // (token, first episode, step)
    while i > 0 || j > 0 {
        let Some(step) = from[i][j] else { break };
        match step {
            Step::SkipEpisode => {
                j -= 1;
                path.push((usize::MAX, j, step));
            }
            Step::Pass => {
                i -= 1;
                path.push((i, j, step));
            }
            Step::Take(k) => {
                i -= 1;
                j -= k;
                path.push((i, j, step));
            }
        }
    }
    path.reverse();

    let mut items = Vec::new();
    let mut extra_no = 0;
    let mut after_gap = false;
    for (ti, j, step) in path {
        if matches!(step, Step::SkipEpisode) {
            after_gap = true;
            continue;
        }
        match (&tokens[ti], step) {
            (Token::Slot(u) | Token::Unread(u), _) => items.push(unreadable_item(u)),
            (Token::Fixed(t, a), _) => {
                let a = match a {
                    Assignment::Extra { .. } => {
                        extra_no += 1;
                        extra(format!("Extra {extra_no}"))
                    }
                    other => other.clone(),
                };
                items.push(plain_item(t, a, 0.4, None));
            }
            (Token::Title(t), Step::Pass) => {
                extra_no += 1;
                let conf = if j < eps.len() { 0.4 } else { 0.2 };
                items.push(plain_item(
                    t,
                    extra(format!("Extra {extra_no}")),
                    conf,
                    None,
                ));
            }
            (Token::Title(t), Step::Take(1)) => {
                let rt = runtime(eps[j]);
                let dev = t.duration_secs - rt;
                let mut conf = confidence(dev, tolerance(rt, rules));
                if after_gap {
                    conf = conf.min(AFTER_GAP_CONFIDENCE);
                }
                items.push(plain_item(
                    t,
                    Assignment::Episodes {
                        season,
                        numbers: vec![eps[j].number],
                    },
                    conf,
                    Some(dev),
                ));
                after_gap = false;
            }
            (Token::Title(t), Step::Take(k)) => {
                push_multi(
                    &mut items,
                    t,
                    &eps[j..j + k],
                    season,
                    rules,
                    runtime,
                    after_gap,
                );
                after_gap = false;
            }
            (Token::Title(_), Step::SkipEpisode) => unreachable!(),
        }
    }
    MatchPlan { items }
}

/// One title holding several consecutive episodes: split at chapters when
/// every ideal cut lies near one, otherwise one file for all of them.
fn push_multi(
    items: &mut Vec<PlanItem>,
    t: &Title,
    group: &[&Episode],
    season: u32,
    rules: &MatchRules,
    runtime: &dyn Fn(&Episode) -> f64,
    after_gap: bool,
) {
    let dur = t.duration_secs;
    let total: f64 = group.iter().map(|e| runtime(e)).sum();
    let dev = dur - total;
    let scale = dur / total;
    // Ideal split points scaled to the real title length, snapped to chapters.
    let mut cuts = Vec::new();
    let mut acc = 0.0;
    for e in &group[..group.len() - 1] {
        acc += runtime(e) * scale;
        cuts.push(snap_to_chapter(t, acc, rules.chapter_snap_secs));
    }
    let mut conf = confidence(dev, tolerance(total, rules)).min(0.9);
    if after_gap {
        conf = conf.min(AFTER_GAP_CONFIDENCE);
    }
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
        items.push(plain_item(
            t,
            Assignment::Episodes {
                season,
                numbers: group.iter().map(|e| e.number).collect(),
            },
            conf,
            Some(dev),
        ));
    }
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
    is_sum_of_parts(d, others, 2)
}

/// True when `d` is the length of all shorter `others` together, and there
/// are at least `min_parts` of them.
fn is_sum_of_parts(d: f64, others: &[f64], min_parts: usize) -> bool {
    let parts: Vec<f64> = others.iter().copied().filter(|o| *o < d * 0.9).collect();
    parts.len() >= min_parts && {
        let sum: f64 = parts.iter().sum();
        (sum - d).abs() <= (d * 0.03).max(60.0)
    }
}

/// Guess whether the disc holds a movie or a series from title lengths and
/// the disc label. Flagged titles (short, duplicate, play all) do not count.
/// All lengths within 8 % of their median: episodes of one series, not films.
fn uniform(lengths: &[f64]) -> bool {
    let mut l = lengths.to_vec();
    l.sort_by(f64::total_cmp);
    let median = l[l.len() / 2];
    median > 0.0 && l.iter().all(|d| (d - median).abs() <= median * 0.08)
}

pub fn guess_kind(titles: &[Title], label: &crate::disclabel::DiscGuess) -> KindGuess {
    use crate::metadata::MediaKind;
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
        // Any flag (short, duplicate, play all, other cut, part) is no evidence.
        .filter(|t| t.flags.is_empty())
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
        n if n >= 3 && uniform(&long) => {
            let mut sorted = long.clone();
            sorted.sort_by(f64::total_cmp);
            guess(
                Some(MediaKind::Series),
                0.8,
                format!(
                    "{n} Titel mit je ca. {} – lange Folgen einer Serie.",
                    length_text(sorted[n / 2])
                ),
            )
        }
        n => guess(
            None,
            0.3,
            format!("{n} lange Titel – Film oder Serie lässt sich nicht sicher sagen."),
        ),
    }
}
