//! Persistent log file and the logging decorator for external programs.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use plattenbau_core::applog::{
    EventLog, FileLog, LoggingRunner, format_utc, render_command, rotated_path,
};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};

#[derive(Default)]
struct MemoryLog(Mutex<Vec<String>>);

impl EventLog for MemoryLog {
    fn log(&self, message: &str) {
        self.0.lock().unwrap().push(message.to_string());
    }
}

impl MemoryLog {
    fn lines(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

fn is_stamped(line: &str) -> bool {
    // `2026-12-01 07:16:03 text`
    let b = line.as_bytes();
    b.len() > 20
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b' '
        && b[13] == b':'
        && b[16] == b':'
        && b[19] == b' '
        && b[..4].iter().all(u8::is_ascii_digit)
}

#[test]
fn utc_timestamps_are_formatted_readably() {
    assert_eq!(format_utc(0), "1970-01-01 00:00:00");
    assert_eq!(format_utc(951_782_400), "2000-02-29 00:00:00");
    assert_eq!(format_utc(1_700_000_000), "2023-11-14 22:13:20");
}

#[test]
fn file_log_appends_timestamped_lines_and_creates_its_folder() {
    let dir = common::scratch_dir("applog-append");
    let path = dir.join("logs").join("plattenbau.log");
    let log = FileLog::new(path.clone());
    log.log("erste Zeile");
    log.log("zweite\ndritte");
    // A second instance (next app start) continues the same file.
    FileLog::new(path.clone()).log("vierte");

    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert!(lines.iter().all(|l| is_stamped(l)), "{text}");
    assert!(lines[0].ends_with(" erste Zeile"));
    assert!(lines[2].ends_with(" dritte"));
    assert!(lines[3].ends_with(" vierte"));
    assert_eq!(log.path(), path.as_path());
}

#[test]
fn file_log_keeps_one_older_generation_when_it_grows_too_big() {
    let dir = common::scratch_dir("applog-rotate");
    let path = dir.join("plattenbau.log");
    let log = FileLog::with_max_bytes(path.clone(), 2_000);
    for i in 0..200 {
        log.log(&format!(
            "Zeile {i:03} mit etwas Inhalt, damit sie Platz braucht"
        ));
    }
    let old = rotated_path(&path);
    assert!(old.is_file(), "older generation is kept");
    let current = std::fs::read_to_string(&path).unwrap();
    assert!(current.len() <= 2_100, "{} bytes", current.len());
    assert!(
        current
            .trim_end()
            .ends_with("Zeile 199 mit etwas Inhalt, damit sie Platz braucht")
    );
    let previous = std::fs::read_to_string(&old).unwrap();
    assert!(previous.len() <= 2_100);
    // Nothing between the two generations is lost.
    let first_current = current.lines().next().unwrap();
    let last_previous = previous.lines().last().unwrap();
    let number = |l: &str| {
        l.split("Zeile ").nth(1).unwrap()[..3]
            .parse::<u32>()
            .unwrap()
    };
    assert_eq!(number(first_current), number(last_previous) + 1);
}

#[test]
fn file_log_never_fails_the_caller() {
    let dir = common::scratch_dir("applog-broken");
    // The "file" is a folder: writing is impossible, but logging must not panic.
    FileLog::new(dir.clone()).log("geht ins Leere");
}

#[test]
fn commands_are_rendered_for_humans() {
    let spec = CommandSpec::new("C:\\Programme\\ffmpeg.exe")
        .args([
            "-i",
            "E:\\",
            "-c",
            "copy",
            "G:\\Mein Archiv\\a.mkv.part",
            "",
        ])
        .env("DVDCSS_METHOD", "title")
        .env("PATH", "C:\\App;C:\\Windows");
    assert_eq!(
        render_command(&spec),
        "DVDCSS_METHOD=title PATH=<set> C:\\Programme\\ffmpeg.exe -i E:\\ -c copy \"G:\\Mein Archiv\\a.mkv.part\" \"\""
    );
}

/// Fake program: emits prepared stdout/stderr lines and ends with a prepared result.
struct Scripted {
    stdout: Vec<&'static str>,
    result: ProcessOutput,
}

impl ProcessRunner for Scripted {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        Ok(self.result.clone())
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        mut on_line: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        for l in &self.stdout {
            on_line(l);
        }
        Ok(self.result.clone())
    }
}

fn progress_block(out_time: &'static str, speed: &'static str) -> Vec<&'static str> {
    vec![
        "frame=10",
        out_time,
        "total_size=4096",
        speed,
        "progress=continue",
    ]
}

