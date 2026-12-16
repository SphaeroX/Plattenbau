//! Guards the Tauri layer: commands that start processes, scan the FFmpeg
//! binary or use the network must not run on the window's main thread.
//!
//! Tauri executes commands without `async` on the main thread; the window
//! freezes for as long as they run.

const LIB: &str = include_str!("../src-tauri/src/lib.rs");
const QUEUE_CMDS: &str = include_str!("../src-tauri/src/queue_cmds.rs");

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
        "bluray_bdplus_fetch",
        "export_iso",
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

/// Every command that writes into the archive checks first that the archive
/// folder exists; nothing may recreate a remembered path on another drive.
#[test]
fn archive_commands_require_an_existing_target_folder() {
    for name in ["export_titles", "export_plan", "queue_add"] {
        assert!(
            body_of(name).contains("require_target_root("),
            "{name} prüft den Archiv-Ordner nicht"
        );
    }
    // The direct export removes the empty folders of a failed run again.
    let run_jobs = body_of("run_jobs");
    assert!(
        run_jobs.contains("create_dirs("),
        "run_jobs legt Ordner unverfolgt an"
    );
    assert!(
        run_jobs.contains("remove_empty_dirs("),
        "run_jobs räumt leere Ordner nicht auf"
    );
}

/// Commands that touch the archive drive or the optical drives: a USB disk
/// waking from standby or a busy drive would freeze the window for seconds
/// ("In Warteschlange" hung 10–20 s).
#[test]
fn disk_commands_run_off_the_main_thread() {
    for name in [
        "queue_add",
        "preview_targets",
        "find_media_folder",
        "propose_plan",
        "list_drives",
        "eject_drive",
        "encoder_info",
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

/// ISO export (Task_52): checks source, target and space in the blocking task,
/// uses the shared cancel registry and records the image in the manifest.
#[test]
fn export_iso_checks_and_uses_the_cancel_registry() {
    let body = body_of("export_iso");
    for needle in [
        ".claim()",
        "check_iso_space(",
        "write_iso(",
        "ManifestEntry::describe_iso(",
        "add_to_manifest(",
        "iso-progress",
    ] {
        assert!(body.contains(needle), "export_iso: {needle} fehlt");
    }
    assert!(
        LIB.contains("fn cancel_iso("),
        "export_iso braucht einen Abbruch-Befehl"
    );
}

/// Adding a disc must not sweep the archive: the walk grows with the archive
/// and deletes `.part` files of jobs that are still running.
#[test]
fn queue_add_does_not_sweep_the_archive() {
    assert!(
        !body_of("queue_add").contains("cleanup_parts("),
        "queue_add löscht .part-Dateien laufender Jobs"
    );
}

/// The drive query of `remember_disc` may wait on a spinning drive; it must
/// not run while the queue lock is held (the scheduler would stall).
#[test]
fn queue_add_reads_the_drive_outside_the_queue_lock() {
    let start = QUEUE_CMDS.find("pub fn add_job(").expect("add_job fehlt");
    let signature = &QUEUE_CMDS[start..start + QUEUE_CMDS[start..].find('{').unwrap()];
    assert!(
        !signature.contains("FnOnce"),
        "add_job baut den Job (samt Laufwerksabfrage) unter der Queue-Sperre"
    );
    assert!(body_of("queue_add").contains("remember_disc("));
}

/// Probing encoders runs FFmpeg three times; the cache lock must not be held
/// meanwhile, or the first queue job waits for it.
#[test]
fn encoder_probe_runs_outside_the_cache_lock() {
    let start = LIB.find("fn hw_encoders(").expect("hw_encoders fehlt");
    let rest = &LIB[start..];
    let body = &rest[..rest.find("\n}").unwrap()];
    // Called at the top level of the function, not inside a `lock()` block.
    let line = body
        .lines()
        .find(|l| l.contains("detect_hw_encoders("))
        .expect("Probe fehlt");
    let indent = line.len() - line.trim_start().len();
    assert_eq!(indent, 4, "hw_encoders hält die Sperre während der Probe");
}

/// Startup cleanup walks the whole archive drive; in Tauri `setup` it would
/// keep the window blank until done.
#[test]
fn startup_cleanup_runs_in_the_scheduler_thread() {
    let start = QUEUE_CMDS.find("pub fn init(").expect("init fehlt");
    let rest = &QUEUE_CMDS[start..];
    let spawn = rest
        .find("std::thread::spawn")
        .expect("Scheduler-Thread fehlt");
    let before = &rest[..spawn];
    for call in ["cleanup_parts(", "cleanup_work_root("] {
        assert!(
            !before.contains(call),
            "init ruft {call} noch auf dem Hauptthread auf"
        );
    }
}

/// Removing a job deletes its staged disc (several GB): in the background,
/// not while the window waits for the command.
#[test]
fn removing_jobs_deletes_work_folders_in_the_background() {
    let body_in = |name: &str| {
        let start = QUEUE_CMDS
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("{name} fehlt"));
        let rest = &QUEUE_CMDS[start..];
        &rest[..rest.find("\n}").unwrap()]
    };
    for name in ["queue_remove", "queue_remove_finished"] {
        assert!(
            !body_in(name).contains("remove_job_work("),
            "{name} löscht Arbeitsordner auf dem UI-Thread"
        );
        assert!(body_in(name).contains("remove_work_in_background("));
    }
    let helper = body_in("remove_work_in_background");
    let spawn = helper
        .find("thread::spawn")
        .expect("kein Hintergrund-Thread");
    assert!(spawn < helper.find("remove_job_work(").unwrap());
}

#[test]
fn iso_export_refuses_a_second_parallel_run() {
    let body = body_of("export_iso");
    assert!(
        body.contains(".claim()"),
        "export_iso muss den exklusiven JobSlot belegen, sonst startet ein zweiter Export parallel"
    );
    assert!(!body.contains("new_token(&state.iso_cancel)"), "{body}");
}

/// "Erneut" kann ein unvollständiges Backup (bis ~100 GB auf USB) räumen:
/// nicht auf dem UI-Thread.
#[test]
fn queue_retry_commands_run_off_the_main_thread() {
    for name in [
        "queue_retry",
        "queue_retry_rescue",
        "queue_retry_rescue_sectors",
    ] {
        let start = QUEUE_CMDS
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("{name} fehlt"));
        let head = &QUEUE_CMDS[start.saturating_sub(20)..start];
        assert!(head.contains("async"), "{name} blockiert den UI-Thread");
        let rest = &QUEUE_CMDS[start..];
        let body = &rest[..rest.find("\n#[tauri::command]").unwrap_or(rest.len())];
        assert!(
            body.contains("spawn_blocking(") || body.contains("retry_with("),
            "{name}: kein Blocking-Task"
        );
    }
    let start = QUEUE_CMDS.find("fn retry_with(").expect("retry_with fehlt");
    let rest = &QUEUE_CMDS[start..];
    let body = &rest[..rest.find("\n#[tauri::command]").unwrap_or(rest.len())];
    assert!(
        body.contains("spawn_blocking("),
        "retry_with: kein Blocking-Task"
    );
}
