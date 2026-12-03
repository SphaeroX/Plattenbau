//! Access to CSS-encrypted DVDs via libdvdcss.
//!
//! FFmpeg's `dvdvideo` demuxer decrypts through libdvdread, which either links
//! libdvdcss statically or loads `libdvdcss.dll`/`libdvdcss-2.dll` next to the
//! executable. This module detects that capability and provides the fallback
//! methods used when the default decryption (cached/disc key) fails – typically
//! on drives whose region does not match the disc.

pub mod css;
pub mod ifo;

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::process::CommandSpec;

/// Environment variable understood by libdvdcss.
pub const METHOD_ENV: &str = "DVDCSS_METHOD";
/// DLL names libdvdread tries to load.
pub const DVDCSS_DLLS: [&str; 2] = ["libdvdcss.dll", "libdvdcss-2.dll"];
/// Marker for a statically linked libdvdcss inside the FFmpeg binary.
const STATIC_MARKER: &[u8] = b"DVDCSS_METHOD";
const SCAN_CHUNK: usize = 4 * 1024 * 1024;

/// Decryption strategy passed to libdvdcss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CssMethod {
    /// Cached/disc key from the drive (fast, needs matching region).
    Key,
    /// Known-plaintext attack on the title key (slower, region-independent).
    Title,
}

impl CssMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            CssMethod::Key => "key",
            CssMethod::Title => "title",
        }
    }

    /// Order tried after the libdvdcss default failed.
    pub fn fallbacks() -> [CssMethod; 2] {
        [CssMethod::Key, CssMethod::Title]
    }
}

/// Extra input options that make libdvdread tolerate damaged sectors.
pub const FAULT_TOLERANT_ARGS: [&str; 4] =
    ["-err_detect", "ignore_err", "-fflags", "+discardcorrupt"];

/// One read attempt for a DVD title. Structural damage is handled after the CSS
/// fallbacks so decryption errors keep their own classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DvdRetry {
    Default,
    Css(CssMethod),
    FaultTolerant,
}

impl DvdRetry {
    /// Attempts in order, after the plain default.
    pub fn fallbacks() -> [DvdRetry; 3] {
        [
            DvdRetry::Css(CssMethod::Key),
            DvdRetry::Css(CssMethod::Title),
            DvdRetry::FaultTolerant,
        ]
    }

    pub fn css_method(self) -> Option<CssMethod> {
        match self {
            DvdRetry::Css(m) => Some(m),
            _ => None,
        }
    }

    pub fn is_fault_tolerant(self) -> bool {
        self == DvdRetry::FaultTolerant
    }
}

/// `DVDCSS_METHOD=<method>` for [`CommandSpec`].
pub fn env_for(method: CssMethod) -> (OsString, OsString) {
    (METHOD_ENV.into(), method.as_str().into())
}

/// True when the given FFmpeg can decrypt CSS: statically linked (marker in the
/// binary) or a libdvdcss DLL beside it.
pub fn has_css_support(ffmpeg: &Path) -> bool {
    if let Some(dir) = ffmpeg.parent()
        && DVDCSS_DLLS.iter().any(|d| dir.join(d).is_file())
    {
        return true;
    }
    file_contains(ffmpeg, STATIC_MARKER)
}

fn file_contains(path: &Path, needle: &[u8]) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let overlap = needle.len().saturating_sub(1);
    let mut buf = vec![0u8; SCAN_CHUNK];
    let mut carry: Vec<u8> = Vec::with_capacity(overlap);
    loop {
        let Ok(n) = file.read(&mut buf) else {
            return false;
        };
        if n == 0 {
            return false;
        }
        let mut window = std::mem::take(&mut carry);
        window.extend_from_slice(&buf[..n]);
        if window.windows(needle.len()).any(|w| w == needle) {
            return true;
        }
        carry = window[window.len() - overlap.min(window.len())..].to_vec();
    }
}

/// Prepend the app's own folder to `PATH` so libdvdread also finds a bundled
/// libdvdcss DLL when the user configured an FFmpeg in another folder.
pub fn with_dll_path(command: CommandSpec) -> CommandSpec {
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    else {
        return command;
    };
    let path = match std::env::var_os("PATH") {
        Some(old) if !old.is_empty() => {
            let mut joined = OsString::from(dir);
            joined.push(";");
            joined.push(old);
            joined
        }
        _ => dir.into_os_string(),
    };
    command.env("PATH", path)
}

/// Folder of a libdvdcss DLL next to `ffmpeg`, if any.
pub fn dll_folder(ffmpeg: &Path) -> Option<PathBuf> {
    let dir = ffmpeg.parent()?;
    DVDCSS_DLLS
        .iter()
        .find(|d| dir.join(d).is_file())
        .map(|_| dir.to_path_buf())
}
