//! Kodi/Jellyfin `.nfo` files and artwork next to the archived videos.
//!
//! Series folder: `tvshow.nfo`, `poster.jpg`, `fanart.jpg`, `logo.png`, `banner.jpg`,
//! `clearart.png`, `seasonNN-poster.jpg`. Per episode: `<video>.nfo`, `<video>-thumb.jpg`.
//! Movie folder: `<video>.nfo`, `poster.jpg`, `fanart.jpg`, `logo.png` …

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::metadata::{
    Episode, ExternalIds, HttpClient, ImageKind, ImageRef, Movie, Season, Series,
};
use crate::process::{CommandSpec, ProcessRunner};

pub enum MetadataInput {
    Series {
        series: Series,
        season: Option<Season>,
    },
    Movie {
        movie: Movie,
    },
}

/// Which per-episode files are written next to each video. The series folder
/// files (`tvshow.nfo`, posters …) are always written: `tvshow.nfo` lets a
/// later disc of the same show find its folder again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SidecarOptions {
    /// `<video>.nfo` per episode.
    pub episode_nfo: bool,
    /// `<video>-thumb.jpg` per episode.
    pub episode_thumbs: bool,
}

impl Default for SidecarOptions {
    fn default() -> Self {
        Self {
            episode_nfo: true,
            episode_thumbs: true,
        }
    }
}

