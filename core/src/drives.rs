//! Optical drives: enumeration, change detection, eject and read-error classification.
//!
//! Platform calls live behind [`DriveProvider`] so the logic is testable without hardware.
//! Nothing here decrypts or bypasses copy protection – protected discs are only recognized.

use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

use crate::bluray::decrypter;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    /// `E:`
    pub letter: String,
    /// `E:\` – usable as source path for [`crate::source::analyze_source`].
    pub path: PathBuf,
    /// Volume label of the inserted disc.
    pub label: Option<String>,
    pub has_media: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DriveEvent {
    Inserted(DriveInfo),
    Removed { letter: String },
}

#[derive(Debug, Error)]
pub enum DriveError {
    #[error("„{0}“ ist kein optisches Laufwerk.")]
    NotOptical(String),
    #[error("Auswerfen fehlgeschlagen: {0}")]
    Eject(String),
}

pub trait DriveProvider: Send + Sync {
    fn list(&self) -> Vec<DriveInfo>;
    fn eject(&self, letter: &str) -> Result<(), DriveError>;
}

/// Drive holding `source` (`E:\`, `e:`, `E:\VIDEO_TS`), by its letter.
fn drive_of<'a>(drives: &'a [DriveInfo], source: &Path) -> Option<&'a DriveInfo> {
    let s = source.to_string_lossy();
    let letter = s.get(..2)?;
    drives
        .iter()
        .find(|d| d.letter.eq_ignore_ascii_case(letter))
}

/// Volume label of the disc in the drive holding `source`, if known. Kept
/// with a job from the drive (`Job::disc_label`).
pub fn disc_label(drives: &dyn DriveProvider, source: &Path) -> Option<String> {
    drive_of(&drives.list(), source).and_then(|d| d.label.clone())
}

/// Before reading from the drive: is the disc of the job (`expected`) in it?
/// A drive that cannot be found, or a disc without a known label, is not
/// checked (as before the check existed).
pub fn check_disc(drives: &dyn DriveProvider, source: &Path, expected: &str) -> Result<(), String> {
    let list = drives.list();
    let Some(d) = drive_of(&list, source) else {
        return Ok(());
    };
    if !d.has_media {
        return Err(format!(
            "Im Laufwerk {} liegt keine Disc. Der Auftrag gehört zur Disc „{expected}“: bitte diese Disc einlegen und „Erneut“ wählen.",
            d.letter
        ));
    }
    match &d.label {
        Some(label) if label != expected => Err(format!(
            "Im Laufwerk {} liegt die Disc „{label}“, der Auftrag gehört aber zur Disc „{expected}“. Bitte die richtige Disc einlegen und „Erneut“ wählen; gelesen wurde nichts.",
            d.letter
        )),
        _ => Ok(()),
    }
}

/// Events between two snapshots. A changed label counts as remove + insert.
pub fn diff_drives(before: &[DriveInfo], after: &[DriveInfo]) -> Vec<DriveEvent> {
    let mut events = Vec::new();
    let find = |list: &[DriveInfo], l: &str| list.iter().find(|d| d.letter == l).cloned();
    for b in before.iter().filter(|d| d.has_media) {
        match find(after, &b.letter) {
            Some(a) if a.has_media && a.label == b.label => {}
            _ => events.push(DriveEvent::Removed {
                letter: b.letter.clone(),
            }),
        }
    }
    for a in after.iter().filter(|d| d.has_media) {
        match find(before, &a.letter) {
            Some(b) if b.has_media && b.label == a.label => {}
            _ => events.push(DriveEvent::Inserted(a.clone())),
        }
    }
    events
}

/// Why a disc could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum ReadIssue {
    CopyProtected,
    NoMedia,
    /// ARccOS/PuppetLock/RipGuard: deliberately damaged sectors or cells.
    StructuralProtection,
    Unreadable(String),
}

impl ReadIssue {
    pub fn message(&self) -> String {
        match self {
            ReadIssue::CopyProtected => {
                "Diese Disc ist kopiergeschützt, die Entschlüsselung ist fehlgeschlagen. Versuchen Sie ein anderes Laufwerk oder legen Sie die Disc als ISO ein.".into()
            }
            ReadIssue::NoMedia => "Keine Disc eingelegt oder das Laufwerk ist nicht bereit.".into(),
            ReadIssue::StructuralProtection => {
                "Die Disc nutzt einen DVD-Strukturschutz (ARccOS/PuppetLock/RipGuard). Beschädigte Stellen werden übersprungen; der Titel kann Lücken haben.".into()
            }
            ReadIssue::Unreadable(d) => format!("Die Disc konnte nicht gelesen werden: {d}"),
        }
    }
}

/// Markers of deliberately damaged sectors/cells (ARccOS, PuppetLock, RipGuard).
const STRUCTURAL_MARKERS: [&str; 8] = [
    "md5 mismatch",
    "arccos",
    "puppetlock",
    "ripguard",
    "bad sector",
    "uncorrectable",
    "sector read error",
    "error while decoding",
];

/// Enough hits to call it structural protection instead of a scratch.
const STRUCTURAL_HITS: usize = 3;