#[test]
fn spawned_programs_leave_a_trace_with_command_stderr_and_result() {
    let log = Arc::new(MemoryLog::default());
    let mut stdout = progress_block("out_time=00:00:01.000000", "speed=4.0x");
    stdout.extend(progress_block("out_time=00:00:02.000000", "speed=4.1x"));
    let runner = LoggingRunner::new(
        Scripted {
            stdout,
            result: ProcessOutput {
                exit_code: Some(1),
                stderr: "[dvdvideo @ 1] Error reading from DVD\nConversion failed!\n".into(),
                ..Default::default()
            },
        },
        log.clone(),
    );
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let spec = CommandSpec::new("ffmpeg").args(["-i", "E:\\", "aus gabe.mkv"]);
    let out = runner
        .spawn(
            &spec,
            Box::new(move |l| sink.lock().unwrap().push(l.to_string())),
            CancelToken::new(),
        )
        .unwrap();

    // The wrapped caller still gets everything.
    assert_eq!(out.exit_code, Some(1));
    assert_eq!(seen.lock().unwrap().len(), 10);

    let lines = log.lines();
    let id = lines[0].split(' ').next().unwrap().to_string();
    assert!(id.starts_with("[p") && id.ends_with(']'), "{lines:?}");
    assert!(lines.iter().all(|l| l.starts_with(&id)), "{lines:?}");
    assert!(lines[0].contains("start: ffmpeg -i E:\\ \"aus gabe.mkv\""));
    // Only the first progress block is logged right away, later ones by the heartbeat.
    let progress: Vec<&String> = lines.iter().filter(|l| l.contains("progress:")).collect();
    assert_eq!(progress.len(), 1, "{lines:?}");
    assert!(progress[0].contains("out_time=00:00:01.000000"));
    assert!(progress[0].contains("speed=4.0x"));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("stderr: [dvdvideo @ 1] Error reading from DVD"))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("stderr: Conversion failed!"))
    );
    let last = lines.last().unwrap();
    assert!(last.contains("exit: code=1"), "{last}");
    // The last known position helps to see where a run stopped.
    assert!(last.contains("out_time=00:00:02.000000"), "{last}");
}

#[test]
fn heartbeat_reports_progress_regularly_and_flags_standstill() {
    let log = Arc::new(MemoryLog::default());
    let mut stdout = progress_block("out_time=00:00:01.000000", "speed=4.0x");
    stdout.extend(progress_block("out_time=00:00:01.000000", "speed=2.0x"));
    stdout.extend(progress_block("out_time=00:00:03.000000", "speed=2.5x"));
    let runner = LoggingRunner::new(
        Scripted {
            stdout,
            result: ProcessOutput {
                exit_code: Some(0),
                ..Default::default()
            },
        },
        log.clone(),
    )
    .with_heartbeat(Duration::ZERO);
    runner
        .spawn(
            &CommandSpec::new("ffmpeg"),
            Box::new(|_| {}),
            CancelToken::new(),
        )
        .unwrap();
    let lines = log.lines();
    let progress: Vec<&String> = lines.iter().filter(|l| l.contains("progress:")).collect();
    assert_eq!(progress.len(), 3, "{lines:?}");
    assert!(!progress[0].contains("no progress"));
    assert!(progress[1].contains("no progress for"), "{}", progress[1]);
    assert!(!progress[2].contains("no progress"));
}

#[test]
fn stderr_flood_is_capped_in_the_log() {
    let log = Arc::new(MemoryLog::default());
    let stderr: String = (0..5_000).map(|i| format!("Fehler {i}\n")).collect();
    let runner = LoggingRunner::new(
        Scripted {
            stdout: vec![],
            result: ProcessOutput {
                exit_code: Some(1),
                stderr,
                ..Default::default()
            },
        },
        log.clone(),
    );
    runner
        .spawn(
            &CommandSpec::new("ffmpeg"),
            Box::new(|_| {}),
            CancelToken::new(),
        )
        .unwrap();
    let lines = log.lines();
    let logged = lines.iter().filter(|l| l.contains("stderr: ")).count();
    assert!(logged < 1_000, "{logged} stderr lines");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("further stderr lines not logged")),
        "{:?}",
        &lines[lines.len() - 3..]
    );
}

