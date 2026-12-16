//! BD+ state: what the disc needs and whether the machine can provide it.
//!
//! BD+ is independent of AACS. Without VM or conversion tables libaacs still
//! "succeeds", but the picture can be broken. Only states are exposed here.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::process::CommandSpec;

use super::BDSVM_DIR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VmState {
    Missing,
    Partial,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableState {
    Missing,
    Ready(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BdPlusState {
    /// No `BDSVM` on the disc.
    None,
    /// BD+ present, but libbdplus, VM or tables are missing.
    NeededButUnavailable,
    VmReady,
    TablesReady,
}

fn has_svm(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                e.path().is_file()
                    && e.metadata().map(|m| m.len() > 0).unwrap_or(false)
                    && e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case("svm"))
            })
        })
        .unwrap_or(false)
}

/// True when the disc carries a non-empty `BDSVM/*.svm`.
pub fn has_bdplus(root: &Path) -> bool {
    has_svm(&root.join(BDSVM_DIR))
}

/// State of `%APPDATA%\bdplus\vm0`.
pub fn vm_state(bdplus_dir: &Path) -> VmState {
    let vm = bdplus_dir.join("vm0");
    if !vm.is_dir() {
        return VmState::Missing;
    }
    if vm.join("BUDA.xml").is_file() && has_svm(&vm) {
        VmState::Ready
    } else {
        VmState::Partial
    }
}

/// Number of cached conversion tables in `%APPDATA%\bdplus\convtab`.
pub fn table_state(bdplus_dir: &Path) -> TableState {
    let count = std::fs::read_dir(bdplus_dir.join("convtab"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case("bin"))
                })
                .count() as u32
        })
        .unwrap_or(0);
    if count == 0 {
        TableState::Missing
    } else {
        TableState::Ready(count)
    }
}

/// Overall state; the VM wins when both kinds of material exist.
pub fn state(root: &Path, bdplus_dir: &Path, dll_present: bool) -> BdPlusState {
    state_known(has_bdplus(root), bdplus_dir, dll_present)
}

/// [`state`] for a disc whose BD+ marker was already read (ISO image).
pub fn state_known(has_bdplus: bool, bdplus_dir: &Path, dll_present: bool) -> BdPlusState {
    if !has_bdplus {
        return BdPlusState::None;
    }
    if !dll_present {
        return BdPlusState::NeededButUnavailable;
    }
    if vm_state(bdplus_dir) == VmState::Ready {
        BdPlusState::VmReady
    } else if matches!(table_state(bdplus_dir), TableState::Ready(_)) {
        BdPlusState::TablesReady
    } else {
        BdPlusState::NeededButUnavailable
    }
}

/// Install-level BD+ material state (for the settings card).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BdPlusMaterial {
    pub vm: VmState,
    pub tables: TableState,
}

impl BdPlusMaterial {
    pub fn read(bdplus_dir: &Path) -> Self {
        Self {
            vm: vm_state(bdplus_dir),
            tables: table_state(bdplus_dir),
        }
    }

    /// `Some` source when usable material exists, VM first.
    pub fn source(&self) -> Option<&'static str> {
        match (self.vm, self.tables) {
            (VmState::Ready, _) => Some("vm"),
            (_, TableState::Ready(_)) => Some("tables"),
            _ => None,
        }
    }
}

/// Let libbluray load `libbdplus.dll` from the app folder first.
pub fn with_support(command: CommandSpec, ffmpeg: &Path) -> CommandSpec {
    super::aacs::with_support(command, ffmpeg)
}

/// Store a fetched conversion table under its media-key file name. Existing
/// files are never overwritten (they are known-good material).
pub fn install_table(
    convtab_dir: &Path,
    file_name: &str,
    bytes: &[u8],
) -> std::io::Result<std::path::PathBuf> {
    let bad = |msg: &str| std::io::Error::new(std::io::ErrorKind::InvalidInput, msg);
    if !super::fvonline::valid_table_name(file_name) {
        return Err(bad("Dateiname passt nicht zum Schema"));
    }
    if !(2..=4 * 1024 * 1024).contains(&bytes.len()) {
        return Err(bad("Tabelle hat unzulässige Größe"));
    }
    let target = convtab_dir.join(file_name);
    if target.is_file() {
        return Ok(target);
    }
    std::fs::create_dir_all(convtab_dir)?;
    let mut part = target.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, &target)?;
    Ok(target)
}

