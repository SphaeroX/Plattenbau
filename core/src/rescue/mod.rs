//! Rescue export for scratched discs (Task_33): read until the next unreadable
//! spot, restart FFmpeg behind it (`-ss`) and join the readable pieces
//! losslessly. Gaps cost seconds, never the whole title.
//!
//! Background: FFmpeg's `dvdvideo` demuxer cannot skip an unreadable block and
//! `bluray:` treats two failed units in a row as end of file; both then end
//! with exit code 0 (see `docs/architecture.md`, Rettungsmodus).

pub mod bluray;
pub mod sectors;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::export::{
    ExportError, ExportJob, ProgressSink, ProgressUpdate, TitleCommand, base_args, clock,
    remove_part, run_ffmpeg_keep_partial, run_ffmpeg_with_progress, with_chapter_file,
};
use crate::process::{CancelToken, CommandSpec, ProcessRunner};
use crate::source::Chapter;

/// Jump behind a read error, growing while the restart fails right away.
pub const SKIPS: [f64; 5] = [2.0, 5.0, 15.0, 60.0, 300.0];

/// A piece shorter than this is noise, not picture.
const MIN_PIECE_SECS: f64 = 0.5;

/// Jump after `failures` restarts in a row that read nothing.
pub fn skip_for(failures: usize) -> f64 {
    SKIPS[failures.min(SKIPS.len() - 1)]
}

/// What the rescue left out, in seconds of the title.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RescueReport {
    pub gaps: Vec<(f64, f64)>,
    /// Length of the exported part (range or whole title).
    pub total_secs: f64,
}

impl RescueReport {
    pub fn lost_secs(&self) -> f64 {
        self.gaps.iter().map(|(s, e)| (e - s).max(0.0)).sum()
    }

    pub fn percent(&self) -> f64 {
        if self.total_secs > 0.0 {
            self.lost_secs() / self.total_secs * 100.0
        } else {
            0.0
        }
    }

    /// „2 Lücken, 12 s fehlen (0,2 %): 0:41:12–0:41:19, …“
    pub fn summary(&self) -> String {
        if self.gaps.is_empty() {
            return "Keine Lücken.".into();
        }
        let n = self.gaps.len();
        let spots: Vec<String> = self
            .gaps
            .iter()
            .map(|(s, e)| format!("{}–{}", clock(*s), clock(*e)))
            .collect();
        format!(
            "{n} {}, {} s fehlen ({} %): {}",
            if n == 1 { "Lücke" } else { "Lücken" },
            self.lost_secs().round(),
            format!("{:.1}", self.percent()).replace('.', ","),
            spots.join(", ")
        )
    }
}

/// Seconds of `[from, t]` that lie inside a gap.
fn lost_before(t: f64, gaps: &[(f64, f64)], from: f64) -> f64 {
    gaps.iter()
        .map(|(s, e)| (e.min(t) - s.max(from)).max(0.0))
        .sum()
}

/// Chapter times in the rescued file: relative to `range_start`, moved forward
/// by the time missing before them. Chapters inside a gap disappear.
pub fn shift_chapters(chapters: &[Chapter], gaps: &[(f64, f64)], range_start: f64) -> Vec<Chapter> {
    let map = |t: f64| (t - range_start - lost_before(t, gaps, range_start)).max(0.0);
    chapters
        .iter()
        .filter(|c| c.end_secs > range_start)
        .map(|c| Chapter {
            start_secs: map(c.start_secs.max(range_start)),
            end_secs: map(c.end_secs),
            title: c.title.clone(),
        })
        .filter(|c| c.end_secs > c.start_secs)
        .collect()
}

/// `<output>.<tag>.part`: never mistaken for a finished title.
fn side_file(output: &Path, tag: &str) -> PathBuf {
    let mut s = output.as_os_str().to_owned();
    s.push(format!(".{tag}"));
    crate::archive::part_path(Path::new(&s))
}

