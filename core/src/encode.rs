//! Compressed output: H.265/H.264 in MKV/MP4 with quality levels, hardware encoders
//! (detected by a probe encode), deinterlacing and MP4 subtitle rules.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::export::{
    ExportError, ExportJob, ProgressSink, base_args, input_with_range, stream_args,
};
use crate::process::{CancelToken, CommandSpec, ProcessRunner};
use crate::source::Title;
use crate::tracks::TrackSelection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Codec {
    H265,
    H264,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Container {
    Mkv,
    Mp4,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Container::Mkv => "mkv",
            Container::Mp4 => "mp4",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    High,
    Medium,
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HwEncoder {
    Nvenc,
    Qsv,
    Amf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncoderChoice {
    Auto,
    Cpu,
    Nvenc,
    Qsv,
    Amf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Deinterlace {
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputProfile {
    pub codec: Codec,
    pub container: Container,
    pub quality: Quality,
    pub encoder: EncoderChoice,
    pub deinterlace: Deinterlace,
    /// Burn the forced subtitle into the picture (useful for MP4).
    pub burn_forced: bool,
}

const HW_ORDER: [HwEncoder; 3] = [HwEncoder::Nvenc, HwEncoder::Qsv, HwEncoder::Amf];

pub fn encoder_name(codec: Codec, hw: Option<HwEncoder>) -> &'static str {
    match (codec, hw) {
        (Codec::H265, None) => "libx265",
        (Codec::H264, None) => "libx264",
        (Codec::H265, Some(HwEncoder::Nvenc)) => "hevc_nvenc",
        (Codec::H264, Some(HwEncoder::Nvenc)) => "h264_nvenc",
        (Codec::H265, Some(HwEncoder::Qsv)) => "hevc_qsv",
        (Codec::H264, Some(HwEncoder::Qsv)) => "h264_qsv",
        (Codec::H265, Some(HwEncoder::Amf)) => "hevc_amf",
        (Codec::H264, Some(HwEncoder::Amf)) => "h264_amf",
    }
}

/// Probe which hardware encoders really work (FFmpeg lists them regardless of hardware).
pub fn detect_hw_encoders(runner: &dyn ProcessRunner, ffmpeg: &Path) -> Vec<HwEncoder> {
    HW_ORDER
        .into_iter()
        .filter(|hw| {
            let cmd = CommandSpec::new(ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
                .arg("testsrc2=size=320x240:rate=25:duration=0.2")
                .args([
                    "-c:v",
                    encoder_name(Codec::H265, Some(*hw)),
                    "-f",
                    "null",
                    "-",
                ]);
            runner.run(&cmd).map(|o| o.success()).unwrap_or(false)
        })
        .collect()
}

/// Encoder to use; unavailable hardware falls back to the CPU encoder.
pub fn choose_encoder(choice: EncoderChoice, codec: Codec, available: &[HwEncoder]) -> String {
    let wanted = match choice {
        EncoderChoice::Cpu => None,
        EncoderChoice::Auto => HW_ORDER.into_iter().find(|h| available.contains(h)),
        EncoderChoice::Nvenc => Some(HwEncoder::Nvenc).filter(|h| available.contains(h)),
        EncoderChoice::Qsv => Some(HwEncoder::Qsv).filter(|h| available.contains(h)),
        EncoderChoice::Amf => Some(HwEncoder::Amf).filter(|h| available.contains(h)),
    };
    encoder_name(codec, wanted).to_string()
}

fn level(q: Quality, values: [u32; 3]) -> String {
    match q {
        Quality::High => values[0],
        Quality::Medium => values[1],
        Quality::Small => values[2],
    }
    .to_string()
}

fn video_params(encoder: &str, q: Quality, uhd: bool) -> Vec<String> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut a = s(&["-c:v", encoder]);
    let h264 = encoder.starts_with("h264") || encoder == "libx264";
    let hevc = encoder.contains("265") || encoder.contains("hevc");
    match encoder {
        "libx265" => {
            a.extend(s(&["-preset", "medium", "-crf"]));
            a.push(level(q, [20, 23, 26]));
            a.extend(s(&[
                "-x265-params",
                "log-level=error",
                "-pix_fmt",
                "yuv420p",
            ]));
        }
        "libx264" => {
            a.extend(s(&["-preset", "medium", "-crf"]));
            a.push(level(q, [19, 21, 24]));
            a.extend(s(&["-pix_fmt", "yuv420p"]));
        }
        e if e.ends_with("_nvenc") => {
            a.extend(s(&["-preset", "p5", "-rc", "vbr", "-b:v", "0", "-cq"]));
            a.push(level(q, if h264 { [20, 23, 27] } else { [22, 26, 30] }));
            a.extend(s(&["-pix_fmt", "yuv420p"]));
        }
        e if e.ends_with("_qsv") => {
            a.extend(s(&["-preset", "medium", "-global_quality"]));
            a.push(level(q, if h264 { [20, 23, 27] } else { [22, 26, 30] }));
            a.extend(s(&["-pix_fmt", "nv12"]));
        }
        e if e.ends_with("_amf") => {
            let v = level(q, [22, 26, 30]);
            a.extend(s(&["-quality", "balanced", "-rc", "cqp", "-qp_i"]));
            a.push(v.clone());
            a.extend(s(&["-qp_p"]));
            a.push(v);
            a.extend(s(&["-pix_fmt", "yuv420p"]));
        }
        _ => {}
    }
    if uhd && hevc {
        a.extend(s(&[
            "-profile:v",
            "main10",
            "-pix_fmt",
            "p010le",
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
        ]));
    }
    a
}

/// Warnings when a UHD title with dynamic HDR is re-encoded.
pub fn uhd_warnings(title: &Title) -> Vec<String> {
    let Some(hdr) = title.video.as_ref().and_then(|v| v.hdr) else {
        return Vec::new();
    };
    match hdr {
        crate::bluray::uhd::HdrFormat::DolbyVision => vec![
            "Dolby Vision: die dynamische Ebene überlebt nur den verlustfreien Remux sicher, eine Neukodierung kann sie verlieren.".into(),
        ],
        crate::bluray::uhd::HdrFormat::Hdr10Plus => vec![
            "HDR10+: dynamische Metadaten bleiben beim Remux erhalten, bei einer Neukodierung gehen sie verloren.".into(),
        ],
        _ => Vec::new(),
    }
}

fn is_text_sub(codec: &str) -> bool {
    matches!(
        codec,
        "subrip" | "srt" | "ass" | "ssa" | "mov_text" | "webvtt" | "text"
    )
}

fn full_selection(title: &Title) -> TrackSelection {
    TrackSelection {
        audio: title.audio.iter().map(|a| a.stream_index).collect(),
        subtitles: title.subtitles.iter().map(|s| s.stream_index).collect(),
        default_audio: title.audio.first().map(|a| a.stream_index),
        forced_subtitles: title
            .subtitles
            .iter()
            .filter(|s| s.forced)
            .map(|s| s.stream_index)
            .collect(),
    }
}

pub fn encode_command(
    ffmpeg: &Path,
    title: &Title,
    output: &Path,
    range: Option<(f64, f64)>,
    profile: &OutputProfile,
    encoder: &str,
) -> CommandSpec {
    let mut sel = title
        .tracks
        .clone()
        .unwrap_or_else(|| full_selection(title));
    let sub_codec = |i: &u32| {
        title
            .subtitles
            .iter()
            .find(|s| s.stream_index == *i)
            .map(|s| s.codec.as_str())
    };

    // Forced subtitle to burn in (bitmap or text), removed from the stream list.
    let burn = profile
        .burn_forced
        .then(|| {
            sel.forced_subtitles.first().copied().or_else(|| {
                title
                    .subtitles
                    .iter()
                    .find(|s| s.forced)
                    .map(|s| s.stream_index)
            })
        })
        .flatten();
    if let Some(b) = burn {
        sel.subtitles.retain(|i| *i != b);
        sel.forced_subtitles.retain(|i| *i != b);
    }
    if profile.container == Container::Mp4 {
        // MP4 cannot hold DVD bitmap subtitles; text subtitles become mov_text.
        sel.subtitles
            .retain(|i| sub_codec(i).is_some_and(is_text_sub));
        sel.forced_subtitles.retain(|i| sel.subtitles.contains(i));
    }

    let deint = match profile.deinterlace {
        Deinterlace::On => true,
        Deinterlace::Off => false,
        Deinterlace::Auto => title
            .video
            .as_ref()
            .and_then(|v| v.interlaced)
            .unwrap_or(false),
    };
    let mut filters: Vec<&str> = Vec::new();
    if deint {
        filters.push("bwdif=mode=send_frame:parity=auto:deint=all");
    }

    let mut adjusted = title.clone();
    adjusted.tracks = Some(sel);
    let mut maps = stream_args(&adjusted);

    let chapters = crate::export::chapter_input(title, range, output);
    let mut c = CommandSpec::new(ffmpeg)
        .args(base_args())
        .merge(input_with_range(title, range, ffmpeg, chapters.as_deref()));
    if let Some(b) = burn {
        let chain = if filters.is_empty() {
            String::new()
        } else {
            format!(",{}", filters.join(","))
        };
        c = c.args([
            "-filter_complex".to_string(),
            format!("[0:v:0][0:{b}]overlay{chain}[v]"),
        ]);
        if let Some(pos) = maps.iter().position(|m| m == "0:v:0") {
            maps[pos] = "[v]".into();
        }
    } else if !filters.is_empty() {
        c = c.args(["-vf".to_string(), filters.join(",")]);
    }
    c = c
        .args(maps)
        .args([
            "-map_chapters",
            crate::export::chapter_source(chapters.as_deref()),
        ])
        .args(video_params(
            encoder,
            profile.quality,
            title
                .video
                .as_ref()
                .is_some_and(|v| v.width >= 3840 && v.height >= 2160),
        ));
    match profile.container {
        Container::Mkv => c.args(["-c:a", "copy", "-c:s", "copy", "-f", "matroska"]),
        Container::Mp4 => {
            c = c.args(["-c:a", "aac"]);
            let audio = adjusted
                .tracks
                .as_ref()
                .map(|t| t.audio.clone())
                .unwrap_or_default();
            for (n, i) in audio.iter().enumerate() {
                let ch = title
                    .audio
                    .iter()
                    .find(|a| a.stream_index == *i)
                    .map(|a| a.channels)
                    .unwrap_or(2);
                c = c.args([
                    format!("-b:a:{n}"),
                    if ch > 2 {
                        "384k".into()
                    } else {
                        "192k".to_string()
                    },
                ]);
            }
            c.args(["-c:s", "mov_text", "-movflags", "+faststart", "-f", "mp4"])
        }
    }
    .arg(output.as_os_str())
}

/// Approximate output size in MB; `None` = lossless remux of a DVD title.
pub fn estimate_size_mb(title: &Title, profile: Option<&OutputProfile>) -> f64 {
    let audio_streams = title
        .tracks
        .as_ref()
        .map(|t| t.audio.len())
        .unwrap_or(title.audio.len())
        .max(1) as f64;
    let mbps = match profile {
        None => {
            // UHD is 15–30x a DVD bitrate; 2.2x safety matches the docs.
            let base = if title
                .video
                .as_ref()
                .is_some_and(|v| v.width >= 3840 && v.height >= 2160)
            {
                32.0 * 2.2
            } else {
                6.0
            };
            base + 0.448 * audio_streams
        }
        Some(p) => {
            let video = match (p.codec, p.quality) {
                (Codec::H265, Quality::High) => 1.6,
                (Codec::H265, Quality::Medium) => 1.0,
                (Codec::H265, Quality::Small) => 0.6,
                (Codec::H264, Quality::High) => 2.4,
                (Codec::H264, Quality::Medium) => 1.5,
                (Codec::H264, Quality::Small) => 0.9,
            };
            let audio = match p.container {
                Container::Mkv => 0.448,
                Container::Mp4 => 0.192,
            } * audio_streams;
            video + audio
        }
    };
    title.duration_secs * mbps / 8.0
}

/// Encode one job with the given profile and concrete encoder name.
pub fn run_encode(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    profile: &OutputProfile,
    encoder: &str,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    encode_with(
        runner,
        ffmpeg,
        job,
        profile,
        encoder,
        on_progress,
        cancel,
        crate::export::runner_for(&job.title),
    )
}

/// [`run_encode`] from a work file the disc was read into: its length is
/// checked against the title (a work file of 0.6.7 may hold only seconds).
pub fn run_encode_whole_title(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    profile: &OutputProfile,
    encoder: &str,
    on_progress: ProgressSink,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    encode_with(
        runner,
        ffmpeg,
        job,
        profile,
        encoder,
        on_progress,
        cancel,
        crate::export::run_ffmpeg_whole_title,
    )
}

#[allow(clippy::too_many_arguments)]
fn encode_with(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    profile: &OutputProfile,
    encoder: &str,
    on_progress: ProgressSink,
    cancel: CancelToken,
    run: crate::export::FfmpegRun,
) -> Result<(), ExportError> {
    let cmd = encode_command(ffmpeg, &job.title, &job.output, job.range, profile, encoder);
    crate::export::with_chapter_file(job, || {
        run(
            runner,
            &cmd,
            &job.output,
            job.duration_secs(),
            on_progress,
            cancel,
        )
    })
}

impl Default for OutputProfile {
    /// Recommended: H.265 in MKV, high quality, automatic encoder.
    fn default() -> Self {
        Self {
            codec: Codec::H265,
            container: Container::Mkv,
            quality: Quality::High,
            encoder: EncoderChoice::Auto,
            deinterlace: Deinterlace::Auto,
            burn_forced: false,
        }
    }
}
