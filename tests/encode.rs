mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plattenbau_core::encode::{
    Codec, Container, Deinterlace, EncoderChoice, HwEncoder, OutputProfile, Quality,
    choose_encoder, detect_hw_encoders, encode_command, encoder_name, estimate_size_mb, run_encode,
};
use plattenbau_core::export::ExportJob;
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner, SystemRunner,
};
use plattenbau_core::source::{
    AudioTrack, SubtitleTrack, Title, TitleInput, VideoInfo, analyze_source,
};

fn profile(codec: Codec, container: Container, quality: Quality) -> OutputProfile {
    OutputProfile {
        codec,
        container,
        quality,
        encoder: EncoderChoice::Cpu,
        deinterlace: Deinterlace::Auto,
        burn_forced: false,
    }
}

fn dvd_title(interlaced: bool) -> Title {
    let mut t = Title::empty(
        1,
        TitleInput::DvdTitle {
            path: PathBuf::from("E:\\"),
            title: 1,
        },
    );
    t.duration_secs = 2700.0;
    t.video = Some(VideoInfo {
        codec: "mpeg2video".into(),
        width: 720,
        height: 576,
        display_aspect: Some("16:9".into()),
        sample_aspect: Some("64:45".into()),
        fps: 25.0,
        interlaced: Some(interlaced),
        hdr: None,
    });
    t.audio = vec![AudioTrack {
        stream_index: 1,
        codec: "ac3".into(),
        lang: "ger".into(),
        channels: 6,
        title: None,
    }];
    t.subtitles = vec![
        SubtitleTrack {
            stream_index: 2,
            codec: "dvd_subtitle".into(),
            lang: "ger".into(),
            forced: true,
            title: None,
        },
        SubtitleTrack {
            stream_index: 3,
            codec: "subrip".into(),
            lang: "eng".into(),
            forced: false,
            title: None,
        },
    ];
    t
}

fn args(t: &Title, p: &OutputProfile, enc: &str) -> String {
    encode_command(Path::new("ffmpeg"), t, Path::new("out"), None, p, enc)
        .args_lossy()
        .join(" ")
}

#[test]
fn encoder_names_for_all_combinations() {
    assert_eq!(encoder_name(Codec::H265, None), "libx265");
    assert_eq!(encoder_name(Codec::H264, None), "libx264");
    assert_eq!(
        encoder_name(Codec::H265, Some(HwEncoder::Nvenc)),
        "hevc_nvenc"
    );
    assert_eq!(encoder_name(Codec::H264, Some(HwEncoder::Qsv)), "h264_qsv");
    assert_eq!(encoder_name(Codec::H265, Some(HwEncoder::Amf)), "hevc_amf");
}

#[test]
fn x265_mkv_copies_audio_and_subtitles_and_deinterlaces() {
    let a = args(
        &dvd_title(true),
        &profile(Codec::H265, Container::Mkv, Quality::High),
        "libx265",
    );
    assert!(a.contains("-c:v libx265"), "{a}");
    assert!(a.contains("-crf 20"), "{a}");
    assert!(a.contains("bwdif"), "{a}");
    assert!(a.contains("-c:a copy"), "{a}");
    assert!(a.contains("-c:s copy"), "{a}");
    assert!(a.contains("-map 0:2") && a.contains("-map 0:3"), "{a}");
    assert!(a.contains("-f matroska"), "{a}");
    assert!(a.contains("-pix_fmt yuv420p"), "{a}");
}

#[test]
fn progressive_sources_are_not_deinterlaced_in_auto_mode() {
    let a = args(
        &dvd_title(false),
        &profile(Codec::H265, Container::Mkv, Quality::Medium),
        "libx265",
    );
    assert!(!a.contains("bwdif"), "{a}");
    let mut on = profile(Codec::H265, Container::Mkv, Quality::Medium);
    on.deinterlace = Deinterlace::On;
    assert!(args(&dvd_title(false), &on, "libx265").contains("bwdif"));
}

#[test]
fn quality_levels_map_per_encoder() {
    let q = |enc: &str, codec: Codec, quality: Quality| {
        args(
            &dvd_title(false),
            &profile(codec, Container::Mkv, quality),
            enc,
        )
    };
    assert!(q("libx265", Codec::H265, Quality::Small).contains("-crf 26"));
    assert!(q("libx264", Codec::H264, Quality::High).contains("-crf 19"));
    let nv = q("hevc_nvenc", Codec::H265, Quality::Medium);
    assert!(nv.contains("-cq 26") && nv.contains("-rc vbr"), "{nv}");
    assert!(q("hevc_qsv", Codec::H265, Quality::High).contains("-global_quality 22"));
    assert!(q("h264_amf", Codec::H264, Quality::Small).contains("-qp_i 30"));
}

#[test]
fn mp4_converts_audio_drops_bitmap_subtitles_and_converts_text_subtitles() {
    let a = args(
        &dvd_title(false),
        &profile(Codec::H264, Container::Mp4, Quality::Medium),
        "libx264",
    );
    assert!(a.contains("-c:a aac"), "{a}");
    assert!(
        !a.contains("-map 0:2"),
        "dvd_subtitle cannot go into MP4: {a}"
    );
    assert!(a.contains("-map 0:3") && a.contains("-c:s mov_text"), "{a}");
    assert!(a.contains("-f mp4") && a.contains("+faststart"), "{a}");
}

#[test]
fn mp4_can_burn_in_forced_subtitles() {
    let mut p = profile(Codec::H264, Container::Mp4, Quality::Medium);
    p.burn_forced = true;
    let a = args(&dvd_title(true), &p, "libx264");
    assert!(a.contains("-filter_complex"), "{a}");
    assert!(a.contains("[0:2]overlay"), "{a}");
    assert!(a.contains("-map [v]"), "{a}");
}

