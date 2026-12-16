//! Minimal read-only parser for `BDMV/PLAYLIST/*.mpls`.
//!
//! Only the main path is evaluated: clip ids, times, angles and the primary
//! streams of the STN table. Sub-paths are only read as headers (type 8 flags
//! 3D titles); secondary streams and extension data are skipped. The format is public; the layout follows libbluray
//! (`mpls_parse.c`, LGPL):
//!
//! ```text
//! header        "MPLS" + version, PlayList / PlayListMark / ExtensionData offsets
//! PlayList      u32 length, u16 reserved, u16 playitems, u16 subpaths, playitems
//! PlayItem      u16 length, clip (5), codec (4), flags (u16), STC id, IN, OUT,
//!               UO mask (8), random access, still mode, still time (u16),
//!               [angle count, angle flags, (clip, codec, STC id) per extra angle],
//!               STN table
//! STN table     u16 length, u16 reserved, 7 stream counts, 5 reserved, streams
//! stream        u8 length + stream_entry, u8 length + stream_attributes
//! PlayListMark  u32 length, u16 count, 14 bytes per mark
//! ```
//!
//! Times are 45,000 ticks per second. Stream data read here is provisional and
//! gets replaced by the ffprobe result once a title is really opened.

use serde::Serialize;

/// Ticks per second of all MPLS time stamps.
pub const TICKS_PER_SEC: f64 = 45_000.0;
pub const MAX_PLAYITEMS: usize = 1000;
pub const MAX_STREAMS: usize = 100;

/// 0100 = early discs, 0200 = Blu-ray, 0300 = UHD; same layout for what is read here.
const VERSIONS: [&[u8; 4]; 3] = [b"0100", b"0200", b"0300"];
/// Signature, version and the three section offsets.
const HEADER_LEN: usize = 20;
/// Fixed part of one PlayListMark entry.
const MARK_LEN: usize = 14;
/// Each extra angle: clip (5), codec (4), STC id (1).
const ANGLE_LEN: usize = 10;
/// Mark type of a chapter entry (2 = link point).
const MARK_ENTRY: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MplsError {
    Signature,
    Version,
    Empty,
    Limits,
    Truncated,
    Invalid(String),
}

impl std::fmt::Display for MplsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Signature => write!(f, "keine MPLS-Kennung"),
            Self::Version => write!(f, "unbekannte MPLS-Version"),
            Self::Empty => write!(f, "keine PlayItems"),
            Self::Limits => write!(f, "Obergrenze überschritten"),
            Self::Truncated => write!(f, "Datei ist abgeschnitten"),
            Self::Invalid(s) => write!(f, "ungültig: {s}"),
        }
    }
}

impl std::error::Error for MplsError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    Graphics,
    Other(u8),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamEntry {
    pub kind: StreamKind,
    pub pid: u16,
    /// ISO 639-2/B, `und` if unknown.
    pub lang: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayItem {
    pub clip_id: String,
    pub codec: String,
    pub in_secs: f64,
    pub out_secs: f64,
    pub in_ticks: u32,
    pub out_ticks: u32,
    /// 1 = singe angle.
    pub angles: u8,
    pub streams: Vec<StreamEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub kind: u8,
    /// Seconds from the start of the playlist.
    pub secs: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mpls {
    pub playitems: Vec<PlayItem>,
    pub marks: Vec<Mark>,
    /// Sub-path headers; empty when the playlist has none or the table is
    /// damaged (the playlist itself stays usable).
    pub sub_paths: Vec<SubPath>,
}

/// Upper bound for sub-path headers (3D discs have 1–3).
const MAX_SUB_PATHS: usize = 32;

/// Type 8 = “SS Video”: the sub-path points at the second view of a 3D title
/// (libbluray `mpls_sub_path_ss_video`).
pub const SUB_PATH_SS_VIDEO: u8 = 8;

/// Header facts of one sub-path; its sub-playitems are skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubPath {
    pub kind: u8,
    /// Bit 0 of the 16-bit flags field at offset 6.
    pub is_repeat: bool,
    pub sub_play_item_count: u8,
}

impl Mpls {
    /// Sum of all playitem lengths (guards against negative ranges).
    pub fn duration_secs(&self) -> f64 {
        self.playitems.iter().map(item_secs).sum()
    }

    /// True when a sub-path of type 8 marks a second (dependent) view.
    pub fn is_3d(&self) -> bool {
        self.sub_paths.iter().any(|s| s.kind == SUB_PATH_SS_VIDEO)
    }

    /// Chapter starts (mark type 1) in ascending order, in seconds.
    pub fn chapter_secs(&self) -> impl Iterator<Item = f64> + '_ {
        self.marks
            .iter()
            .filter(|m| m.kind == MARK_ENTRY)
            .map(|m| m.secs)
    }
}

fn item_secs(p: &PlayItem) -> f64 {
    (p.out_secs - p.in_secs).max(0.0)
}

