//! Detect running background decrypters (AnyDVD HD, Passkey, Xreveal, DVDFab).
//!
//! Detection only; the programs themselves are never launched or bundled.

use std::path::Path;

use serde::Serialize;

use crate::process::{CommandSpec, ProcessRunner};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DecrypterKind {
    AnyDvd,
    Passkey,
    Xreveal,
    Dvdfab,
}

impl DecrypterKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::AnyDvd => "AnyDVD HD",
            Self::Passkey => "DVDFab Passkey",
            Self::Xreveal => "Xreveal",
            Self::Dvdfab => "DVDFab",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decrypter {
    pub kind: DecrypterKind,
    pub process: String,
}

fn kind_of(name: &str) -> Option<DecrypterKind> {
    let n = name.to_ascii_lowercase();
    if n == "anydvd.exe" {
        Some(DecrypterKind::AnyDvd)
    } else if n.starts_with("passkey") {
        Some(DecrypterKind::Passkey)
    } else if n.starts_with("xreveal") {
        Some(DecrypterKind::Xreveal)
    } else if n.starts_with("dvdfab") {
        Some(DecrypterKind::Dvdfab)
    } else {
        None
    }
}

fn process_name(row: &str) -> Option<&str> {
    let row = row.trim();
    let name = if let Some(rest) = row.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        row.split(',').next()?.trim_matches('"')
    };
    (!name.is_empty()).then_some(name)
}

/// Parse `tasklist /fo csv /nh` rows; unknown rows are skipped.
pub fn parse_tasklist(csv: &str) -> Vec<Decrypter> {
    csv.lines()
        .filter_map(process_name)
        .filter_map(|name| {
            kind_of(name).map(|kind| Decrypter {
                kind,
                process: name.to_string(),
            })
        })
        .collect()
}

/// Currently running decrypters; any failure is an empty list.
pub fn running(runner: &dyn ProcessRunner) -> Vec<Decrypter> {
    let command = CommandSpec::new("tasklist").args(["/fo", "csv", "/nh"]);
    runner
        .run(&command)
        .ok()
        .filter(|out| out.success())
        .map(|out| parse_tasklist(&out.stdout))
        .unwrap_or_default()
}

/// True when any decrypter is listed (quick check for analysis options).
pub fn active(runner: &dyn ProcessRunner) -> bool {
    !running(runner).is_empty()
}

/// `disc.inf` in the disc root is written by these programs (Task_25 reads it).
pub fn has_disc_inf(root: &Path) -> bool {
    root.join(super::DISC_INF).is_file()
}
