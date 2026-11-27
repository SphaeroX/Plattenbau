//! Which audio and subtitle tracks go into the archive.

use serde::{Deserialize, Serialize};

use crate::source::{AudioTrack, Title};

/// Language filter (ISO 639-2/B codes, order = priority).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackRules {
    pub audio_langs: Vec<String>,
    pub subtitle_langs: Vec<String>,
    /// Drop audio tracks whose title says "commentary"/"Kommentar".
    pub drop_commentary: bool,
}

impl Default for TrackRules {
    fn default() -> Self {
        Self {
            audio_langs: vec!["ger".into(), "eng".into()],
            subtitle_langs: vec!["ger".into(), "eng".into()],
            drop_commentary: true,
        }
    }
}

/// Chosen streams by input stream index, in output order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackSelection {
    pub audio: Vec<u32>,
    pub subtitles: Vec<u32>,
    pub default_audio: Option<u32>,
    /// Subset of `subtitles` flagged as forced.
    pub forced_subtitles: Vec<u32>,
}

fn is_commentary(a: &AudioTrack) -> bool {
    a.title.as_deref().is_some_and(|t| {
        let t = t.to_lowercase();
        t.contains("comment") || t.contains("kommentar")
    })
}

fn rank(langs: &[String], lang: &str) -> Option<usize> {
    langs.iter().position(|l| l == lang)
}

pub fn select_tracks(title: &Title, rules: &TrackRules) -> TrackSelection {
    let candidates: Vec<&AudioTrack> = title
        .audio
        .iter()
        .filter(|a| !(rules.drop_commentary && is_commentary(a)))
        .collect();
    let mut audio: Vec<(usize, usize, u32)> = candidates
        .iter()
        .enumerate()
        .filter_map(|(pos, a)| rank(&rules.audio_langs, &a.lang).map(|r| (r, pos, a.stream_index)))
        .collect();
    audio.sort();
    let mut audio: Vec<u32> = audio.into_iter().map(|(_, _, i)| i).collect();
    if audio.is_empty() {
        audio = candidates
            .iter()
            .filter(|a| a.lang == "und")
            .map(|a| a.stream_index)
            .collect();
    }
    if audio.is_empty() {
        audio = title
            .audio
            .first()
            .map(|a| vec![a.stream_index])
            .unwrap_or_default();
    }

    let mut subs: Vec<(usize, usize, u32, bool)> = title
        .subtitles
        .iter()
        .enumerate()
        .filter_map(|(pos, s)| {
            rank(&rules.subtitle_langs, &s.lang).map(|r| (r, pos, s.stream_index, s.forced))
        })
        .collect();
    subs.sort();

    TrackSelection {
        default_audio: audio.first().copied(),
        audio,
        forced_subtitles: subs.iter().filter(|s| s.3).map(|s| s.2).collect(),
        subtitles: subs.into_iter().map(|s| s.2).collect(),
    }
}