/// Progress of one piece, scaled to the whole exported part.
fn piece_sink(sink: &Arc<Mutex<ProgressSink>>, offset: f64, total: f64) -> ProgressSink {
    let sink = sink.clone();
    Box::new(move |u: ProgressUpdate| {
        let done = (offset + u.out_secs).min(total);
        let update = ProgressUpdate {
            out_secs: done,
            percent: if total > 0.0 {
                (done / total * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            },
            speed: u.speed,
            eta_secs: u
                .speed
                .filter(|s| *s > 0.0)
                .map(|s| (total - done).max(0.0) / s),
            done: false,
        };
        if let Ok(mut s) = sink.lock() {
            s(update);
        }
    })
}

/// Export `job` with `command` (remux or staging), jumping over unreadable
/// spots. The result is `job.output`; the report lists what is missing.
pub fn run_rescue(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    on_progress: ProgressSink,
    cancel: CancelToken,
    command: TitleCommand,
) -> Result<RescueReport, ExportError> {
    let (start, end) = job.range.unwrap_or((0.0, job.title.duration_secs));
    let total = (end - start).max(0.0);
    let sink = Arc::new(Mutex::new(on_progress));
    let mut pieces: Vec<PathBuf> = Vec::new();
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    let mut gap_start: Option<f64> = None;
    let mut failures = 0;
    let mut pos = start;
    // A silent early end (DVD) is a gap like a read error.
    let silent_end = crate::export::may_end_silently(&job.title);
    let discard = |pieces: &[PathBuf]| pieces.iter().for_each(|p| remove_part(p));

    while pos < end - MIN_PIECE_SECS {
        let piece = side_file(&job.output, &format!("r{:02}", pieces.len()));
        let piece_job = ExportJob {
            title: job.title.clone(),
            output: piece.clone(),
            range: Some((pos, end)),
        };
        let cmd = command(ffmpeg, &job.title, &piece, piece_job.range);
        let progress = piece_sink(&sink, pos - start, total);
        let result = with_chapter_file(&piece_job, || {
            run_ffmpeg_keep_partial(
                runner,
                &cmd,
                &piece,
                end - pos,
                progress,
                cancel.clone(),
                silent_end,
            )
        });
        match result {
            Ok(()) => {
                pieces.push(piece);
                if let Some(g) = gap_start.take() {
                    gaps.push((g, pos));
                }
                pos = end;
            }
            Err(
                ExportError::ReadError { reached_secs, .. }
                | ExportError::Incomplete { reached_secs, .. },
            ) if reached_secs > MIN_PIECE_SECS => {
                pieces.push(piece);
                if let Some(g) = gap_start.take() {
                    gaps.push((g, pos));
                }
                let broken = pos + reached_secs;
                gap_start = Some(broken);
                failures = 0;
                pos = broken + skip_for(0);
            }
            // Nothing readable here (a read error right away, or FFmpeg giving
            // up while seeking into the damaged area): jump further.
            Err(ExportError::ReadError { .. } | ExportError::Incomplete { .. }) => {
                remove_part(&piece);
                gap_start.get_or_insert(pos);
                failures += 1;
                pos += skip_for(failures);
            }
            Err(ExportError::Ffmpeg(_)) if gap_start.is_some() => {
                remove_part(&piece);
                failures += 1;
                pos += skip_for(failures);
            }
            Err(e) => {
                remove_part(&piece);
                discard(&pieces);
                return Err(e);
            }
        }
    }
    if let Some(g) = gap_start {
        gaps.push((g, end));
    }
    let report = RescueReport {
        gaps,
        total_secs: total,
    };
    if pieces.is_empty() {
        return Err(ExportError::ReadError {
            reached_secs: 0.0,
            total_secs: total,
        });
    }
    if pieces.len() == 1 {
        let _ = std::fs::remove_file(&job.output);
        return match std::fs::rename(&pieces[0], &job.output) {
            Ok(()) => Ok(report),
            Err(e) => {
                discard(&pieces);
                Err(ExportError::Target(format!(
                    "{}: {e}",
                    job.output.display()
                )))
            }
        };
    }
    let joined = join_pieces(runner, ffmpeg, job, &pieces, &report, start, sink, cancel);
    discard(&pieces);
    joined.map(|()| report)
}

/// One `file '…'` line of an ffconcat list (single quotes escaped).
fn concat_line(path: &Path) -> String {
    format!("file '{}'\n", path.to_string_lossy().replace('\'', "'\\''"))
}

/// Join the pieces losslessly with the concat demuxer; chapters come from the
/// title, moved past the gaps.
#[allow(clippy::too_many_arguments)]
fn join_pieces(
    runner: &dyn ProcessRunner,
    ffmpeg: &Path,
    job: &ExportJob,
    pieces: &[PathBuf],
    report: &RescueReport,
    range_start: f64,
    sink: Arc<Mutex<ProgressSink>>,
    cancel: CancelToken,
) -> Result<(), ExportError> {
    let list = side_file(&job.output, "list");
    let chapter_file = side_file(&job.output, "rescue-chapters");
    let mut text = String::from("ffconcat version 1.0\n");
    for p in pieces {
        text.push_str(&concat_line(p));
    }
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text)
            .map_err(|e| ExportError::Target(format!("{}: {e}", path.display())))
    };
    write(&list, &text)?;
    let mut shifted = job.title.clone();
    shifted.chapters = shift_chapters(&job.title.chapters, &report.gaps, range_start);
    let chapters = crate::export::chapter_metadata(&shifted, None);
    let mut cmd = CommandSpec::new(ffmpeg)
        .args(base_args())
        .args(["-f", "concat", "-safe", "0", "-i"])
        .arg(list.as_os_str());
    if let Some(meta) = &chapters {
        if let Err(e) = write(&chapter_file, meta) {
            remove_part(&list);
            return Err(e);
        }
        cmd = cmd
            .args(["-f", "ffmetadata", "-i"])
            .arg(chapter_file.as_os_str());
    }
    let cmd = cmd
        .args([
            "-map",
            "0",
            "-map_chapters",
            if chapters.is_some() { "1" } else { "-1" },
            "-c",
            "copy",
            "-f",
            "matroska",
        ])
        .arg(job.output.as_os_str());
    let result = run_ffmpeg_with_progress(
        runner,
        &cmd,
        &job.output,
        (report.total_secs - report.lost_secs()).max(0.0),
        crate::export::shared_sink(sink),
        cancel,
    );
    remove_part(&list);
    remove_part(&chapter_file);
    result
}
