//! Minimal read-only parser for `BDMV/PLAYLIST/*.mpls`.
//!
//! Only the main path is evaluated: clip ids, times, angles and the STN stream
//! table. Sub-paths and extension data are skipped. The format is public;
//! libbluray (`mpls_parse.c`, LGPL) documents the layout.
//!
//! Times are 45,000 ticks per second. Stream data read here is provisional and
//! gets replaced by the ffprobe result once a title is really opened.

use serde::Serialize;

/// Ticks per second of all MPLS time stamps.
pub const TICKS_PER_SEC: f64 = 45_000.0;
pub const MAX_PLAYITEMS: usize = 1000;
pub const MAX_STREAMS: usize = 100;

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
    pub secs: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mpls {
    pub playitems: Vec<PlayItem>,
    pub marks: Vec<Mark>,
}

impl Mpls {
    /// Sum of all playitem lengths (guards against negative ranges).
    pub fn duration_secs(&self) -> f64 {
        self.playitems
            .iter()
            .map(|p| (p.out_secs - p.in_secs).max(0.0))
            .sum()
    }

    /// Chapter starts (mark type 1) in ascending order, in seconds.
    pub fn chapter_secs(&self) -> impl Iterator<Item = f64> + '_ {
        self.marks.iter().filter(|m| m.kind == 1).map(|m| m.secs)
    }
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

    fn secs(&mut self) -> Result<f64, MplsError> {
        Ok(f64::from(self.u32()?) / TICKS_PER_SEC)
    }
}

fn stream_kind(t: u8) -> StreamKind {
    match t {
        0x01..=0x02 | 0x1B | 0xEA => StreamKind::Video,
        0x80..=0x8A => StreamKind::Audio,
        0x90 | 0x92 => StreamKind::Subtitle,
        0x91 => StreamKind::Graphics,
        other => StreamKind::Other(other),
    }
}

/// Normalize the 3 language bytes of a stream coding entry.
fn lang_of(kind: &StreamKind, coding: &[u8]) -> String {
    if !matches!(
        kind,
        StreamKind::Audio | StreamKind::Subtitle | StreamKind::Graphics
    ) {
        return "und".into();
    }
    let raw = coding.get(1..4).unwrap_or_default();
    if raw.len() == 3 && raw.iter().all(|b| b.is_ascii_alphabetic() || *b == b' ') {
        let s: String = raw
            .iter()
            .map(|b| b.to_ascii_lowercase() as char)
            .filter(|c| *c != ' ')
            .collect();
        if s.len() == 3 {
            return s;
        }
    }
    "und".into()
}

fn parse_streams(cur: &mut Cur) -> Result<Vec<StreamEntry>, MplsError> {
    let block_len = cur.u16()? as usize;
    let block = cur.take(block_len)?;
    let mut inner = Cur::new(block, 0)?;
    let counts = inner.take(6)?;
    let total: usize = counts.iter().map(|c| *c as usize).sum();
    if total > MAX_STREAMS {
        return Err(MplsError::Limits);
    }
    let mut streams = Vec::with_capacity(total);
    for _ in 0..total {
        let len = inner.u8()? as usize;
        if len < 4 {
            return Err(MplsError::Invalid("Stream-Eintrag zu kurz".into()));
        }
        let entry = inner.take(len)?;
        let kind = stream_kind(entry[0]);
        let pid = u16::from_be_bytes([entry[1], entry[2]]) & 0x7FFF;
        let coding = entry
            .get(4..4 + entry[3] as usize)
            .ok_or(MplsError::Truncated)?;
        let lang = lang_of(&kind, coding);
        streams.push(StreamEntry { kind, pid, lang });
    }
    Ok(streams)
}

fn parse_playitem(cur: &mut Cur) -> Result<PlayItem, MplsError> {
    let len = cur.u16()? as usize;
    let body = cur.take(len)?;
    let mut c = Cur::new(body, 0)?;
    let clip = String::from_utf8_lossy(c.take(5)?).into_owned();
    let codec = String::from_utf8_lossy(c.take(4)?).into_owned();
    let flags = c.u16()?;
    c.skip(1)?; // STC id
    let in_ticks = c.u32()?;
    let out_ticks = c.u32()?;
    let in_secs = in_ticks as f64 / 45_000.0;
    let out_secs = out_ticks as f64 / 45_000.0;
    c.skip(8 + 1 + 1 + 2)?; // UO mask, random access, still mode/time
    let angles = if flags & 0x10 != 0 {
        let n = c.u8()?;
        if n > 1 {
            c.skip((n as usize - 1) * 6)?;
        }
        n.max(1)
    } else {
        1
    };
    if c.p + 2 <= body.len() {
        let streams = parse_streams(&mut c)?;
        return Ok(PlayItem {
            clip_id: clip,
            codec,
            in_secs,
            out_secs,
            in_ticks,
            out_ticks,
            angles,
            streams,
        });
    }
    Ok(PlayItem {
        clip_id: clip,
        codec,
        in_secs,
        out_secs,
        in_ticks,
        out_ticks,
        angles,
        streams: Vec::new(),
    })
}

fn parse_marks(b: &[u8], at: u32) -> Result<Vec<Mark>, MplsError> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let mut cur = Cur::new(b, at as usize)?;
    let len = cur.u16()? as usize;
    let block = cur.take(len)?;
    let mut inner = Cur::new(block, 0)?;
    let count = inner.u16()? as usize;
    if count > MAX_PLAYITEMS {
        return Err(MplsError::Limits);
    }
    let mut marks = Vec::with_capacity(count);
    for _ in 0..count {
        inner.skip(1)?; // reserved
        let kind = inner.u8()?;
        inner.skip(2)?; // playitem reference
        let secs = inner.secs()?;
        inner.skip(2 + 4)?; // pid, duration
        marks.push(Mark { kind, secs });
    }
    marks.sort_by(|a, b| a.secs.total_cmp(&b.secs));
    Ok(marks)
}

/// Parse a playlist. Every length is bounds-checked; nothing panics.
pub fn parse_mpls(bytes: &[u8]) -> Result<Mpls, MplsError> {
    if bytes.len() < 20 || &bytes[0..4] != b"MPLS" {
        return Err(MplsError::Signature);
    }
    if &bytes[4..8] != b"0200" {
        return Err(MplsError::Version);
    }
    let playlist_start = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let mark_start = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);

    let mut cur = Cur::new(bytes, playlist_start as usize)?;
    let len = cur.u32()? as usize;
    let block = cur.take(len)?;
    let mut c = Cur::new(block, 0)?;
    c.skip(2)?; // reserved
    let count = c.u16()? as usize;
    c.skip(2)?; // sub paths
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
    let marks = parse_marks(bytes, mark_start)?;
    Ok(Mpls { playitems, marks })
}