struct Cur<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cur<'a> {
    fn new(b: &'a [u8], p: usize) -> Result<Self, MplsError> {
        if p > b.len() {
            return Err(MplsError::Truncated);
        }
        Ok(Self { b, p })
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], MplsError> {
        let end = self.p.checked_add(n).ok_or(MplsError::Truncated)?;
        let s = self.b.get(self.p..end).ok_or(MplsError::Truncated)?;
        self.p = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, MplsError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, MplsError> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }

    fn u32(&mut self) -> Result<u32, MplsError> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn skip(&mut self, n: usize) -> Result<(), MplsError> {
        self.take(n).map(|_| ())
    }

    fn remaining(&self) -> usize {
        self.b.len() - self.p
    }
}

/// Kind of a stream from the coding type of its attribute block.
fn stream_kind(coding: u8) -> StreamKind {
    match coding {
        // MPEG-1/2, AVC, MVC, HEVC, VC-1
        0x01 | 0x02 | 0x1B | 0x20 | 0x24 | 0xEA => StreamKind::Video,
        // MPEG audio, LPCM, AC-3, DTS, TrueHD, E-AC-3, DTS-HD, secondary audio
        0x03 | 0x04 | 0x80..=0x86 | 0xA1 | 0xA2 => StreamKind::Audio,
        // Presentation graphics and text subtitles
        0x90 | 0x92 => StreamKind::Subtitle,
        // Interactive graphics (menus)
        0x91 => StreamKind::Graphics,
        other => StreamKind::Other(other),
    }
}

/// Normalize three language bytes; anything else is `und`.
fn lang_of(raw: Option<&[u8]>) -> String {
    if let Some(raw) = raw
        && raw.len() == 3
        && raw.iter().all(u8::is_ascii_alphabetic)
    {
        return raw.iter().map(|b| b.to_ascii_lowercase() as char).collect();
    }
    "und".into()
}

/// One stream: `stream_entry` (PID) followed by `stream_attributes` (coding
/// type and language), each with its own length byte.
fn parse_stream(cur: &mut Cur) -> Result<StreamEntry, MplsError> {
    let entry_len = cur.u8()? as usize;
    let entry = cur.take(entry_len)?;
    // The PID closes the address part: after the type byte (type 1), after
    // sub-path and sub-clip id (type 2) or after the sub-path id (types 3, 4).
    let pid_at = match entry.first() {
        Some(1) => 1,
        Some(2) => 3,
        Some(3 | 4) => 2,
        _ => return Err(MplsError::Invalid("unbekannter Stream-Typ".into())),
    };
    let pid = entry
        .get(pid_at..pid_at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or(MplsError::Truncated)?;

    let attr_len = cur.u8()? as usize;
    let attr = cur.take(attr_len)?;
    let coding = *attr.first().ok_or(MplsError::Truncated)?;
    let kind = stream_kind(coding);
    let lang = match (&kind, coding) {
        // Audio: format/rate byte first. Text subtitles: character code first.
        (StreamKind::Audio, _) | (_, 0x92) => lang_of(attr.get(2..5)),
        (StreamKind::Subtitle | StreamKind::Graphics, _) => lang_of(attr.get(1..4)),
        _ => "und".into(),
    };
    Ok(StreamEntry { kind, pid, lang })
}

/// Primary streams of one STN table, in table order: video, audio,
/// subtitles (PG including picture-in-picture PG), menus (IG). Secondary
/// audio and video follow in the file and are not read.
///
/// The list is provisional, so a damaged table yields what was read up to
/// the damage instead of an error.
fn parse_streams(stn: &[u8]) -> Vec<StreamEntry> {
    let mut streams = Vec::new();
    let Ok(mut cur) = Cur::new(stn, 0) else {
        return streams;
    };
    // 2 reserved bytes, 7 counts, 5 reserved bytes.
    let Ok(head) = cur.take(14) else {
        return streams;
    };
    let (video, audio, pg, ig, pip_pg) = (head[2], head[3], head[4], head[5], head[8]);
    let total = [video, audio, pg, pip_pg, ig]
        .iter()
        .map(|c| *c as usize)
        .sum::<usize>()
        .min(MAX_STREAMS);
    for _ in 0..total {
        match parse_stream(&mut cur) {
            Ok(s) => streams.push(s),
            Err(_) => break,
        }
    }
    streams
}

fn parse_playitem(cur: &mut Cur) -> Result<PlayItem, MplsError> {
    let len = cur.u16()? as usize;
    let body = cur.take(len)?;
    let mut c = Cur::new(body, 0)?;
    let clip = String::from_utf8_lossy(c.take(5)?).into_owned();
    let codec = String::from_utf8_lossy(c.take(4)?).into_owned();
    // 11 reserved bits, is_multi_angle, 4 bits connection_condition.
    let multi_angle = c.u16()? & 0x10 != 0;
    c.skip(1)?; // STC id
    let in_ticks = c.u32()?;
    let out_ticks = c.u32()?;
    c.skip(8 + 1 + 1 + 2)?; // UO mask, random access, still mode, still time
    let angles = if multi_angle {
        let n = c.u8()?.max(1);
        c.skip(1)?; // is_different_audios, is_seamless_angle_change
        c.skip((n as usize - 1) * ANGLE_LEN)?;
        n
    } else {
        1
    };
    // The STN table has its own length; a playitem without one has no streams.
    let streams = if c.remaining() >= 2 {
        let stn_len = c.u16()? as usize;
        let stn = &body[c.p..body.len().min(c.p + stn_len)];
        parse_streams(stn)
    } else {
        Vec::new()
    };
    Ok(PlayItem {
        clip_id: clip,
        codec,
        in_secs: f64::from(in_ticks) / TICKS_PER_SEC,
        out_secs: f64::from(out_ticks) / TICKS_PER_SEC,
        in_ticks,
        out_ticks,
        angles,
        streams,
    })
}

/// Marks carry a time stamp on the clip of their playitem. Turn it into
/// seconds from the start of the playlist: the lengths of all playitems
/// before it plus the distance from that playitem's IN time.
fn parse_marks(b: &[u8], at: u32, playitems: &[PlayItem]) -> Result<Vec<Mark>, MplsError> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let mut cur = Cur::new(b, at as usize)?;
    let len = cur.u32()? as usize;
    let block = cur.take(len)?;
    let mut inner = Cur::new(block, 0)?;
    let count = inner.u16()? as usize;
    if count > MAX_PLAYITEMS {
        return Err(MplsError::Limits);
    }
    let mut marks = Vec::with_capacity(count);
    for _ in 0..count {
        let entry = inner.take(MARK_LEN)?;
        let kind = entry[1];
        let item = u16::from_be_bytes([entry[2], entry[3]]) as usize;
        let ticks = u32::from_be_bytes([entry[4], entry[5], entry[6], entry[7]]);
        // A mark that points outside the playlist cannot be placed.
        let Some(target) = playitems.get(item) else {
            continue;
        };
        let before: f64 = playitems[..item].iter().map(item_secs).sum();
        let within = (f64::from(ticks) - f64::from(target.in_ticks)) / TICKS_PER_SEC;
        marks.push(Mark {
            kind,
            secs: before + within.clamp(0.0, item_secs(target)),
        });
    }
    marks.sort_by(|a, b| a.secs.total_cmp(&b.secs));
    Ok(marks)
}

