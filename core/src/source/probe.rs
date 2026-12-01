//! ffprobe invocation and JSON parsing.

use std::path::Path;

use serde_json::Value;

use super::{AudioTrack, Chapter, SourceError, SubtitleTrack, TitleInput, VideoInfo};
use crate::dvd::{self, CssMethod};
use crate::process::CommandSpec;

/// Parsed facts about one title or file.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeResult {
    pub duration_secs: f64,
    pub chapters: Vec<Chapter>,
    pub video: Option<VideoInfo>,
    pub audio: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
}

pub fn probe_command(ffprobe: &Path, input: &TitleInput) -> CommandSpec {
    probe_command_css(ffprobe, input, None)
}

/// Like [`probe_command`], but with an explicit libdvdcss method for CSS discs.
pub fn probe_command_css(
    ffprobe: &Path,
    input: &TitleInput,
    css: Option<CssMethod>,
) -> CommandSpec {
    let retry = css.map_or(crate::dvd::DvdRetry::Default, crate::dvd::DvdRetry::Css);
    probe_command_retry(ffprobe, input, retry)
}

/// Like [`probe_command_css`], additionally able to read fault-tolerantly.
pub fn probe_command_retry(
    ffprobe: &Path,
    input: &TitleInput,
    retry: crate::dvd::DvdRetry,
) -> CommandSpec {
    let mut command = CommandSpec::new(ffprobe).args([
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_streams",
        "-show_format",
        "-show_chapters",
    ]);
    if retry.is_fault_tolerant() {
        command = command.args(crate::dvd::FAULT_TOLERANT_ARGS);
    }
    command = command.args(input.input_args(false));
    if matches!(input, TitleInput::DvdTitle { .. }) {
        command = dvd::with_dll_path(command);
        if let Some(method) = retry.css_method() {
            command = command.envs([dvd::env_for(method)]);
        }
    }
    command
}

/// ISO 639-1/639-2T codes → ISO 639-2/B as used by Matroska; empty → `und`.
pub fn normalize_lang(lang: Option<&str>) -> String {
    let l = lang.unwrap_or("").trim().to_ascii_lowercase();
    let mapped = match l.as_str() {
        "" => "und",
        "de" | "deu" => "ger",
        "en" => "eng",
        "fr" | "fra" => "fre",
        "es" => "spa",
        "it" => "ita",
        "nl" | "nld" => "dut",
        "ja" => "jpn",
        "pl" => "pol",
        "ru" => "rus",
        "pt" => "por",
        "sv" => "swe",
        "da" => "dan",
        "fi" => "fin",
        "no" => "nor",
        "tr" => "tur",
        "cs" | "ces" => "cze",
        "hu" => "hun",
        "el" | "ell" => "gre",
        "zh" | "zho" => "chi",
        "ko" => "kor",
        other => other,
    };
    mapped.to_string()
}

fn f64_field(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

fn rate(v: &Value) -> f64 {
    let s = v.as_str().unwrap_or("0/1");
    let mut it = s.split('/');
    let n: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let d: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    if d == 0.0 { 0.0 } else { n / d }
}

fn tag(s: &Value, key: &str) -> Option<String> {
    s["tags"][key]
        .as_str()
        .map(str::to_string)
        .filter(|x| !x.is_empty())
}

fn non_unknown(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| !s.is_empty() && *s != "0:1" && *s != "N/A")
        .map(str::to_string)
}

/// `(stream index, PID)` of every stream that reports an id (`"id": "0x1100"`),
/// as transport streams do. Empty for unparsable input.
pub fn stream_pids(json: &str) -> Vec<(u32, u16)> {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    root["streams"]
        .as_array()
        .map(|streams| {
            streams
                .iter()
                .filter_map(|s| {
                    let index = s["index"].as_u64()? as u32;
                    let id = s["id"].as_str()?;
                    let hex = id.strip_prefix("0x").or_else(|| id.strip_prefix("0X"))?;
                    Some((index, u16::from_str_radix(hex, 16).ok()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_probe(json: &str) -> Result<ProbeResult, SourceError> {
    let root: Value = serde_json::from_str(json).map_err(|e| SourceError::Json(e.to_string()))?;
    let streams = root["streams"].as_array().cloned().unwrap_or_default();

    let mut video = None;
    let mut audio = Vec::new();
    let mut subtitles = Vec::new();
    for s in &streams {
        let idx = s["index"].as_u64().unwrap_or(0) as u32;
        let codec = s["codec_name"].as_str().unwrap_or("unknown").to_string();
        match s["codec_type"].as_str() {
            Some("video") if video.is_none() => {
                if s["disposition"]["attached_pic"].as_i64() == Some(1) {
                    continue;
                }
                let interlaced = match s["field_order"].as_str() {
                    Some("progressive") => Some(false),
                    Some("tt" | "bb" | "tb" | "bt") => Some(true),
                    _ => None,
                };
                let side = s["side_data_list"]
                    .as_array()
                    .map(|list| {
                        list.iter()
                            .filter_map(|d| d["side_data_type"].as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .unwrap_or_default();
                let hdr =
                    crate::bluray::uhd::hdr_of(s["color_transfer"].as_str().unwrap_or(""), &side);
                video = Some(VideoInfo {
                    codec,
                    width: s["width"].as_u64().unwrap_or(0) as u32,
                    height: s["height"].as_u64().unwrap_or(0) as u32,
                    display_aspect: non_unknown(&s["display_aspect_ratio"]),
                    sample_aspect: non_unknown(&s["sample_aspect_ratio"]),
                    fps: rate(&s["r_frame_rate"]),
                    interlaced,
                    hdr,
                });
            }
            Some("audio") => audio.push(AudioTrack {
                stream_index: idx,
                codec,
                lang: normalize_lang(tag(s, "language").as_deref()),
                channels: s["channels"].as_u64().unwrap_or(0) as u32,
                title: tag(s, "title"),
            }),
            Some("subtitle") => subtitles.push(SubtitleTrack {
                stream_index: idx,
                codec,
                lang: normalize_lang(tag(s, "language").as_deref()),
                forced: s["disposition"]["forced"].as_i64() == Some(1),
                title: tag(s, "title"),
            }),
            _ => {}
        }
    }

    let chapters = root["chapters"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .map(|c| Chapter {
                    start_secs: f64_field(&c["start_time"]).unwrap_or(0.0),
                    end_secs: f64_field(&c["end_time"]).unwrap_or(0.0),
                    title: tag(c, "title"),
                })
                .collect()
        })
        .unwrap_or_default();

    let duration_secs = f64_field(&root["format"]["duration"])
        .ok_or_else(|| SourceError::Json("Dauer fehlt".into()))?;

    Ok(ProbeResult {
        duration_secs,
        chapters,
        video,
        audio,
        subtitles,
    })
}
