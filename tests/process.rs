use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use plattenbau_core::process::{CancelToken, CommandSpec, ProcessRunner, SystemRunner};

// Windows' cmd.exe is always available and lets us test the real runner without FFmpeg.
fn cmd(args: &[&str]) -> CommandSpec {
    CommandSpec::new("cmd")
        .args(["/C"])
        .args(args.iter().copied())
}

#[test]
fn run_captures_stdout_and_exit_code() {
    let out = SystemRunner.run(&cmd(&["echo", "hallo"])).unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(out.stdout.contains("hallo"));
    assert!(!out.cancelled);
}

#[test]
fn run_reports_nonzero_exit_and_stderr() {
    let out = SystemRunner
        .run(&cmd(&["echo fehler 1>&2 & exit 3"]))
        .unwrap();
    assert_eq!(out.exit_code, Some(3));
    assert!(out.stderr.contains("fehler"));
    assert!(!out.success());
}

#[test]
fn missing_program_is_an_error() {
    let err = SystemRunner
        .run(&CommandSpec::new("this-program-does-not-exist-plattenbau"))
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("this-program-does-not-exist-plattenbau")
    );
}

#[test]
fn run_passes_environment_variables() {
    let spec = cmd(&["echo %PLATTENBAU_TEST_ENV%"]);
    let out = SystemRunner
        .run(&spec.env("PLATTENBAU_TEST_ENV", "hallo-env"))
        .unwrap();
    assert!(out.stdout.contains("hallo-env"), "{}", out.stdout);
}

#[test]
fn spawn_streams_stdout_lines() {
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = lines.clone();
    let out = SystemRunner
        .spawn(
            &cmd(&["echo eins & echo zwei"]),
            Box::new(move |l| sink.lock().unwrap().push(l.trim().to_string())),
            CancelToken::new(),
        )
        .unwrap();
    assert_eq!(out.exit_code, Some(0));
    let got = lines.lock().unwrap().clone();
    assert_eq!(got, vec!["eins".to_string(), "zwei".to_string()]);
}

#[test]
fn spawn_can_be_cancelled() {
    let token = CancelToken::new();
    let t2 = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        t2.cancel();
    });
    let start = Instant::now();
    // ping waits ~1s per echo; 30 pings would take ~30s without cancel.
    let out = SystemRunner
        .spawn(&cmd(&["ping -n 30 127.0.0.1"]), Box::new(|_| {}), token)
        .unwrap();
    assert!(out.cancelled);
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "cancel took too long"
    );
}

#[test]
fn job_slot_allows_only_one_running_job_and_frees_on_drop() {
    use plattenbau_core::process::JobSlot;
    let slot = JobSlot::default();
    let first = slot.claim().expect("erster Auftrag startet");
    assert!(
        slot.claim().is_none(),
        "zweiter Auftrag darf nicht parallel starten"
    );
    slot.cancel();
    assert!(
        first.token().is_cancelled(),
        "Abbruch erreicht den laufenden Auftrag"
    );
    drop(first);
    let second = slot.claim().expect("nach Ende ist der Slot wieder frei");
    assert!(
        !second.token().is_cancelled(),
        "neuer Auftrag beginnt unabgebrochen"
    );
}