#[test]
fn short_runs_are_logged_with_their_error_output() {
    let log = Arc::new(MemoryLog::default());
    let ok = LoggingRunner::new(
        Scripted {
            stdout: vec![],
            result: ProcessOutput {
                exit_code: Some(0),
                stdout: "{}".into(),
                ..Default::default()
            },
        },
        log.clone(),
    );
    ok.run(&CommandSpec::new("ffprobe").arg("a.mkv")).unwrap();
    let failing = LoggingRunner::new(
        Scripted {
            stdout: vec![],
            result: ProcessOutput {
                exit_code: Some(1),
                stderr: "libdvdread: Encrypted DVD support unavailable.\nlast line\n".into(),
                ..Default::default()
            },
        },
        log.clone(),
    );
    failing
        .run(&CommandSpec::new("ffprobe").arg("E:\\"))
        .unwrap();

    let lines = log.lines();
    assert!(lines[0].contains("run ok") && lines[0].contains("ffprobe a.mkv"));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("run failed code=1") && l.contains("ffprobe E:\\"))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("stderr: libdvdread: Encrypted DVD support unavailable."))
    );
}

/// End to end with the real FFmpeg: a queue run leaves a log file that explains what
/// happened, including FFmpeg's own error text for the job that failed.
#[test]
fn queue_run_with_real_ffmpeg_is_recorded_in_the_log_file() {
    use plattenbau_core::process::SystemRunner;
    use plattenbau_core::queue::{
        FfmpegExecutor, Job, JobItem, JobStatus, LoggingExecutor, Queue, run_until_idle,
    };
    use plattenbau_core::source::{TitleInput, analyze_source};

    let root = common::scratch_dir("applog-queue");
    let log_path = root.join("logs").join("plattenbau.log");
    let log: Arc<dyn EventLog> = Arc::new(FileLog::new(log_path.clone()));
    let paths = common::ffmpeg_paths();
    let src = common::generate_video(&common::VideoSpec::default());
    let good = analyze_source(
        &LoggingRunner::new(SystemRunner, log.clone()),
        &paths.ffprobe,
        &src,
        &mut |_, _| {},
        &CancelToken::new(),
    )
    .unwrap()
    .titles
    .remove(0);
    let mut bad = good.clone();
    bad.input = TitleInput::File {
        path: root.join("gibt es nicht.mkv"),
    };
    let job = |id, title, out: &str| {
        Job::new(
            id,
            format!("Job {id}"),
            false,
            vec![JobItem {
                title,
                range: None,
                output: root.join(out),
                episode: None,
            }],
            None,
            None,
        )
    };
    let q: &'static Mutex<Queue> = Box::leak(Box::new(Mutex::new(Queue {
        jobs: vec![job(1, good, "gut.mkv"), job(2, bad, "schlecht.mkv")],
        paused: false,
    })));
    let exec = LoggingExecutor {
        inner: FfmpegExecutor {
            runner: Box::new(LoggingRunner::new(SystemRunner, log.clone())),
            ffmpeg: paths.ffmpeg,
            encoder: String::new(),
            work_root: root.join("work"),
            http: None,
        },
        log: log.clone(),
    };
    run_until_idle(q, &exec, 1);
    {
        let g = q.lock().unwrap();
        assert_eq!(g.jobs[0].status, JobStatus::Done);
        assert_eq!(g.jobs[1].status, JobStatus::Failed);
    }

    let text = std::fs::read_to_string(&log_path).unwrap();
    assert!(text.lines().all(is_stamped), "{text}");
    // The analysis (ffprobe) and both FFmpeg runs with their full command lines.
    assert!(text.contains("run ok"), "{text}");
    assert!(text.contains("-show_streams"), "{text}");
    assert!(text.contains("job 1 \"Job 1\": write item 1/1"), "{text}");
    assert!(
        text.contains("start: ") && text.contains("-progress pipe:1"),
        "{text}"
    );
    assert!(text.contains("gut.mkv.part"), "{text}");
    assert!(text.contains("exit: code=0 cancelled=false"), "{text}");
    assert!(text.contains("job 1 item 1/1 ok"), "{text}");
    // The failing job: quoted path, FFmpeg's own words and a non-zero exit code.
    assert!(text.contains("gibt es nicht.mkv\" -map"), "{text}");
    assert!(text.contains("stderr: "), "{text}");
    assert!(text.contains("No such file or directory"), "{text}");
    assert!(text.contains("job 2 item 1/1 FAILED"), "{text}");
}
