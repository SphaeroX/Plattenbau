//! Direct sector access to a DVD through libdvdcss (Task_34).
//!
//! The rescue reads a title's cells itself instead of through FFmpeg so a
//! scratch costs single sectors. libdvdcss is loaded at run time from the DLL
//! shipped next to FFmpeg (`libdvdcss-2.dll`); `dvdcss_seek` with
//! `DVDCSS_SEEK_KEY` at the start of the title VOBs fetches the title key,
//! `dvdcss_read` with `DVDCSS_READ_DECRYPT` returns plain sectors.

use std::path::{Path, PathBuf};

use super::ifo::{CellMap, TitleSectors};
use crate::rescue::sectors::SectorSource;

pub const SECTOR: usize = 2048;
const SEEK_NOFLAGS: i32 = 0;
const SEEK_KEY: i32 = 2;
const READ_DECRYPT: i32 = 1;
const READ_RAW: i32 = 0;

/// Scrambling bits of an MPEG pack header (PES scrambling control).
fn is_scrambled(sector: &[u8]) -> bool {
    sector.get(0x14).is_some_and(|b| b & 0x30 != 0)
}

/// libdvdcss next to FFmpeg, else next to the app.
pub fn find_dll(ffmpeg: &Path) -> Option<PathBuf> {
    let beside = |dir: &Path| {
        super::DVDCSS_DLLS
            .iter()
            .map(|d| dir.join(d))
            .find(|p| p.is_file())
    };
    ffmpeg.parent().and_then(beside).or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().and_then(beside))
    })
}

/// `E:\` → `E:` (libdvdcss opens the raw drive); other paths stay.
fn target_string(target: &Path) -> String {
    let s = target.to_string_lossy();
    let t = s.trim_end_matches(['\\', '/']);
    if t.len() == 2 && t.ends_with(':') {
        t.to_string()
    } else {
        s.into_owned()
    }
}

#[cfg(windows)]
mod ffi {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type Handle = *mut c_void;
    type OpenFn = unsafe extern "C" fn(*const c_char) -> Handle;
    type CloseFn = unsafe extern "C" fn(Handle) -> c_int;
    type SeekFn = unsafe extern "C" fn(Handle, c_int, c_int) -> c_int;
    type ReadFn = unsafe extern "C" fn(Handle, *mut c_void, c_int, c_int) -> c_int;
    type ErrorFn = unsafe extern "C" fn(Handle) -> *const c_char;

    pub struct Lib {
        module: HMODULE,
        handle: Handle,
        close: CloseFn,
        seek: SeekFn,
        read: ReadFn,
        error: ErrorFn,
    }

    // The handle is only used by one thread at a time (the rescue loop).
    unsafe impl Send for Lib {}

    fn symbol<T>(module: HMODULE, name: &[u8]) -> Result<T, String> {
        // SAFETY: `name` is NUL-terminated; the pointer is checked before use and
        // reinterpreted as the documented libdvdcss signature.
        let p = unsafe { GetProcAddress(module, name.as_ptr()) };
        match p {
            Some(f) => Ok(unsafe { std::mem::transmute_copy(&f) }),
            None => Err(format!(
                "libdvdcss: Funktion {} fehlt",
                String::from_utf8_lossy(&name[..name.len() - 1])
            )),
        }
    }

    impl Lib {
        pub fn open(dll: &Path, target: &str) -> Result<Self, String> {
            let wide: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: NUL-terminated wide string.
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module.is_null() {
                return Err(format!("libdvdcss nicht ladbar: {}", dll.display()));
            }
            let loaded = (|| {
                let open: OpenFn = symbol(module, b"dvdcss_open\0")?;
                let close: CloseFn = symbol(module, b"dvdcss_close\0")?;
                let seek: SeekFn = symbol(module, b"dvdcss_seek\0")?;
                let read: ReadFn = symbol(module, b"dvdcss_read\0")?;
                let error: ErrorFn = symbol(module, b"dvdcss_error\0")?;
                let c = CString::new(target).map_err(|e| e.to_string())?;
                // SAFETY: valid C string; NULL is handled below.
                let handle = unsafe { open(c.as_ptr()) };
                if handle.is_null() {
                    return Err(format!("Disc lässt sich nicht öffnen: {target}"));
                }
                Ok(Lib {
                    module,
                    handle,
                    close,
                    seek,
                    read,
                    error,
                })
            })();
            if loaded.is_err() {
                // SAFETY: module came from LoadLibraryW.
                unsafe { FreeLibrary(module) };
            }
            loaded
        }

