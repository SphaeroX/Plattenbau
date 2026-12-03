//! Session report and small helpers for the comfort features (Task_15).

use std::fmt::Write as _;

use crate::queue::{Job, JobStatus};
use crate::source::{Title, TitleInput};

fn hms(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0).replace('.', ",")
    } else {
        format!("{mb:.1} MB").replace('.', ",")
    }
}

fn status(s: JobStatus) -> &'static str {
    match s {
        JobStatus::Waiting => "wartet",
        JobStatus::Reading => "liest ein",
        JobStatus::Staged => "eingelesen",
        JobStatus::Encoding => "kodiert",
        JobStatus::Done => "fertig",
        JobStatus::Failed => "Fehler",
        JobStatus::Cancelled => "abgebrochen",
    }
}

/// Plain-text report of all jobs (shown in the app and saved next to the archive).
pub fn report_text(jobs: &[Job]) -> String {
    let mut o = String::from("Plattenbau – Bericht\n====================\n\n");
    for j in jobs {
        let profile = match &j.profile {
            Some(p) => format!("{:?} · {:?} · {:?}", p.codec, p.container, p.quality),
            None => "Verlustfrei (MKV)".into(),
        };
        let _ = writeln!(o, "{} [{}] – {}", j.label, status(j.status), profile);
        for item in &j.items {
            let dur = item
                .range
                .map(|(s, e)| e - s)
                .unwrap_or(item.title.duration_secs);
            let name = item
                .output
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let sz = std::fs::metadata(&item.output)
                .map(|m| size(m.len()))
                .unwrap_or_else(|_| "–".into());
            let _ = writeln!(o, "  {name}  ({}, {sz})", hms(dur));
        }
        if let Some(e) = &j.error {
            let _ = writeln!(o, "  Fehler: {e}");
        }
        for w in &j.warnings {
            let _ = writeln!(o, "  Hinweis: {w}");
        }
        o.push('\n');
    }
    let done = jobs.iter().filter(|j| j.status == JobStatus::Done).count();
    let _ = writeln!(o, "{done} von {} Jobs fertig.", jobs.len());
    o
}

/// `E:` if the title is read from a drive root (`E:\`), else `None`.
pub fn drive_letter_of(title: &Title) -> Option<String> {
    let TitleInput::DvdTitle { path, .. } = &title.input else {
        return None;
    };
    let s = path.to_string_lossy();
    let s = s.trim_end_matches(['\\', '/']);
    (s.len() == 2 && s.ends_with(':') && s.as_bytes()[0].is_ascii_alphabetic())
        .then(|| s.to_uppercase())
}

/// Replay fixture of a disc (Task_41) for `tests/fixtures/discs/`: title
/// structure, flags, the IFO cells, episode numbers and runtimes, and the
/// current plan as a pre-filled `expect` (`expectChecked: false` until a
/// person has corrected it). Machine paths, the disc ID and episode texts are
/// left out, so the file can be shared in a bug report.
pub fn disc_fixture(
    analysis: &crate::source::SourceAnalysis,
    structure: &crate::source::Structure,
    episodes: &[crate::metadata::Episode],
    plan: Option<&crate::matching::MatchPlan>,
    disc: u32,
) -> serde_json::Value {
    use serde_json::{Map, Value, json};

    fn scrub(v: &mut Value, root: &str) {
        match v {
            Value::String(s) if !root.is_empty() && s.contains(root) => {
                *s = s.replace(root, "DISC/");
            }
            Value::Array(a) => a.iter_mut().for_each(|x| scrub(x, root)),
            Value::Object(o) => o.values_mut().for_each(|x| scrub(x, root)),
            _ => {}
        }
    }

    let mut a = analysis.clone();
    a.disc_id = None;
    let mut av = serde_json::to_value(&a).unwrap_or(Value::Null);
    scrub(&mut av, &analysis.path.to_string_lossy());

    let flag = |t: &Title| {
        t.flags.first().map(|f| match f {
            crate::source::TitleFlag::Short => "short",
            crate::source::TitleFlag::Duplicate { .. } => "duplicate",
            crate::source::TitleFlag::PlayAll => "playAll",
            crate::source::TitleFlag::Variant { .. } => "variant",
            crate::source::TitleFlag::Part { .. } => "part",
        })
    };
    let flags: Map<String, Value> = analysis
        .titles
        .iter()
        .map(|t| (t.number.to_string(), json!(flag(t))))
        .collect();

    let mut plan_map = Map::new();
    let mut kind = "series";
    let mut season = None;
    let mut start = None;
    for item in plan.map(|p| p.items.as_slice()).unwrap_or_default() {
        use crate::matching::Assignment;
        let name = match &item.assignment {
            a @ (Assignment::Episodes { .. } | Assignment::NamedEpisodes { .. }) => {
                let (s, nums, _) = a.episodes().unwrap_or((0, &[], None));
                season.get_or_insert(s);
                start = start.min(nums.first().copied()).or(nums.first().copied());
                nums.iter()
                    .map(|n| format!("S{s:02}E{n:02}"))
                    .collect::<Vec<_>>()
                    .join("-")
            }
            Assignment::Extra { .. } => "extra".into(),
            Assignment::Ignore => "ignore".into(),
            Assignment::Unreadable { .. } => "unreadable".into(),
            Assignment::Movie => {
                kind = "movie";
                "movie".into()
            }
        };
        // Split titles keep the first part's name.
        plan_map
            .entry(item.title_number.to_string())
            .or_insert(json!(name));
    }

    let structure: Map<String, Value> = structure
        .iter()
        .map(|(n, cells)| (n.to_string(), json!(cells)))
        .collect();
    let episodes: Vec<Value> = episodes
        .iter()
        .map(|e| {
            json!({"season": e.season, "number": e.number, "title": "", "overview": "",
                   "airDate": null, "runtimeMins": e.runtime_mins, "still": null,
                   "source": e.source})
        })
        .collect();

    json!({
        "origin": "real",
        "note": "",
        "label": analysis.name,
        "expectChecked": false,
        "expect": {
            "kind": kind,
            "season": season,
            "disc": disc,
            "startEpisode": start.unwrap_or(1),
            "flags": flags,
            "plan": plan_map,
        },
        "episodes": episodes,
        "structure": structure,
        "analysis": av,
    })
}
