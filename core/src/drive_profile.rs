//! Read-only SCSI drive profile (INQUIRY, GET CONFIGURATION features 0x0108/0x010C/0x010D).
//!
//! Only `INQUIRY` (0x12) and `GET CONFIGURATION` (0x46) with data direction IN are
//! ever sent. No write commands, no AACS challenge, no firmware access.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Direction of a SCSI data transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScsiDirection {
    In,
    Out,
}

/// Error from a SCSI transport.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct ScsiError {
    message: String,
}

impl ScsiError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Minimal SCSI transport: send one CDB, transfer one data buffer.
pub trait ScsiTransport {
    fn transfer(&self, cdb: &[u8], dir: ScsiDirection, data: &mut [u8])
    -> Result<usize, ScsiError>;
}

/// Read-only profile of an optical drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DriveProfile {
    pub vendor: String,
    pub product: String,
    pub revision: String,
    pub firmware_date: Option<String>,
    pub serial: Option<String>,
    pub aacs_version: Option<u8>,
    pub aacs_active: Option<bool>,
    pub bus_encryption_support: Option<bool>,
    pub read_drive_cert: Option<bool>,
    pub agid_count: Option<u8>,
    pub current_profile: Option<u16>,
}

const INQUIRY_LEN: usize = 36;
/// Generous GET CONFIGURATION buffer; only the observed header/descriptor
/// offsets are read.
const CONFIG_LEN: usize = 64;

const FEATURE_SERIAL: u16 = 0x0108;
const FEATURE_FIRMWARE_DATE: u16 = 0x010C;
const FEATURE_AACS: u16 = 0x010D;

/// Read the read-only profile of the drive behind `t`. `None` when INQUIRY
/// fails; missing features only leave their fields `None`.
pub fn read_profile(t: &dyn ScsiTransport) -> Option<DriveProfile> {
    // INQUIRY: EVPD=0, allocation length 36 (bytes 3..5, big-endian).
    let inquiry_cdb = [0x12, 0x00, 0x00, 0x00, INQUIRY_LEN as u8, 0x00];
    let mut inquiry = [0u8; INQUIRY_LEN];
    let n = t
        .transfer(&inquiry_cdb, ScsiDirection::In, &mut inquiry)
        .ok()?;
    if n < INQUIRY_LEN {
        return None;
    }
    let vendor = ascii_trim(&inquiry[8..16]);
    let product = ascii_trim(&inquiry[16..32]);
    let revision = ascii_trim(&inquiry[32..36]);

    let current_profile = read_current_profile(t);
    let firmware_date = read_firmware_date(t);
    let serial = read_serial(t);
    let aacs = read_aacs(t);

    Some(DriveProfile {
        vendor,
        product,
        revision,
        firmware_date,
        serial,
        aacs_version: aacs.version,
        aacs_active: aacs.active,
        bus_encryption_support: aacs.bus_encryption,
        read_drive_cert: aacs.read_drive_cert,
        agid_count: aacs.agid_count,
        current_profile,
    })
}

fn ascii_trim(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_matches(|c: char| c.is_whitespace() || c == '\0')
        .to_string()
}

/// GET CONFIGURATION CDB (10 bytes).
fn config_cdb(rt: u8, feature: u16, alloc_len: usize) -> [u8; 10] {
    let mut cdb = [0u8; 10];
    cdb[0] = 0x46;
    cdb[1] = rt;
    // Starting feature code at zero-based bytes 2..4 (SCSI bytes 3..4).
    cdb[2..4].copy_from_slice(&feature.to_be_bytes());
    cdb[7..9].copy_from_slice(&(alloc_len as u16).to_be_bytes());
    cdb
}

/// RT=0: standard configuration header: data length u32 @0..4, current
/// profile u16 @6..8.
fn read_current_profile(t: &dyn ScsiTransport) -> Option<u16> {
    let mut buf = [0u8; CONFIG_LEN];
    let cdb = config_cdb(0x00, 0, buf.len());
    let n = t.transfer(&cdb, ScsiDirection::In, &mut buf).ok()?;
    if n < 8 {
        return None;
    }
    Some(u16::from_be_bytes([buf[6], buf[7]]))
}

/// RT=2: requested feature. MMC feature header: data length u32 @0..4,
/// reserved @4..6, current profile @6..8. The feature descriptor starts at
/// byte 8: feature code u16 @8..10, version/current @10, additional length
/// @11, feature data from @12 (libaacs `mmc.c` checks `buf[8]`/`buf[9]`).
fn feature_response(t: &dyn ScsiTransport, feature: u16) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; CONFIG_LEN];
    let cdb = config_cdb(0x02, feature, buf.len());
    let n = t.transfer(&cdb, ScsiDirection::In, &mut buf).ok()?;
    if n < 12 || n > buf.len() {
        return None;
    }
    let returned_code = u16::from_be_bytes([buf[8], buf[9]]);
    if returned_code != feature {
        return None;
    }
    buf.truncate(n);
    Some(buf)
}

