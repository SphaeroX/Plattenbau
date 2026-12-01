//! Guards wiring in the Tauri layer that keeps the queue safe and cannot be exercised by
//! a unit test (it needs a second running app or a real window).

const APP: &str = include_str!("../src-tauri/src/lib.rs");
const QUEUE_CMDS: &str = include_str!("../src-tauri/src/queue_cmds.rs");
const MANIFEST: &str = include_str!("../src-tauri/Cargo.toml");

/// Two running apps would both work off the same stored queue: two FFmpeg processes on
/// one disc and on the same files.
#[test]
fn a_second_app_instance_cannot_start() {
    assert!(MANIFEST.contains("tauri-plugin-single-instance"));
    let single = APP
        .find("tauri_plugin_single_instance::init")
        .expect("single-instance plugin is not registered");
    // It has to come first, before any other plugin does work.
    let first_plugin = APP.find(".plugin(").unwrap();
    assert!(single < first_plugin + 20, "must be the first plugin");
    assert!(
        APP.contains("set_focus"),
        "the running window is shown instead"
    );
}

#[test]
fn every_ffmpeg_call_of_the_app_goes_through_the_logging_runner() {
    // `SystemRunner` directly is only allowed inside `runner()` and for the status probe.
    let direct = APP.matches("&SystemRunner").count();
    assert_eq!(
        direct, 2,
        "use `runner(app)` so the call lands in the log file"
    );
    assert!(!QUEUE_CMDS.contains("SystemRunner"));
    assert!(QUEUE_CMDS.contains("crate::runner(&app)"));
}

#[test]
fn jobs_are_started_through_claim_only() {
    assert!(QUEUE_CMDS.contains("claim("));
    assert!(!QUEUE_CMDS.contains("schedule("));
}