/// BD+ content code facts read from the header of `BDSVM/00000.svm`.
///
/// BD+ has no generation field in the header: libbdplus derives the generation
/// from the creation date (year BE16 @0x0d, month @0x0f, day @0x10) by counting
/// the known threshold dates (`bdsvm/loader.c::_code_version_check`, 0.2.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BdPlusCode {
    /// Packed as `YYYYMMDD`.
    pub date: u32,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    /// 0..=16; dates after 2013-04-30 stay at 16 (`newer_than_table`).
    pub generation: u8,
    pub newer_than_table: bool,
}

/// Thresholds of the known BD+ generations 1..=16 (libbdplus 0.2.0). The
/// 2011-11-16 threshold appears twice (gen 12/13), so dates from that day
/// count 13 and gen 12 is practically unreachable.
const GENERATION_DATES: [(u16, u8, u8); 16] = [
    (2007, 6, 8),
    (2007, 12, 20),
    (2008, 4, 14),
    (2008, 8, 22),
    (2009, 2, 2),
    (2009, 3, 31),
    (2009, 8, 18),
    (2010, 3, 6),
    (2010, 9, 3),
    (2011, 2, 28),
    (2011, 6, 1),
    (2011, 11, 16),
    (2011, 11, 16),
    (2012, 8, 7),
    (2013, 1, 25),
    (2013, 4, 30),
];

const LAST_KNOWN: (u16, u8, u8) = (2013, 4, 30);

/// Parse the first bytes of an SVM file (header is 0x18 bytes).
pub fn code_from_bytes(head: &[u8]) -> Option<BdPlusCode> {
    if head.len() < 0x11 {
        return None;
    }
    let year = u16::from_be_bytes([head[0x0d], head[0x0e]]);
    let month = head[0x0f];
    let day = head[0x10];
    if !(2000..=2100).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || day > days_in_month(year, month)
    {
        return None;
    }
    let date = year as u32 * 10_000 + month as u32 * 100 + day as u32;
    let generation = GENERATION_DATES
        .iter()
        .filter(|&&(y, m, d)| (year, month, day) >= (y, m, d))
        .count() as u8;
    let newer_than_table = (year, month, day) > LAST_KNOWN;
    Some(BdPlusCode {
        date,
        year,
        month,
        day,
        generation,
        newer_than_table,
    })
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 => {
            let leap =
                (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
            if leap { 29 } else { 28 }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Read the SVM header of a file (the magic `BDSVM_CC` is not required, like
/// libbdplus only logs a mismatch).
pub fn read_code(svm: &Path) -> Option<BdPlusCode> {
    use std::io::Read;
    let mut head = [0u8; 0x18];
    let mut file = std::fs::File::open(svm).ok()?;
    file.read_exact(&mut head).ok()?;
    code_from_bytes(&head)
}

/// BD+ code facts of a disc tree (`BDSVM/00000.svm`).
pub fn code_from_disc(root: &Path) -> Option<BdPlusCode> {
    read_code(&root.join(BDSVM_DIR).join("00000.svm"))
}

fn fmt_date(code: &BdPlusCode) -> String {
    format!("{:04}-{:02}-{:02}", code.year, code.month, code.day)
}

/// Honest note when libbdplus 0.2.0 only recognises the generation.
pub fn generation_note(code: &BdPlusCode) -> Option<String> {
    if code.newer_than_table {
        return Some(format!(
            "BD+-Datum {} liegt nach der letzten bekannten Generation (2013-04-30) – Behandlung wie Gen 16, tatsächliche Generation unbekannt.",
            fmt_date(code)
        ));
    }
    if code.generation >= 4 {
        return Some(format!(
            "BD+ Generation {} ({}): von libbdplus 0.2.0 nur erkannt, nicht getestet (getestet: Gen 1–2); ohne VM/Konvertierungstabelle kann das Bild Fehler haben.",
            code.generation,
            fmt_date(code)
        ));
    }
    None
}