/// One archived video file and what it contains.
#[derive(Debug, Clone, PartialEq)]
pub struct ArchiveItem {
    pub video: PathBuf,
    pub season: u32,
    /// Episode numbers (empty for a movie).
    pub episodes: Vec<u32>,
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn tag(out: &mut String, indent: &str, name: &str, value: &str) {
    if !value.is_empty() {
        let _ = writeln!(out, "{indent}<{name}>{}</{name}>", xml_escape(value));
    }
}

fn ids(out: &mut String, ids: &ExternalIds) {
    let mut first = true;
    for (kind, v) in [
        ("tmdb", &ids.tmdb),
        ("imdb", &ids.imdb),
        ("tvdb", &ids.tvdb),
        ("tvmaze", &ids.tvmaze),
    ] {
        if let Some(v) = v {
            let default = if first { " default=\"true\"" } else { "" };
            first = false;
            let _ = writeln!(
                out,
                "  <uniqueid type=\"{kind}\"{default}>{}</uniqueid>",
                xml_escape(v)
            );
        }
    }
}

pub fn tvshow_nfo(s: &Series) -> String {
    let mut o = String::from(HEADER);
    o.push_str("<tvshow>\n");
    tag(&mut o, "  ", "title", &s.title);
    tag(&mut o, "  ", "originaltitle", &s.original_title);
    tag(
        &mut o,
        "  ",
        "year",
        &s.year.map(|y| y.to_string()).unwrap_or_default(),
    );
    tag(
        &mut o,
        "  ",
        "premiered",
        s.first_air_date.as_deref().unwrap_or(""),
    );
    tag(&mut o, "  ", "plot", &s.overview);
    for g in &s.genres {
        tag(&mut o, "  ", "genre", g);
    }
    tag(&mut o, "  ", "studio", s.studio.as_deref().unwrap_or(""));
    ids(&mut o, &s.ids);
    o.push_str("</tvshow>\n");
    o
}

/// One `<episodedetails>` block per episode (Kodi convention for multi-episode files).
pub fn episode_nfo(show_title: &str, episodes: &[Episode]) -> String {
    let mut o = String::from(HEADER);
    for e in episodes {
        o.push_str("<episodedetails>\n");
        tag(&mut o, "  ", "title", &e.title);
        tag(&mut o, "  ", "showtitle", show_title);
        tag(&mut o, "  ", "season", &e.season.to_string());
        tag(&mut o, "  ", "episode", &e.number.to_string());
        tag(&mut o, "  ", "plot", &e.overview);
        tag(&mut o, "  ", "aired", e.air_date.as_deref().unwrap_or(""));
        tag(
            &mut o,
            "  ",
            "runtime",
            &e.runtime_mins.map(|r| r.to_string()).unwrap_or_default(),
        );
        o.push_str("</episodedetails>\n");
    }
    o
}

pub fn movie_nfo(m: &Movie) -> String {
    let mut o = String::from(HEADER);
    o.push_str("<movie>\n");
    tag(&mut o, "  ", "title", &m.title);
    tag(&mut o, "  ", "originaltitle", &m.original_title);
    tag(
        &mut o,
        "  ",
        "year",
        &m.year.map(|y| y.to_string()).unwrap_or_default(),
    );
    tag(
        &mut o,
        "  ",
        "premiered",
        m.release_date.as_deref().unwrap_or(""),
    );
    tag(&mut o, "  ", "plot", &m.overview);
    tag(
        &mut o,
        "  ",
        "runtime",
        &m.runtime_mins.map(|r| r.to_string()).unwrap_or_default(),
    );
    for g in &m.genres {
        tag(&mut o, "  ", "genre", g);
    }
    tag(&mut o, "  ", "studio", m.studio.as_deref().unwrap_or(""));
    ids(&mut o, &m.ids);
    o.push_str("</movie>\n");
    o
}

fn sibling(video: &Path, suffix: &str) -> PathBuf {
    let stem = video
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    video.with_file_name(format!("{stem}{suffix}"))
}

fn ext_of(url: &str, default: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    match path.rsplit_once('.') {
        Some((_, e)) if e.len() <= 4 && e.chars().all(|c| c.is_ascii_alphanumeric()) => {
            e.to_lowercase()
        }
        _ => default.to_string(),
    }
}

/// Download `image` to `target` unless the file already exists.
fn fetch(http: &HttpClient, image: &ImageRef, target: &Path, warnings: &mut Vec<String>) -> bool {
    if target.is_file() {
        return true;
    }
    match http.get_bytes(&image.url) {
        Ok(bytes) => match std::fs::write(target, bytes) {
            Ok(()) => true,
            Err(e) => {
                warnings.push(format!("{}: {e}", target.display()));
                false
            }
        },
        Err(e) => {
            warnings.push(format!("Bild {} nicht geladen: {e}", image.url));
            false
        }
    }
}

fn write_text(path: &Path, text: &str, warnings: &mut Vec<String>) {
    if let Err(e) = std::fs::write(path, text) {
        warnings.push(format!("{}: {e}", path.display()));
    }
}

/// Grab a representative frame as JPEG (fallback when no episode still exists).
fn grab_thumb(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    video: &Path,
    target: &Path,
) -> Result<(), String> {
    let cmd = CommandSpec::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(video.as_os_str())
        .args([
            "-vf",
            "bwdif=deint=interlaced,thumbnail,scale=640:-2",
            "-frames:v",
            "1",
            "-q:v",
            "3",
        ])
        .arg(target.as_os_str());
    let out = runner.run(&cmd).map_err(|e| e.to_string())?;
    if out.success() && target.is_file() {
        Ok(())
    } else {
        Err(out.stderr.trim().to_string())
    }
}

fn folder_art(
    http: &HttpClient,
    dir: &Path,
    poster: &Option<ImageRef>,
    fanart: &Option<ImageRef>,
    extra: &[ImageRef],
    w: &mut Vec<String>,
) {
    if let Some(p) = poster {
        fetch(
            http,
            p,
            &dir.join(format!("poster.{}", ext_of(&p.url, "jpg"))),
            w,
        );
    }
    if let Some(f) = fanart {
        fetch(
            http,
            f,
            &dir.join(format!("fanart.{}", ext_of(&f.url, "jpg"))),
            w,
        );
    }
    for (kind, name, default) in [
        (ImageKind::Logo, "logo", "png"),
        (ImageKind::Banner, "banner", "jpg"),
        (ImageKind::ClearArt, "clearart", "png"),
    ] {
        if let Some(i) = extra.iter().find(|i| i.kind == kind) {
            fetch(
                http,
                i,
                &dir.join(format!("{name}.{}", ext_of(&i.url, default))),
                w,
            );
        }
    }
}

/// Write NFO files and artwork for the archived `items`. Never fails; problems are returned as warnings.
pub fn write_archive_metadata(
    http: &HttpClient,
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    input: &MetadataInput,
    items: &[ArchiveItem],
) -> Vec<String> {
    write_archive_metadata_with(
        http,
        runner,
        ffmpeg,
        input,
        items,
        &SidecarOptions::default(),
    )
}

/// Like [`write_archive_metadata`], leaving out the per-episode files `opts` switches off.
pub fn write_archive_metadata_with(
    http: &HttpClient,
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    input: &MetadataInput,
    items: &[ArchiveItem],
    opts: &SidecarOptions,
) -> Vec<String> {
    let mut w = Vec::new();
    match input {
        MetadataInput::Series { series, season } => {
            // Series folder = parent of "Season XX".
            let Some(show_dir) = items
                .first()
                .and_then(|i| i.video.parent())
                .and_then(Path::parent)
            else {
                return w;
            };
            write_text(&show_dir.join("tvshow.nfo"), &tvshow_nfo(series), &mut w);
            folder_art(
                http,
                show_dir,
                &series.poster,
                &series.fanart,
                &series.extra_images,
                &mut w,
            );
            if let Some(s) = season
                && let Some(p) = &s.poster
            {
                let name = if s.number == 0 {
                    "season-specials-poster".to_string()
                } else {
                    format!("season{:02}-poster", s.number)
                };
                fetch(
                    http,
                    p,
                    &show_dir.join(format!("{name}.{}", ext_of(&p.url, "jpg"))),
                    &mut w,
                );
            }
            for item in items {
                let eps: Vec<Episode> = item
                    .episodes
                    .iter()
                    .map(|n| {
                        season
                            .as_ref()
                            .and_then(|s| {
                                s.episodes
                                    .iter()
                                    .find(|e| e.season == item.season && e.number == *n)
                            })
                            .cloned()
                            .unwrap_or(Episode {
                                season: item.season,
                                number: *n,
                                title: String::new(),
                                overview: String::new(),
                                air_date: None,
                                runtime_mins: None,
                                still: None,
                                source: String::new(),
                            })
                    })
                    .collect();
                if opts.episode_nfo {
                    write_text(
                        &sibling(&item.video, ".nfo"),
                        &episode_nfo(&series.title, &eps),
                        &mut w,
                    );
                }
                if !opts.episode_thumbs {
                    continue;
                }
                let thumb = sibling(&item.video, "-thumb.jpg");
                let got = eps
                    .first()
                    .and_then(|e| e.still.as_ref())
                    .is_some_and(|still| fetch(http, still, &thumb, &mut w));
                if !got
                    && !thumb.is_file()
                    && let Err(e) = grab_thumb(runner, ffmpeg, &item.video, &thumb)
                {
                    w.push(format!(
                        "Vorschaubild für {} fehlt: {e}",
                        item.video.display()
                    ));
                }
            }
        }
        MetadataInput::Movie { movie } => {
            for item in items {
                write_text(&sibling(&item.video, ".nfo"), &movie_nfo(movie), &mut w);
                if let Some(dir) = item.video.parent() {
                    folder_art(
                        http,
                        dir,
                        &movie.poster,
                        &movie.fanart,
                        &movie.extra_images,
                        &mut w,
                    );
                }
            }
        }
    }
    w
}