struct FakeProbe {
    working: Vec<&'static str>,
    calls: Mutex<Vec<String>>,
}

impl ProcessRunner for FakeProbe {
    fn run(&self, spec: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        let a = spec.args_lossy();
        let enc = a
            .windows(2)
            .find(|w| w[0] == "-c:v")
            .map(|w| w[1].clone())
            .unwrap_or_default();
        self.calls.lock().unwrap().push(enc.clone());
        let ok = self.working.contains(&enc.as_str());
        Ok(ProcessOutput {
            exit_code: Some(if ok { 0 } else { 1 }),
            ..Default::default()
        })
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        _: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        unreachable!()
    }
}

#[test]
fn hardware_detection_uses_a_probe_encode_and_auto_prefers_nvenc() {
    let fake = FakeProbe {
        working: vec!["hevc_qsv", "h264_qsv"],
        calls: Mutex::new(vec![]),
    };
    let hw = detect_hw_encoders(&fake, Path::new("ffmpeg"));
    assert_eq!(hw, vec![HwEncoder::Qsv]);
    assert_eq!(
        choose_encoder(EncoderChoice::Auto, Codec::H265, &hw),
        "hevc_qsv"
    );
    assert_eq!(
        choose_encoder(EncoderChoice::Auto, Codec::H265, &[]),
        "libx265",
        "CPU fallback"
    );
    assert_eq!(
        choose_encoder(
            EncoderChoice::Auto,
            Codec::H264,
            &[HwEncoder::Qsv, HwEncoder::Nvenc]
        ),
        "h264_nvenc"
    );
    assert_eq!(
        choose_encoder(EncoderChoice::Nvenc, Codec::H265, &[]),
        "libx265",
        "unavailable choice falls back"
    );
}

#[test]
fn size_estimate_shrinks_with_lower_quality() {
    let t = dvd_title(true);
    let rem = estimate_size_mb(&t, None);
    let high = estimate_size_mb(
        &t,
        Some(&profile(Codec::H265, Container::Mkv, Quality::High)),
    );
    let small = estimate_size_mb(
        &t,
        Some(&profile(Codec::H265, Container::Mkv, Quality::Small)),
    );
    let h264 = estimate_size_mb(
        &t,
        Some(&profile(Codec::H264, Container::Mp4, Quality::High)),
    );
    assert!(
        rem > h264 && h264 > high && high > small,
        "{rem} {h264} {high} {small}"
    );
}

fn interlaced_anamorphic_title() -> Title {
    let src = common::generate_video(&common::VideoSpec {
        width: 720,
        height: 576,
        interlaced: true,
        anamorphic: true,
        sub_langs: vec!["ger"],
        ..Default::default()
    });
    let probe = common::ffmpeg_paths().ffprobe;
    analyze_source(
        &SystemRunner,
        &probe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0)
}

fn encode_and_probe(p: &OutputProfile, enc: &str, name: &str) -> serde_json::Value {
    let t = interlaced_anamorphic_title();
    let out = common::scratch_dir(name).join(format!("o.{}", p.container.extension()));
    let job = ExportJob {
        title: t,
        output: out.clone(),
        range: None,
    };
    run_encode(
        &SystemRunner,
        &common::ffmpeg_paths().ffmpeg,
        &job,
        p,
        enc,
        Box::new(|_| {}),
        CancelToken::new(),
    )
    .unwrap();
    common::ffprobe_json(&out)
}

fn video_stream(p: &serde_json::Value) -> serde_json::Value {
    p["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == "video")
        .unwrap()
        .clone()
}

#[test]
fn x265_mkv_from_interlaced_anamorphic_source() {
    let p = encode_and_probe(
        &profile(Codec::H265, Container::Mkv, Quality::Small),
        "libx265",
        "enc-x265",
    );
    let v = video_stream(&p);
    assert_eq!(v["codec_name"], "hevc");
    assert_eq!(v["display_aspect_ratio"], "16:9");
    assert_ne!(v["field_order"], "tt");
    assert_eq!(common::stream_langs(&p, "audio"), vec!["ger", "eng"]);
    assert_eq!(common::stream_langs(&p, "subtitle"), vec!["ger"]);
    assert!((common::duration_secs(&p) - 6.0).abs() < 0.6);
}

#[test]
fn x264_mp4_without_subtitles() {
    let p = encode_and_probe(
        &profile(Codec::H264, Container::Mp4, Quality::Small),
        "libx264",
        "enc-x264",
    );
    let v = video_stream(&p);
    assert_eq!(v["codec_name"], "h264");
    assert_eq!(v["display_aspect_ratio"], "16:9");
    assert!(
        common::stream_langs(&p, "subtitle").is_empty()
            || p["streams"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["codec_name"] != "dvd_subtitle")
    );
    let audio: Vec<_> = p["streams"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .collect();
    assert!(audio.iter().all(|a| a["codec_name"] == "aac"));
}

#[test]
fn detected_hardware_encoder_produces_a_file_when_present() {
    // Hardware-dependent: on machines without GPU encoders this only checks the fallback path.
    let hw = detect_hw_encoders(&SystemRunner, &common::ffmpeg_paths().ffmpeg);
    let enc = choose_encoder(EncoderChoice::Auto, Codec::H265, &hw);
    let p = OutputProfile {
        encoder: EncoderChoice::Auto,
        ..profile(Codec::H265, Container::Mkv, Quality::Small)
    };
    let probe = encode_and_probe(&p, &enc, "enc-hw");
    assert_eq!(video_stream(&probe)["codec_name"], "hevc", "encoder {enc}");
}