        fn last_error(&self) -> String {
            // SAFETY: libdvdcss returns a pointer into its own handle.
            let p = unsafe { (self.error)(self.handle) };
            if p.is_null() {
                return "unbekannter Fehler".into();
            }
            unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
        }

        pub fn seek(&mut self, sector: u32, flags: i32) -> Result<(), String> {
            // SAFETY: open handle.
            let r = unsafe { (self.seek)(self.handle, sector as c_int, flags) };
            if r == sector as c_int {
                Ok(())
            } else {
                Err(self.last_error())
            }
        }

        pub fn read(&mut self, buf: &mut [u8], flags: i32) -> Result<(), String> {
            let blocks = (buf.len() / super::SECTOR) as c_int;
            // SAFETY: `buf` holds `blocks` sectors.
            let r = unsafe { (self.read)(self.handle, buf.as_mut_ptr().cast(), blocks, flags) };
            if r == blocks {
                Ok(())
            } else {
                Err(self.last_error())
            }
        }
    }

    impl Drop for Lib {
        fn drop(&mut self) {
            // SAFETY: handle and module are valid until here.
            unsafe {
                (self.close)(self.handle);
                FreeLibrary(self.module);
            }
        }
    }
}

#[cfg(not(windows))]
mod ffi {
    use std::path::Path;

    pub struct Lib;

    impl Lib {
        pub fn open(_: &Path, _: &str) -> Result<Self, String> {
            Err("libdvdcss-Zugriff gibt es nur unter Windows".into())
        }
        pub fn seek(&mut self, _: u32, _: i32) -> Result<(), String> {
            unreachable!()
        }
        pub fn read(&mut self, _: &mut [u8], _: i32) -> Result<(), String> {
            unreachable!()
        }
    }
}

/// The cells of one title, read and decrypted sector by sector.
pub struct DvdTitleSource {
    lib: ffi::Lib,
    map: CellMap,
}

impl DvdTitleSource {
    /// Open the disc (`E:\`, an ISO or a device path) and fetch the title key.
    pub fn open(dll: &Path, target: &Path, title: &TitleSectors) -> Result<Self, String> {
        let mut lib = ffi::Lib::open(dll, &target_string(target))?;
        if let Err(e) = lib.seek(title.vobs_start, SEEK_KEY) {
            // libdvdcss treats every image as scrambled; an unscrambled title
            // needs no key. A scrambled one without key would give garbage.
            let first = title.cells.first().map_or(title.vobs_start, |c| c.0);
            let mut probe = vec![0u8; SECTOR];
            let clear = lib.seek(first, SEEK_NOFLAGS).is_ok()
                && lib.read(&mut probe, READ_RAW).is_ok()
                && !is_scrambled(&probe);
            if !clear {
                return Err(format!("Titelschlüssel nicht lesbar: {e}"));
            }
        }
        Ok(Self {
            lib,
            map: CellMap::new(title.cells.clone()),
        })
    }
}

impl SectorSource for DvdTitleSource {
    fn sector_size(&self) -> usize {
        SECTOR
    }
    fn sector_count(&self) -> u64 {
        self.map.sector_count()
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), String> {
        let mut at = 0usize;
        for (phys, n) in self.map.physical_runs(lba, (buf.len() / SECTOR) as u64) {
            let len = n as usize * SECTOR;
            self.lib.seek(phys, SEEK_NOFLAGS)?;
            self.lib.read(&mut buf[at..at + len], READ_DECRYPT)?;
            at += len;
        }
        if at == buf.len() {
            Ok(())
        } else {
            Err("Lesezugriff hinter dem Titelende".into())
        }
    }
}
