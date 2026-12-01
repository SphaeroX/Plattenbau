//! Optional MakeMKV backend: discovery, robot output, title mapping.
//!
//! MakeMKV is not bundled. Everything here is driven by an injected
//! [`ProcessRunner`], so no installation is needed for tests.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::process::{CommandSpec, ProcessError, ProcessRunner};
use crate::source::{Chapter, Title, TitleInput};

/// Which decryption path analysis and export use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Backend {
    /// libbluray first, MakeMKV only when keys/material are missing.
    #[default]
    Auto,
    Libbluray,
    Makemkv,
}

/// A usable `makemkvcon` binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Makemkv {
    pub exe: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LicenseState {
    Registered,
    Trial,
    Expired,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RobotEvent {
    Drive {
        index: u32,
        letter: String,
        name: String,
    },
    TitleInfo {
        title: u32,
        code: u32,
        value: String,
    },
    DiscInfo {
        code: u32,
        value: String,
    },
    Progress {
        current: u64,
        total: u64,
    },
    Message(String),
}

#[derive(Debug, Error)]
pub enum MakemkvError {
    #[error("MakeMKV ist nicht verfügbar.")]
    Missing,
    #[error("MakeMKV meldet einen Fehler: {0}")]
    Failed(String),
    #[error(transparent)]
    Process(#[from] ProcessError),
}

const EXE_64: &str = "makemkvcon64.exe";
const EXE_32: &str = "makemkvcon.exe";
const MESSAGES: &str = "--messages=-all,+5027,+5032,+5033,+5034,+5035";

fn candidates(dir: &Path) -> [PathBuf; 2] {
    [dir.join(EXE_64), dir.join(EXE_32)]
}

/// First existing binary in `exe_dirs` order, then `PATH`.
pub fn find(exe_dirs: &[PathBuf], path: Option<&OsStr>) -> Option<Makemkv> {
    for dir in exe_dirs {
        for exe in candidates(dir) {
            if exe.is_file() {
                return Some(Makemkv { exe });
            }
        }
    }
    let path = path?;
    for dir in std::env::split_paths(path) {
        for exe in candidates(&dir) {
            if exe.is_file() {
                return Some(Makemkv { exe });
            }
        }
    }
    None
}

/// `find` with the usual Windows install folders and the real `PATH`.
pub fn find_from_env() -> Option<Makemkv> {
    let dirs: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join("MakeMKV"))
        .collect();
    find(&dirs, std::env::var_os("PATH").as_deref())
}

pub fn version(runner: &dyn ProcessRunner, m: &Makemkv) -> Option<String> {
    let out = runner
        .run(&CommandSpec::new(&m.exe).arg("--version"))
        .ok()?;
    let text = format!("{}\n{}", out.stdout, out.stderr);
    let line = text.lines().find(|l| l.contains("MakeMKV v"))?;
    let v = line.split("MakeMKV v").nth(1)?.split_whitespace().next()?;
    v.chars()
        .all(|c| c.is_ascii_digit() || c == '.')
        .then(|| v.to_string())
}

pub fn license_state(runner: &dyn ProcessRunner, m: &Makemkv) -> LicenseState {
    let Ok(out) = runner.run(&CommandSpec::new(&m.exe).arg("--version")) else {
        return LicenseState::Unknown;
    };
    let text = format!("{}\n{}", out.stdout, out.stderr).to_ascii_lowercase();
    if text.contains("expired") {
        LicenseState::Expired
    } else if text.contains("registered") {
        LicenseState::Registered
    } else if text.contains("evaluation") || text.contains("trial") {
        LicenseState::Trial
    } else if out.stderr.trim().is_empty() {
        // A registered install prints nothing about the licence.
        LicenseState::Registered
    } else {
        LicenseState::Unknown
    }
}

/// Split one robot line into fields; `"` protects `,` and `;`.
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in line.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' | ';' if !quoted => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    out.push(cur);
    out
}

fn num<T: std::str::FromStr>(s: &str) -> Option<T> {
    s.trim().parse().ok()
}

/// Parse `--robot` output. Broken lines are skipped, never fatal.
pub fn parse_robot(text: &str) -> Vec<RobotEvent> {
    let mut events = Vec::new();
    for line in text.lines() {
        let Some((tag, rest)) = line.split_once(':') else {
            continue;
        };
        let f = fields(rest);
        let ev: Option<RobotEvent> = (|| {
            Some(match tag {
                "DRV" if f.len() >= 6 => RobotEvent::Drive {
                    index: num(&f[0])?,
                    name: f[4].clone(),
                    letter: f[5].clone(),
                },
                "TINFO" if f.len() >= 4 => RobotEvent::TitleInfo {
                    title: num(&f[0])?,
                    code: num(&f[1])?,
                    value: f[3].clone(),
                },
                "CINFO" if f.len() >= 3 => RobotEvent::DiscInfo {
                    code: num(&f[0])?,
                    value: f[2].clone(),
                },
                "PRGV" if f.len() >= 2 => RobotEvent::Progress {
                    current: num(&f[0])?,
                    total: f.get(2).and_then(|v| num(v)).or_else(|| num(&f[1]))?,
                },
                "MSG" if f.len() >= 4 => RobotEvent::Message(f[3].clone()),
                _ => return None,
            })
        })();
        if let Some(ev) = ev {
            events.push(ev);
        }
    }
    events
}

