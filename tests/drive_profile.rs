//! Read-only SCSI drive profile: INQUIRY, current profile, AACS/firmware/serial features.

use std::collections::HashMap;
use std::sync::Mutex;

use plattenbau_core::drive_profile::{
    DriveProfile, ScsiDirection, ScsiError, ScsiTransport, read_profile,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    cdb: Vec<u8>,
    dir: ScsiDirection,
    buffer_len: usize,
}

struct FakeScsi {
    inquiry: Option<Vec<u8>>,
    current_profile: Option<Vec<u8>>,
    features: HashMap<u16, Vec<u8>>,
    calls: Mutex<Vec<Call>>,
}

impl FakeScsi {
    fn new() -> Self {
        Self {
            inquiry: Some(inquiry_response("ASUS", "BW-16D1HT", "3.10")),
            current_profile: Some(config_response(0x0040)),
            features: HashMap::new(),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn with_feature(mut self, code: u16, data: Vec<u8>) -> Self {
        self.features.insert(code, data);
        self
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}

impl ScsiTransport for FakeScsi {
    fn transfer(
        &self,
        cdb: &[u8],
        dir: ScsiDirection,
        data: &mut [u8],
    ) -> Result<usize, ScsiError> {
        self.calls.lock().unwrap().push(Call {
            cdb: cdb.to_vec(),
            dir,
            buffer_len: data.len(),
        });
        if dir != ScsiDirection::In {
            return Err(ScsiError::new("fake only accepts reads"));
        }
        let response = match cdb.first().copied() {
            Some(0x12) => self.inquiry.as_ref(),
            Some(0x46) => {
                if cdb.get(1).copied().unwrap_or(0) & 0x03 == 0 {
                    self.current_profile.as_ref()
                } else {
                    let code =
                        u16::from_be_bytes([*cdb.get(2).unwrap_or(&0), *cdb.get(3).unwrap_or(&0)]);
                    self.features.get(&code)
                }
            }
            _ => None,
        };
        let response = response.ok_or_else(|| ScsiError::new("feature not available"))?;
        let n = response.len().min(data.len());
        data[..n].copy_from_slice(&response[..n]);
        Ok(n)
    }
}

fn field(s: &str, len: usize) -> Vec<u8> {
    let mut v = vec![b' '; len];
    let bytes = s.as_bytes();
    let n = bytes.len().min(len);
    v[..n].copy_from_slice(&bytes[..n]);
    v
}

fn inquiry_response(vendor: &str, product: &str, revision: &str) -> Vec<u8> {
    let mut b = vec![0u8; 36];
    b[0] = 0x00;
    b[4] = 31;
    b[8..16].copy_from_slice(&field(vendor, 8));
    b[16..32].copy_from_slice(&field(product, 16));
    b[32..36].copy_from_slice(&field(revision, 4));
    b
}

fn config_response(current_profile: u16) -> Vec<u8> {
    let mut b = vec![0u8; 32];
    let total = b.len() as u32;
    b[0..4].copy_from_slice(&total.to_be_bytes());
    b[6..8].copy_from_slice(&current_profile.to_be_bytes());
    b
}

/// GET CONFIGURATION answer as MMC defines it: 8-byte feature header (data
/// length @0..4, reserved @4..6, current profile @6..8), then the feature
/// descriptor (feature code @8..10, version/current @10, additional length
/// @11, feature data from @12).
fn feature_response(code: u16, descriptor: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 8 + descriptor.len().max(4)];
    let total = b.len() as u32;
    b[0..4].copy_from_slice(&total.to_be_bytes());
    b[8..8 + descriptor.len()].copy_from_slice(descriptor);
    b[8..10].copy_from_slice(&code.to_be_bytes());
    b
}

/// Feature with ASCII data after the 4-byte descriptor header (0x0108, 0x010C).
fn text_feature(code: u16, data: &[u8]) -> Vec<u8> {
    let mut d = vec![0u8, 0, 0x01, data.len() as u8];
    d.extend_from_slice(data);
    feature_response(code, &d)
}

/// AACS feature 0x010D descriptor, 8 bytes after the 8-byte feature header:
/// desc[2] = flags (bit 0: AACS active), desc[4] = flags (bit 0: binding
/// nonce, bit 1: bus encryption, bit 4: read drive cert), desc[6] low nibble
/// = AGID count, desc[7] = AACS version.
fn aacs_feature(
    version: u8,
    active: bool,
    bus_encryption: bool,
    read_cert: bool,
    agid: u8,
) -> Vec<u8> {
    let mut d = vec![0u8; 8];
    if active {
        d[2] |= 0x01;
    }
    if bus_encryption {
        d[4] |= 0x02;
    }
    if read_cert {
        d[4] |= 0x10;
    }
    d[6] = agid & 0x0f;
    d[7] = version;
    feature_response(0x010D, &d)
}

fn full_fake() -> FakeScsi {
    FakeScsi::new()
        .with_feature(0x010D, aacs_feature(2, true, true, true, 4))
        .with_feature(0x010C, text_feature(0x010C, b"20190101"))
        .with_feature(0x0108, text_feature(0x0108, b"ABCD1234"))
}

#[test]
fn reads_inquiry_strings_current_profile_and_all_features() {
    let fake = full_fake();
    let profile = read_profile(&fake).expect("profile");

    assert_eq!(profile.vendor, "ASUS");
    assert_eq!(profile.product, "BW-16D1HT");
    assert_eq!(profile.revision, "3.10");
    assert_eq!(profile.firmware_date.as_deref(), Some("2019-01-01"));
    assert_eq!(profile.serial.as_deref(), Some("ABCD1234"));
    assert_eq!(profile.aacs_version, Some(2));
    assert_eq!(profile.aacs_active, Some(true));
    assert_eq!(profile.bus_encryption_support, Some(true));
    assert_eq!(profile.read_drive_cert, Some(true));
    assert_eq!(profile.agid_count, Some(4));
    assert_eq!(profile.current_profile, Some(0x0040));
}

#[test]
fn aacs_offsets_match_the_expected_layout() {
    let resp = aacs_feature(2, true, true, true, 4);
    // Header: data length @0..4, feature code @4..6.
    assert_eq!(&resp[8..10], &0x010Du16.to_be_bytes());
    // Descriptor starts at byte 8.
    assert_eq!(resp[2 + 8] & 0x01, 1, "AACS active");
    assert_eq!(resp[4 + 8] & 0x01, 0, "binding nonce (unused)");
    assert_eq!(resp[4 + 8] & 0x02, 2, "bus encryption support");
    assert_eq!(resp[4 + 8] & 0x10, 0x10, "read drive cert");
    assert_eq!(resp[6 + 8] & 0x0f, 4, "AGID count");
    assert_eq!(resp[7 + 8], 2, "AACS version");

    let fake = FakeScsi::new().with_feature(0x010D, resp);
    let profile = read_profile(&fake).unwrap();
    assert_eq!(profile.aacs_version, Some(2));
    assert_eq!(profile.aacs_active, Some(true));
    assert_eq!(profile.bus_encryption_support, Some(true));
    assert_eq!(profile.read_drive_cert, Some(true));
    assert_eq!(profile.agid_count, Some(4));
}

#[test]
fn aacs_version_1_without_bus_encryption() {
    let fake = FakeScsi::new().with_feature(0x010D, aacs_feature(1, true, false, false, 1));
    let profile = read_profile(&fake).unwrap();
    assert_eq!(profile.aacs_version, Some(1));
    assert_eq!(profile.bus_encryption_support, Some(false));
    assert_eq!(profile.read_drive_cert, Some(false));
    assert_eq!(profile.aacs_active, Some(true));
    assert_eq!(profile.agid_count, Some(1));
}

#[test]
fn aacs_active_zero_is_some_false() {
    let fake = FakeScsi::new().with_feature(0x010D, aacs_feature(1, false, false, false, 0));
    let profile = read_profile(&fake).unwrap();
    assert_eq!(profile.aacs_active, Some(false));
    assert_eq!(profile.bus_encryption_support, Some(false));
    assert_eq!(profile.agid_count, Some(0));
}

#[test]
fn read_drive_cert_bit_is_evaluated_independently() {
    let with_cert = FakeScsi::new().with_feature(0x010D, aacs_feature(2, false, false, true, 4));
    assert_eq!(
        read_profile(&with_cert).unwrap().read_drive_cert,
        Some(true)
    );
    let without_cert =
        FakeScsi::new().with_feature(0x010D, aacs_feature(2, false, false, false, 4));
    assert_eq!(
        read_profile(&without_cert).unwrap().read_drive_cert,
        Some(false)
    );
}

#[test]
fn missing_features_leave_none_fields_without_error() {
    let mut fake = FakeScsi::new();
    fake.current_profile = None;
    let profile = read_profile(&fake).expect("profile still readable");

    assert_eq!(profile.vendor, "ASUS");
    assert_eq!(profile.firmware_date, None);
    assert_eq!(profile.serial, None);
    assert_eq!(profile.aacs_version, None);
    assert_eq!(profile.aacs_active, None);
    assert_eq!(profile.bus_encryption_support, None);
    assert_eq!(profile.read_drive_cert, None);
    assert_eq!(profile.agid_count, None);
    assert_eq!(profile.current_profile, None);
}

#[test]
fn empty_or_unavailable_serial_and_firmware_are_none() {
    let empty_serial = FakeScsi::new().with_feature(0x0108, text_feature(0x0108, &[0u8; 8]));
    let profile = read_profile(&empty_serial).unwrap();
    assert_eq!(profile.serial, None);

    let blank_serial = FakeScsi::new().with_feature(0x0108, text_feature(0x0108, b"   "));
    assert_eq!(read_profile(&blank_serial).unwrap().serial, None);

    let empty_firmware = FakeScsi::new().with_feature(0x010C, text_feature(0x010C, b""));
    assert_eq!(read_profile(&empty_firmware).unwrap().firmware_date, None);
}

#[test]
fn all_cdbs_are_read_only_inquiry_or_get_configuration() {
    let fake = full_fake();
    let _ = read_profile(&fake).unwrap();
    let calls = fake.calls();
    assert!(!calls.is_empty());

    for call in &calls {
        assert_eq!(call.dir, ScsiDirection::In, "{call:?}");
        let opcode = call.cdb[0];
        assert!(
            opcode == 0x12 || opcode == 0x46,
            "unexpected opcode {opcode:#04x}: {call:?}"
        );
    }

    let inquiry: Vec<_> = calls.iter().filter(|c| c.cdb[0] == 0x12).collect();
    assert_eq!(inquiry.len(), 1);
    assert_eq!(inquiry[0].buffer_len, 36);
    assert_eq!(inquiry[0].cdb.len(), 6);
    assert_eq!(inquiry[0].cdb[1] & 0x01, 0, "EVPD=0");
    assert_eq!(
        u16::from_be_bytes([inquiry[0].cdb[3], inquiry[0].cdb[4]]),
        36
    );

    let config: Vec<_> = calls.iter().filter(|c| c.cdb[0] == 0x46).collect();
    assert!(!config.is_empty());
    for call in &config {
        assert!(call.buffer_len >= 8, "{call:?}");
        assert_eq!(call.cdb.len(), 10);
    }

    assert!(
        config.iter().any(|c| c.cdb[1] & 0x03 == 0),
        "current profile"
    );
    let feature_codes: Vec<u16> = config
        .iter()
        .filter(|c| c.cdb[1] & 0x03 == 2)
        .map(|c| u16::from_be_bytes([c.cdb[2], c.cdb[3]]))
        .collect();
    assert!(feature_codes.contains(&0x010D));
    assert!(feature_codes.contains(&0x010C));
    assert!(feature_codes.contains(&0x0108));
}

#[test]
fn inquiry_failure_returns_none_without_further_commands() {
    let mut fake = full_fake();
    fake.inquiry = None;
    assert!(read_profile(&fake).is_none());
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].cdb[0], 0x12);
}

#[test]
fn profile_serializes_camel_case() {
    let profile = read_profile(&full_fake()).unwrap();
    let json = serde_json::to_string(&profile).unwrap();
    assert!(json.contains("\"firmwareDate\""), "{json}");
    assert!(json.contains("\"busEncryptionSupport\""), "{json}");
    assert!(json.contains("\"readDriveCert\""), "{json}");
    assert!(json.contains("\"agidCount\""), "{json}");
    assert!(json.contains("\"currentProfile\""), "{json}");
    let _: DriveProfile = profile;
}

#[cfg(not(windows))]
#[test]
fn system_profile_is_none_off_windows() {
    assert!(plattenbau_core::drive_profile::system_profile("E:").is_none());
}
