//! Watchdog: an FFmpeg that reports no progress for too long is stopped and reported,
//! instead of blocking the queue forever with a growing remaining time.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use plattenbau_core::export::{ExportError, Patience, STALL_TIMEOUT, run_command_with_progress};
use plattenbau_core::process::{
    CancelToken, CommandSpec, LineSink, ProcessError, ProcessOutput, ProcessRunner,
};

/// What the fake FFmpeg does every 20 ms until it is killed or its time is up.
#[derive(Clone, Copy)]
enum Behaviour {
    /// No output at all (blocked in a read from the drive).
    Silent,
    /// Progress blocks keep coming, but the position never moves.
    Frozen,
    /// Position moves on; ends successfully after the given time.
    Advancing(Duration),
    /// Like a seek on a disc without index: silent first, then normal progress.
    SilentThenAdvancing(Duration, Duration),
}

struct FakeFfmpeg(Behaviour);

impl ProcessRunner for FakeFfmpeg {
    fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
        Ok(ProcessOutput::default())
    }
    fn spawn(
        &self,
        spec: &CommandSpec,
        mut on_line: LineSink,
        cancel: CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        let part = PathBuf::from(spec.args.last().unwrap());
        std::fs::write(&part, b"teil").unwrap();
        let started = Instant::now();
        let mut step = 0u64;
        loop {
            if cancel.is_cancelled() {
                return Ok(ProcessOutput {
                    cancelled: true,
                    ..Default::default()
                });
            }
            step += 1;
            match self.0 {
                Behaviour::Silent => {}
                Behaviour::Frozen => {
                    on_line("out_time_us=1000000");
                    on_line("speed=0.01x");
                    on_line("progress=continue");
                }
                Behaviour::SilentThenAdvancing(silent, _) if started.elapsed() < silent => {}
                Behaviour::Advancing(total) | Behaviour::SilentThenAdvancing(_, total) => {
                    on_line(&format!("out_time_us={}", step * 100_000));
                    on_line("speed=5.0x");
                    if started.elapsed() >= total {
                        on_line("progress=end");
                        return Ok(ProcessOutput {
                            exit_code: Some(0),
                            ..Default::default()
                        });
                    }
                    on_line("progress=continue");
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn run(
    name: &str,
    behaviour: Behaviour,
    cancel: CancelToken,
    patience: Option<Patience>,
) -> (Result<(), ExportError>, PathBuf, usize) {
    let out = common::scratch_dir(name).join("a.mkv");
    let updates = Arc::new(AtomicUsize::new(0));
    let counter = updates.clone();
    let result = run_command_with_progress(
        &FakeFfmpeg(behaviour),
        &CommandSpec::new("ffmpeg").arg(out.as_os_str()),
        &out,
        60.0,
        Box::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
        cancel,
        patience,
    );
    (result, out, updates.load(Ordering::SeqCst))
}

fn stall_after(millis: u64) -> Option<Patience> {
    Some(Patience {
        stall: Duration::from_millis(millis),
        start_grace: Duration::ZERO,
    })
}

fn part(out: &std::path::Path) -> PathBuf {
    plattenbau_core::archive::part_path(out)
}

#[test]
fn frozen_position_is_stopped_and_reported_as_stalled() {
    let started = Instant::now();
    let (result, out, updates) = run(
        "stall-frozen",
        Behaviour::Frozen,
        CancelToken::new(),
        stall_after(300),
    );
    let err = result.unwrap_err();
    assert!(matches!(err, ExportError::Stalled { .. }), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(updates > 0, "progress was still passed on");
    assert!(!part(&out).exists(), "partial file is removed");
    assert!(!out.exists());
    let text = err.to_string();
    assert!(text.contains("Fortschritt"), "{text}");
    assert!(text.contains("Protokoll"), "{text}");
}

#[test]
fn completely_silent_process_is_stalled_too() {
    let (result, out, _) = run(
        "stall-silent",
        Behaviour::Silent,
        CancelToken::new(),
        stall_after(300),
    );
    assert!(matches!(result, Err(ExportError::Stalled { .. })));
    assert!(!part(&out).exists());
}

#[test]
fn steady_progress_is_never_a_stall() {
    let (result, out, _) = run(
        "stall-ok",
        Behaviour::Advancing(Duration::from_millis(900)),
        CancelToken::new(),
        stall_after(300),
    );
    result.unwrap();
    assert!(out.is_file());
}

#[test]
fn cancelling_by_hand_stays_a_cancel() {
    let token = CancelToken::new();
    let t2 = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        t2.cancel();
    });
    let started = Instant::now();
    let (result, out, _) = run(
        "stall-cancel",
        Behaviour::Frozen,
        token,
        stall_after(30_000),
    );
    assert!(matches!(result, Err(ExportError::Cancelled)), "{result:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!part(&out).exists());
}

#[test]
fn watchdog_can_be_switched_off() {
    let token = CancelToken::new();
    let t2 = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        t2.cancel();
    });
    let (result, _, _) = run("stall-off", Behaviour::Silent, token, None);
    assert!(matches!(result, Err(ExportError::Cancelled)));
}

#[test]
fn default_patience_is_generous() {
    // Key search on protected discs and bad sectors need time; never abort hastily.
    assert!(STALL_TIMEOUT >= Duration::from_secs(10 * 60));
    assert_eq!(Patience::for_range(None).stall, STALL_TIMEOUT);
    assert_eq!(Patience::for_range(None).start_grace, Duration::ZERO);
}

#[test]
fn a_later_part_of_a_title_gets_extra_time_before_the_first_output() {
    // Without a seek index FFmpeg reads everything before the wanted part first:
    // for the fourth episode of a title that is an hour of disc without any output.
    let fourth = Patience::for_range(Some((3960.0, 5280.0)));
    assert_eq!(fourth.stall, STALL_TIMEOUT);
    assert_eq!(fourth.start_grace, Duration::from_secs(3960));

    let behaviour =
        Behaviour::SilentThenAdvancing(Duration::from_millis(600), Duration::from_millis(900));
    let patient = Some(Patience {
        stall: Duration::from_millis(300),
        start_grace: Duration::from_millis(900),
    });
    let (result, out, _) = run("stall-seek-ok", behaviour, CancelToken::new(), patient);
    result.unwrap();
    assert!(out.is_file());
    // The same silence without the allowance is a stall …
    let (result, _, _) = run(
        "stall-seek-short",
        behaviour,
        CancelToken::new(),
        stall_after(300),
    );
    assert!(matches!(result, Err(ExportError::Stalled { .. })));
}

#[test]
fn the_start_allowance_ends_with_the_first_output() {
    // … and once output has started, only the normal limit applies.
    struct StartsThenFreezes;
    impl ProcessRunner for StartsThenFreezes {
        fn run(&self, _: &CommandSpec) -> Result<ProcessOutput, ProcessError> {
            Ok(ProcessOutput::default())
        }
        fn spawn(
            &self,
            _: &CommandSpec,
            mut on_line: LineSink,
            cancel: CancelToken,
        ) -> Result<ProcessOutput, ProcessError> {
            on_line("out_time_us=2000000");
            on_line("progress=continue");
            while !cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(ProcessOutput {
                cancelled: true,
                ..Default::default()
            })
        }
    }
    let out = common::scratch_dir("stall-after-start").join("a.mkv");
    let started = Instant::now();
    let result = run_command_with_progress(
        &StartsThenFreezes,
        &CommandSpec::new("ffmpeg").arg(out.as_os_str()),
        &out,
        60.0,
        Box::new(|_| {}),
        CancelToken::new(),
        Some(Patience {
            stall: Duration::from_millis(300),
            start_grace: Duration::from_secs(60),
        }),
    );
    assert!(matches!(result, Err(ExportError::Stalled { .. })));
    assert!(started.elapsed() < Duration::from_secs(10));
}
