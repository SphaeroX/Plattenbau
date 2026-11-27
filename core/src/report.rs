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
