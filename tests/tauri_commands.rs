//! Guards the Tauri layer: commands that start processes, scan the FFmpeg
//! binary or use the network must not run on the window's main thread.
//!
//! Tauri executes commands without `async` on the main thread; the window
//! freezes for as long as they run.

const LIB: &str = include_str!("../src-tauri/src/lib.rs");

fn body_of(name: &str) -> &'static str {
    let start = LIB
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("Befehl {name} fehlt"));
    let rest = &LIB[start..];
    let end = rest.find("\n#[tauri::command]").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn slow_commands_run_off_the_main_thread() {
    for name in [
        "ffmpeg_status",
        "bluray_status",
        "bluray_diagnostics",
        "bluray_keydb_update",
    ] {
        assert!(
            LIB.contains(&format!("async fn {name}(")),
            "{name} blockiert den UI-Thread (kein async)"
        );
        assert!(
            body_of(name).contains("blocking("),
            "{name} lagert die Arbeit nicht in einen Blocking-Task aus"
        );
    }
}