/// Feature 0x010C: firmware date as ASCII from byte 12 (`20190101`
/// becomes `2019-01-01`; other non-empty text is kept trimmed).
fn read_firmware_date(t: &dyn ScsiTransport) -> Option<String> {
    let buf = feature_response(t, FEATURE_FIRMWARE_DATE)?;
    if buf.len() < 13 {
        return None;
    }
    let desc = &buf[12..];
    let end = desc.iter().position(|b| *b == 0).unwrap_or(desc.len());
    let raw = String::from_utf8_lossy(&desc[..end]).trim().to_string();
    if raw.is_empty() {
        return None;
    }
    if raw.len() >= 8 && raw.as_bytes()[..8].iter().all(u8::is_ascii_digit) {
        return Some(format!("{}-{}-{}", &raw[0..4], &raw[4..6], &raw[6..8]));
    }
    Some(raw)
}

/// Feature 0x0108: drive serial number as ASCII from byte 12; empty or
/// NUL-only answers yield `None`.
fn read_serial(t: &dyn ScsiTransport) -> Option<String> {
    let buf = feature_response(t, FEATURE_SERIAL)?;
    if buf.len() < 13 {
        return None;
    }
    let desc = &buf[12..];
    let end = desc.iter().position(|b| *b == 0).unwrap_or(desc.len());
    let s = String::from_utf8_lossy(&desc[..end]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[derive(Default)]
struct AacsFields {
    version: Option<u8>,
    active: Option<bool>,
    bus_encryption: Option<bool>,
    read_drive_cert: Option<bool>,
    agid_count: Option<u8>,
}

/// Feature 0x010D: 8-byte feature header, then the 8-byte AACS descriptor.
/// Offsets (as in libaacs `mmc.c`):
/// - AACS active = `buf[2+8] & 1`
/// - Binding Nonce generation = `buf[4+8] & 1` (not stored)
/// - Bus encryption support = `buf[4+8] & 2`
/// - Read drive cert = `buf[4+8] & 0x10`
/// - AGID count = `buf[6+8] & 0x0f`
/// - AACS version = `buf[7+8]`
fn read_aacs(t: &dyn ScsiTransport) -> AacsFields {
    let Some(buf) = feature_response(t, FEATURE_AACS) else {
        return AacsFields::default();
    };
    if buf.len() < 16 {
        return AacsFields::default();
    }
    let flags = buf[4 + 8];
    AacsFields {
        version: Some(buf[7 + 8]),
        active: Some(buf[2 + 8] & 0x01 != 0),
        bus_encryption: Some(flags & 0x02 != 0),
        read_drive_cert: Some(flags & 0x10 != 0),
        agid_count: Some(buf[6 + 8] & 0x0f),
    }
}

/// Real Windows SCSI transport via `IOCTL_SCSI_PASS_THROUGH`.
#[cfg(windows)]
pub struct WindowsScsi {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl WindowsScsi {
    pub fn new(device: &str) -> Result<Self, ScsiError> {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        };

        const GENERIC_READ: u32 = 0x8000_0000;
        // IOCTL_SCSI_PASS_THROUGH requires FILE_READ_ACCESS | FILE_WRITE_ACCESS
        // (as libaacs `mmc_device_win32.c`); the opcode whitelist keeps it read-only.
        const GENERIC_WRITE: u32 = 0x4000_0000;
        let wide: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: valid NUL-terminated path; no security attributes/template.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(ScsiError::new(format!(
                "Laufwerk „{device}“ konnte nicht geöffnet werden: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(Self { handle })
    }
}

#[cfg(windows)]
impl Drop for WindowsScsi {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        // SAFETY: handle was opened by `new` and is closed exactly once.
        unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(windows)]
impl ScsiTransport for WindowsScsi {
    fn transfer(
        &self,
        cdb: &[u8],
        dir: ScsiDirection,
        data: &mut [u8],
    ) -> Result<usize, ScsiError> {
        use windows_sys::Win32::Storage::IscsiDisc::{IOCTL_SCSI_PASS_THROUGH, SCSI_PASS_THROUGH};
        use windows_sys::Win32::System::IO::DeviceIoControl;

        if dir != ScsiDirection::In {
            return Err(ScsiError::new(
                "Schreibzugriffe sind auf dem Laufwerk nicht erlaubt.",
            ));
        }
        if cdb.is_empty() || cdb.len() > 16 {
            return Err(ScsiError::new("Ungültige CDB-Länge."));
        }
        let opcode = cdb[0];
        if !matches!(opcode, 0x12 | 0x46) {
            return Err(ScsiError::new(format!(
                "Nicht erlaubter SCSI-Befehl: {opcode:#04x}"
            )));
        }

        const SENSE_LEN: usize = 32;
        const TIMEOUT_SECS: u32 = 30;
        const DATA_IN: u8 = 1;

        let header_len = std::mem::size_of::<SCSI_PASS_THROUGH>();
        let data_offset = align_up(header_len, 8);
        let sense_offset = align_up(data_offset + data.len(), 4);
        let total = sense_offset + SENSE_LEN;
        // `Vec<u64>` guarantees the 8-byte alignment `SCSI_PASS_THROUGH` needs.
        let mut raw = vec![0u64; total.div_ceil(8)];
        // SAFETY: `raw` is non-empty and at least `total` bytes long.
        let base = raw.as_mut_ptr() as *mut u8;

        let mut spt = SCSI_PASS_THROUGH {
            Length: header_len as u16,
            ScsiStatus: 0,
            PathId: 0,
            TargetId: 0,
            Lun: 0,
            CdbLength: cdb.len() as u8,
            SenseInfoLength: SENSE_LEN as u8,
            DataIn: DATA_IN,
            DataTransferLength: data.len() as u32,
            TimeOutValue: TIMEOUT_SECS,
            DataBufferOffset: data_offset,
            SenseInfoOffset: sense_offset as u32,
            ..Default::default()
        };
        spt.Cdb[..cdb.len()].copy_from_slice(cdb);
        // SAFETY: `base` is aligned and large enough for the header.
        unsafe { std::ptr::copy_nonoverlapping(&spt as *const _ as *const u8, base, header_len) };

        let mut returned = 0u32;
        // SAFETY: both buffers point into `raw` and are `total` bytes long.
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_SCSI_PASS_THROUGH,
                base as *const std::ffi::c_void,
                total as u32,
                base as *mut std::ffi::c_void,
                total as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        } != 0;
        if !ok {
            let err = std::io::Error::last_os_error();
            let message = match err.raw_os_error() {
                Some(121) | Some(1460) => {
                    "Zeitüberschreitung: Das Laufwerk hat nicht auf den SCSI-Befehl geantwortet."
                        .to_string()
                }
                _ => format!("SCSI-Befehl fehlgeschlagen: {err}"),
            };
            return Err(ScsiError::new(message));
        }

        // SAFETY: the driver wrote the pass-through header back into `base`.
        let out = unsafe { std::ptr::read_unaligned(base as *const SCSI_PASS_THROUGH) };
        if out.ScsiStatus != 0 {
            let sense_len = (out.SenseInfoLength as usize).min(SENSE_LEN);
            let mut sense = String::new();
            // SAFETY: sense buffer lies inside `raw` and `sense_len <= SENSE_LEN`.
            let sense_bytes =
                unsafe { std::slice::from_raw_parts(base.add(sense_offset), sense_len) };
            for b in sense_bytes {
                sense.push_str(&format!("{b:02x} "));
            }
            return Err(ScsiError::new(format!(
                "SCSI-Status {:#04x} (Sense: {})",
                out.ScsiStatus,
                sense.trim()
            )));
        }

        let n = (out.DataTransferLength as usize).min(data.len());
        // SAFETY: `data_offset + n` is within `raw` because `n <= data.len()`.
        let src = unsafe { std::slice::from_raw_parts(base.add(data_offset), n) };
        data[..n].copy_from_slice(src);
        Ok(n)
    }
}

#[cfg(windows)]
fn align_up(n: usize, align: usize) -> usize {
    (n + align - 1) & !(align - 1)
}

#[cfg(windows)]
fn normalize_letter(letter: &str) -> Option<char> {
    let s = letter.trim();
    let mut chars = s.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    match chars.next() {
        None => Some(first.to_ascii_uppercase()),
        Some(':') if chars.next().is_none() => Some(first.to_ascii_uppercase()),
        _ => None,
    }
}

/// Profile of the system drive `letter` (`E:` or `E`). Windows only.
#[cfg(windows)]
pub fn system_profile(letter: &str) -> Option<DriveProfile> {
    let l = normalize_letter(letter)?;
    let device = format!("\\\\.\\{l}:");
    let transport = WindowsScsi::new(&device).ok()?;
    read_profile(&transport)
}

/// Profile of the system drive: unavailable off Windows.
#[cfg(not(windows))]
pub fn system_profile(_letter: &str) -> Option<DriveProfile> {
    None
}
