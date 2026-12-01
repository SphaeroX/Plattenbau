//! Stream handling of the real process runner: robust line splitting, live stderr,
//! bounded memory. Uses the platform shell, so it runs on Windows and on Unix.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
    STDERR_TAIL_BYTES, SystemRunner, for_each_line_lossy,
};

#[cfg(windows)]
fn shell(script: &str) -> CommandSpec {
    CommandSpec::new("cmd").args(["/C", script])
}

#[cfg(not(windows))]
fn shell(script: &str) -> CommandSpec {
    CommandSpec::new("sh").args(["-c", script])
}

fn collect(bytes: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    for_each_line_lossy(bytes, |l| {
        lines.push(l);
        true
    });
    lines
}

#[test]
fn lines_survive_invalid_utf8_and_windows_line_ends() {
    // A reader that gives up on invalid UTF-8 stops draining the pipe and the child blocks.
    let lines = collect(b"eins\r\nzw\xFFei\n\nrest ohne Zeilenende");
    assert_eq!(
        lines,
        vec!["eins", "zw\u{FFFD}ei", "", "rest ohne Zeilenende"]
    );
}

#[test]
fn overlong_lines_are_cut_into_pieces() {
    let mut data = vec![b'a'; 20_000];
    data.push(b'\n');
    data.extend_from_slice(b"ende\n");
    let lines = collect(&data);
    assert!(lines.len() >= 3, "got {} lines", lines.len());
    assert!(lines.iter().all(|l| l.len() <= 8192));
    assert_eq!(
        lines.iter().map(String::len).sum::<usize>(),
        20_000 + "ende".len()
    );
    assert_eq!(lines.last().map(String::as_str), Some("ende"));
}

#[test]
fn line_reader_stops_when_the_consumer_is_gone() {
    let mut seen = 0;
    for_each_line_lossy(&b"a\nb\nc\n"[..], |_| {
        seen += 1;
        false
    });
    assert_eq!(seen, 1);
}

#[test]
fn stderr_lines_arrive_while_the_process_is_still_running() {
    #[cfg(windows)]
    let spec = shell("echo fehler 1>&2 & ping -n 3 127.0.0.1 >NUL & echo ende");
    #[cfg(not(windows))]
    let spec = shell("echo fehler 1>&2; sleep 2; echo ende");

    let seen: Arc<Mutex<Vec<(String, Instant)>>> = Arc::default();
    let sink = seen.clone();
    let out = SystemRunner
        .spawn_logged(
            &spec,
            Box::new(|_| {}),
            Box::new(move |l| {
                sink.lock()
                    .unwrap()
                    .push((l.trim().to_string(), Instant::now()))
            }),
            CancelToken::new(),
        )
        .unwrap();
    let finished = Instant::now();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0].0, "fehler");
    assert!(
        finished.duration_since(seen[0].1) > Duration::from_millis(700),
        "stderr was only delivered at the end"
    );
    assert!(out.stderr.contains("fehler"));
    assert_eq!(out.exit_code, Some(0));
}

#[test]
fn stderr_kept_in_memory_is_bounded() {
    #[cfg(windows)]
    let spec = shell("for /L %i in (1,1,12000) do @echo fehlerzeile-%i 1>&2");
    #[cfg(not(windows))]
    let spec = shell("i=0; while [ $i -lt 12000 ]; do i=$((i+1)); echo fehlerzeile-$i 1>&2; done");

    let out = SystemRunner
        .spawn(&spec, Box::new(|_| {}), CancelToken::new())
        .unwrap();
    assert!(
        out.stderr.len() <= STDERR_TAIL_BYTES,
        "{} bytes",
        out.stderr.len()
    );
    // The end is what matters for error messages.
    assert_eq!(
        out.stderr.lines().last().map(str::trim),
        Some("fehlerzeile-12000")
    );
    assert!(!out.stderr.contains("fehlerzeile-1\n"));
}

struct OnlyBasicRunner;

impl ProcessRunner for OnlyBasicRunner {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        Ok(ProcessOutput::default())
    }
    fn spawn(
        &self,
        _: &CommandSpec,
        mut on_line: LineSink,
        _: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        on_line("progress=end");
        Ok(ProcessOutput {
            exit_code: Some(1),
            stderr: "erste\nzweite\n".into(),
            ..Default::default()
        })
    }
}

#[test]
fn runners_without_live_stderr_deliver_it_after_the_process_ended() {
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    let out = OnlyBasicRunner
        .spawn_logged(
            &CommandSpec::new("egal"),
            Box::new(|_| {}),
            Box::new(move |l| sink.lock().unwrap().push(l.to_string())),
            CancelToken::new(),
        )
        .unwrap();
    assert_eq!(*lines.lock().unwrap(), vec!["erste", "zweite"]);
    assert_eq!(out.exit_code, Some(1));
}

#[test]
fn cancel_tokens_know_their_identity() {
    let a = CancelToken::new();
    let b = CancelToken::new();
    assert!(a.same_as(&a.clone()));
    assert!(!a.same_as(&b));
}

#[test]
fn stdout_lines_keep_their_order_and_the_exit_code_is_reported() {
    #[cfg(windows)]
    let spec = shell("echo eins & echo zwei & exit 3");
    #[cfg(not(windows))]
    let spec = shell("echo eins; echo zwei; exit 3");

    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    let out = SystemRunner
        .spawn(
            &spec,
            Box::new(move |l| sink.lock().unwrap().push(l.trim().to_string())),
            CancelToken::new(),
        )
        .unwrap();
    assert_eq!(*lines.lock().unwrap(), vec!["eins", "zwei"]);
    assert_eq!(out.exit_code, Some(3));
    assert!(!out.cancelled && !out.success());
}

#[test]
fn a_cancelled_process_is_killed_quickly_and_keeps_what_it_said() {
    #[cfg(windows)]
    let spec = shell("echo vorher 1>&2 & ping -n 30 127.0.0.1 >NUL");
    #[cfg(not(windows))]
    let spec = shell("echo vorher 1>&2; exec sleep 30");

    let token = CancelToken::new();
    let t2 = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        t2.cancel();
    });
    let started = Instant::now();
    let out = SystemRunner
        .spawn_logged(&spec, Box::new(|_| {}), Box::new(|_| {}), token)
        .unwrap();
    assert!(out.cancelled);
    assert_eq!(out.exit_code, None);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "cancel took too long"
    );
    assert!(out.stderr.contains("vorher"));
}

#[test]
fn run_still_captures_everything() {
    #[cfg(windows)]
    let spec = shell("echo hallo & echo fehler 1>&2 & exit 2");
    #[cfg(not(windows))]
    let spec = shell("echo hallo; echo fehler 1>&2; exit 2");

    let out = SystemRunner.run(&spec).unwrap();
    assert_eq!(out.exit_code, Some(2));
    assert!(out.stdout.contains("hallo"));
    assert!(out.stderr.contains("fehler"));
    assert!(
        SystemRunner
            .run(&CommandSpec::new(
                "dieses-programm-gibt-es-nicht-plattenbau"
            ))
            .is_err()
    );
}