/// Classify FFmpeg/libdvdread/libbluray error output.
pub fn classify_read_error(stderr: &str) -> ReadIssue {
    let s = stderr.to_lowercase();
    // A missing disc wins: libbluray often appends AACS noise to a "no media" error.
    if s.contains("nicht bereit") || s.contains("not ready") || s.contains("no medium") {
        return ReadIssue::NoMedia;
    }
    let protected = [
        "encrypted",
        "libdvdcss",
        "scrambled",
        "css authentication",
        "css ",
        "readdisckey failed",
        "disc key",
        "authentication success flag",
        "cannot decrypt",
        "aacs",
        "unit key",
        "volume id",
        "mkb",
        "decryption key",
        "revoked",
        "bus encryption",
        "bd+",
        "libaacs",
        "libbdplus",
    ];
    if protected.iter().any(|p| s.contains(p)) {
        return ReadIssue::CopyProtected;
    }
    if structural_protection(&s) {
        return ReadIssue::StructuralProtection;
    }
    let last = stderr
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("unbekannter Fehler");
    ReadIssue::Unreadable(last.to_string())
}

/// A checksum mismatch is unambiguous; single sector errors are not.
fn structural_protection(lower: &str) -> bool {
    if lower.contains("md5 mismatch") {
        return true;
    }
    let hits: usize = STRUCTURAL_MARKERS
        .iter()
        .map(|m| lower.matches(m).count())
        .sum();
    hits >= STRUCTURAL_HITS
}

/// Public for the probe retry, which needs the structural signal even when a
/// decryption marker takes precedence in [`classify_read_error`].
pub fn has_structural_markers(stderr: &str) -> bool {
    structural_protection(&stderr.to_lowercase())
}

/// Running background decrypters (Task_31); never fails.
pub fn running_decrypters(runner: &dyn crate::process::ProcessRunner) -> Vec<decrypter::Decrypter> {
    decrypter::running(runner)
}

/// The real Windows drives.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemDrives;

fn valid_letter(letter: &str) -> Option<char> {
    let mut c = letter.chars();
    match (c.next(), c.next(), c.next()) {
        (Some(l), Some(':'), None) if l.is_ascii_alphabetic() => Some(l.to_ascii_uppercase()),
        _ => None,
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetLogicalDrives,
        GetVolumeInformationW, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::IOCTL_STORAGE_EJECT_MEDIA;

    const DRIVE_CDROM: u32 = 5;
    const GENERIC_READ: u32 = 0x8000_0000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn is_optical(l: char) -> bool {
        let root = wide(&format!("{l}:\\"));
        // SAFETY: `root` is a valid, NUL-terminated UTF-16 string.
        unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_CDROM }
    }

    pub fn list() -> Vec<DriveInfo> {
        // SAFETY: plain query without arguments.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| (b'A' + i) as char)
            .filter(|l| is_optical(*l))
            .map(|l| {
                let root = wide(&format!("{l}:\\"));
                let mut name = [0u16; 261];
                // SAFETY: buffers are valid for the given lengths; unused outputs are null.
                let ok = unsafe {
                    GetVolumeInformationW(
                        root.as_ptr(),
                        name.as_mut_ptr(),
                        name.len() as u32,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        0,
                    )
                } != 0;
                let len = name.iter().position(|c| *c == 0).unwrap_or(0);
                let label = ok
                    .then(|| String::from_utf16_lossy(&name[..len]))
                    .filter(|s| !s.is_empty());
                DriveInfo {
                    letter: format!("{l}:"),
                    path: PathBuf::from(format!("{l}:\\")),
                    label,
                    has_media: ok,
                }
            })
            .collect()
    }

    pub fn eject(l: char) -> Result<(), DriveError> {
        let dev = wide(&format!("\\\\.\\{l}:"));
        // SAFETY: valid path, no security attributes, no template.
        let h = unsafe {
            CreateFileW(
                dev.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(DriveError::Eject(
                std::io::Error::last_os_error().to_string(),
            ));
        }
        let mut returned = 0u32;
        // SAFETY: `h` is a valid handle; the IOCTL takes no buffers.
        let ok = unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_EJECT_MEDIA,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        } != 0;
        let err = std::io::Error::last_os_error();
        // SAFETY: closing the handle we opened.
        unsafe { CloseHandle(h) };
        if ok {
            Ok(())
        } else {
            Err(DriveError::Eject(err.to_string()))
        }
    }
}

impl DriveProvider for SystemDrives {
    fn list(&self) -> Vec<DriveInfo> {
        #[cfg(windows)]
        {
            win::list()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    }

    fn eject(&self, letter: &str) -> Result<(), DriveError> {
        let l = valid_letter(letter).ok_or_else(|| DriveError::NotOptical(letter.to_string()))?;
        #[cfg(windows)]
        {
            if !win::is_optical(l) {
                return Err(DriveError::NotOptical(letter.to_string()));
            }
            win::eject(l)
        }
        #[cfg(not(windows))]
        {
            let _ = l;
            Err(DriveError::NotOptical(letter.to_string()))
        }
    }
}
