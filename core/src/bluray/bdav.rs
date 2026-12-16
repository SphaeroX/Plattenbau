//! BDAV (recorder) and AVCHD sources: clip listing, protection markers and
//! FFmpeg concat lists.

use std::path::{Path, PathBuf};

/// Warning shown for an unencrypted BDAV folder.
pub const BDAV_WARNING: &str = "BDAV (Recorder-Aufnahme) erkannt: Archiviert wird die Clipfolge (STREAM/*.m2ts) in numerischer Reihenfolge; Schnitte/Playlists der Disc werden nicht ausgewertet.";

/// Warning shown for an AACS-recordable protected BDAV folder.
pub const BDAV_ENCRYPTED_WARNING: &str = "BDAV mit AACS-recordable-Schutz (Unit_Key_RW.inf) – freie Entschlüsselung wird nicht unterstützt; MakeMKV-Backend oder laufender Hintergrund-Entschlüsseler nötig.";

/// Warning shown when AVCHD falls back to its clip sequence.
pub const AVCHD_WARNING: &str = "AVCHD-Kurzclips: Clipfolge statt Playlist.";

/// Warning text for a BDAV folder, depending on its protection.
pub fn analysis_warning(encrypted: bool) -> &'static str {
    if encrypted {
        BDAV_ENCRYPTED_WARNING
    } else {
        BDAV_WARNING
    }
}

/// Stream clips in playback order: `BDAV/STREAM/*.m2ts` or, for AVCHD,
/// `BDMV/STREAM/*.MTS`. Only numbered files are used, sorted numerically by
/// their stem; everything else is ignored.
pub fn clips(root: &Path) -> Vec<PathBuf> {
    let dir = [
        root.join("BDAV/STREAM"),
        root.join("BDMV/STREAM"),
        root.join("STREAM"),
    ]
    .into_iter()
    .find(|d| d.is_dir());
    let Some(dir) = dir else {
        return Vec::new();
    };
    let mut numbered: Vec<(u64, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("m2ts") || e.eq_ignore_ascii_case("mts"))
        })
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?;
            if !stem.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some((stem.parse::<u64>().ok()?, p))
        })
        .collect();
    numbered.sort_by_key(|(number, _)| *number);
    numbered.into_iter().map(|(_, path)| path).collect()
}

/// True when the BDAV/AVCHD tree carries AACS-recordable markers.
pub fn is_encrypted(root: &Path) -> bool {
    root.join("AACS/MKB_RW.inf").is_file()
        || root.join("AACS/AACS_av/Unit_Key_RW.inf").is_file()
        || root.join("AACS/AACS_av").is_dir()
        || root.join("AACS_av/Unit_Key_RW.inf").is_file()
        || has_cps_unit(root)
}

fn has_cps_unit(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root.join("BDAV")) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        path.is_file()
            && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                let lower = n.to_ascii_lowercase();
                lower.starts_with("cpsunit") && lower.ends_with(".cci")
            })
    })
}

/// FFmpeg concat-demuxer list, one absolute `file '…'` line per clip. Single
/// quotes are escaped the same way as everywhere else in the codebase
/// (`'` becomes `'\''`).
pub fn concat_list(clips: &[PathBuf]) -> String {
    let mut out = String::new();
    for clip in clips {
        let absolute = if clip.is_absolute() {
            clip.clone()
        } else {
            std::env::current_dir()
                .map(|dir| dir.join(clip))
                .unwrap_or_else(|_| clip.clone())
        };
        let escaped = absolute.to_string_lossy().replace('\'', "'\\''");
        out.push_str(&format!("file '{escaped}'\n"));
    }
    out
}
