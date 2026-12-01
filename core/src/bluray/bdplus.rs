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
    if !has_bdplus(root) {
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