/// `H:MM:SS` or `MM:SS` into seconds.
pub fn parse_duration(s: &str) -> Option<f64> {
    let parts: Vec<f64> = s
        .split(':')
        .map(|p| p.trim().parse::<f64>().ok())
        .collect::<Option<Vec<f64>>>()?;
    match parts.as_slice() {
        [h, m, sec] => Some(h * 3600.0 + m * 60.0 + sec),
        [m, sec] => Some(m * 60.0 + sec),
        _ => None,
    }
}

pub fn parse_size(s: &str) -> Option<u64> {
    s.trim().parse().ok()
}

pub fn drive_index(events: &[RobotEvent], letter: &str) -> Option<u32> {
    events.iter().find_map(|e| match e {
        RobotEvent::Drive {
            index, letter: l, ..
        } if l.eq_ignore_ascii_case(letter) => Some(*index),
        _ => None,
    })
}

fn value(events: &[RobotEvent], title: u32, code: u32) -> Option<String> {
    events.iter().find_map(|e| match e {
        RobotEvent::TitleInfo {
            title: t,
            code: c,
            value,
        } if *t == title && *c == code => Some(value.clone()),
        _ => None,
    })
}

/// Build titles from `TINFO` groups, in id order.
pub fn titles(events: &[RobotEvent], disc_index: u32, exe: &Path) -> Vec<Title> {
    let mut ids: Vec<u32> = events
        .iter()
        .filter_map(|e| match e {
            RobotEvent::TitleInfo { title, .. } => Some(*title),
            _ => None,
        })
        .collect();
    ids.sort_unstable();
    ids.dedup();

    ids.into_iter()
        .enumerate()
        .map(|(i, id)| {
            let duration = value(events, id, 9)
                .as_deref()
                .and_then(parse_duration)
                .unwrap_or(0.0);
            let count: usize = value(events, id, 8)
                .as_deref()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let step = if count > 0 {
                duration / count as f64
            } else {
                0.0
            };
            let chapters = (0..count)
                .map(|n| Chapter {
                    start_secs: step * n as f64,
                    end_secs: if n + 1 == count {
                        duration
                    } else {
                        step * (n + 1) as f64
                    },
                    title: None,
                })
                .collect();
            let mut t = Title::empty(
                i as u32 + 1,
                TitleInput::MakeMkvTitle {
                    exe: exe.to_path_buf(),
                    disc_index,
                    title_id: id,
                },
            );
            t.duration_secs = duration;
            t.chapters = chapters;
            t.makemkv = Some(crate::source::MakemkvTitleInfo {
                name: value(events, id, 2)
                    .filter(|n| !n.trim().is_empty())
                    .or_else(|| Some(format!("Titel {}", i + 1))),
                size_bytes: value(events, id, 10)
                    .as_deref()
                    .and_then(parse_size)
                    .unwrap_or(0),
                source: value(events, id, 16),
            });
            t
        })
        .collect()
}

pub fn info_command(exe: &Path, disc: u32) -> CommandSpec {
    CommandSpec::new(exe)
        .arg("--robot")
        .arg(MESSAGES)
        .arg("info")
        .arg(format!("disc:{disc}"))
}

/// Share of the rip that is done, from a `PRGV:current,total,max` line: the
/// overall bar, or the current one while the overall bar is still at zero.
/// Both bars count up to `max`. `None` for every other line.
pub fn rip_progress(line: &str) -> Option<f64> {
    let mut f = line.strip_prefix("PRGV:")?.split(',');
    let current: f64 = num(f.next()?)?;
    let overall: f64 = num(f.next()?)?;
    let max: f64 = num(f.next()?)?;
    if max <= 0.0 {
        return None;
    }
    let value = if overall > 0.0 { overall } else { current };
    Some((value / max).clamp(0.0, 1.0))
}

/// `makemkvcon mkv <source> <title id> <destination folder>`: MakeMKV names the
/// file itself and writes it into the (existing) folder.
pub fn mkv_command(exe: &Path, disc: u32, title: u32, dest_dir: &Path) -> CommandSpec {
    CommandSpec::new(exe)
        .arg("--robot")
        .arg(MESSAGES)
        .arg("mkv")
        .arg(format!("disc:{disc}"))
        .arg(title.to_string())
        .arg(dest_dir.as_os_str())
}

pub fn info(
    runner: &dyn ProcessRunner,
    m: &Makemkv,
    disc: u32,
) -> Result<Vec<RobotEvent>, MakemkvError> {
    let out = runner.run(&info_command(&m.exe, disc))?;
    if !out.success() {
        return Err(MakemkvError::Failed(
            out.stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("unbekannter Fehler")
                .trim()
                .to_string(),
        ));
    }
    Ok(parse_robot(&out.stdout))
}