/// Parse a playlist. Every length is bounds-checked; nothing panics.
pub fn parse_mpls(bytes: &[u8]) -> Result<Mpls, MplsError> {
    if bytes.len() < 8 || &bytes[0..4] != b"MPLS" {
        return Err(MplsError::Signature);
    }
    if !VERSIONS.iter().any(|v| bytes[4..8] == v[..]) {
        return Err(MplsError::Version);
    }
    if bytes.len() < HEADER_LEN {
        return Err(MplsError::Truncated);
    }
    let playlist_start = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let mark_start = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);

    let mut cur = Cur::new(bytes, playlist_start as usize)?;
    let len = cur.u32()? as usize;
    let block = cur.take(len)?;
    let mut c = Cur::new(block, 0)?;
    c.skip(2)?; // reserved
    let count = c.u16()? as usize;
    let sub_count = c.u16()? as usize; // sub-path table size (headers only)
    if count == 0 {
        return Err(MplsError::Empty);
    }
    if count > MAX_PLAYITEMS {
        return Err(MplsError::Limits);
    }
    let mut playitems = Vec::with_capacity(count);
    for _ in 0..count {
        playitems.push(parse_playitem(&mut c)?);
    }
    let sub_paths = parse_sub_paths(&mut c, sub_count.min(MAX_SUB_PATHS));
    let marks = parse_marks(bytes, mark_start, &playitems)?;
    Ok(Mpls {
        playitems,
        marks,
        sub_paths,
    })
}

/// Sub-path table after the playitems: per sub-path
/// `u32 len` (bytes after the length field, as libbluray `_parse_subpath`),
/// `u8 reserved`, `u8 type`,
/// `u16 flags`, `u8 reserved`, `u8 sub_play_item_count`, sub-playitems.
/// Lenient on purpose: a broken table only loses `sub_paths`.
fn parse_sub_paths(c: &mut Cur, count: usize) -> Vec<SubPath> {
    let mut out = Vec::new();
    for _ in 0..count {
        let Ok(head) = c.take(10) else {
            break;
        };
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let path = SubPath {
            kind: head[5],
            is_repeat: head[7] & 0x01 != 0,
            sub_play_item_count: head[9],
        };
        // 6 header bytes after the length field are already read.
        if len < 6 || c.skip(len - 6).is_err() {
            out.push(path);
            break;
        }
        out.push(path);
    }
    out
}
