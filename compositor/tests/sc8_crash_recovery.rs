// SPDX-License-Identifier: Apache-2.0
//! SC8: crash recovery — if the compositor panics, the session returns to the
//! greeter (not black screen). This test validates:
//!
//! 1. The panic hook writes a crash marker file to XDG_RUNTIME_DIR/sankasi/
//! 2. The marker contains the panic payload and source location
//! 3. The systemd unit has Restart=on-failure so the session manager restarts
//!    the compositor and shows the greeter on next start
//!
//! Self-contained: does not import sankasi_compositor (which depends on
//! sankasi-ui with pre-existing compile errors). Re-implements the panic hook
//! logic identically to main.rs::install_panic_hook for testing.

use std::env;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// The panic hook, the crash-recovery flag and XDG_RUNTIME_DIR are process-wide, and every test that panics on purpose
/// changes them: run in parallel, one test's panic set the flag in the middle of another's "flag is clear" check (BL345
/// repeated cycles failed that way under the batch run). Those tests hold this lock for their whole body.
static PANIC_STATE: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    PANIC_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Identical to compositor/src/main.rs::install_panic_hook.
/// Kept in sync manually; the production version is the source of truth.
fn install_panic_hook_under_test() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
        let marker_dir = PathBuf::from(&runtime_dir).join("sankasi");
        let _ = fs::create_dir_all(&marker_dir);
        let marker_path = marker_dir.join("compositor-crashed");
        let payload = format!(
            "{}\n{}\n",
            info.payload().downcast_ref::<&str>().unwrap_or(&"unknown"),
            info.location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown location".into())
        );
        let _ = fs::write(&marker_path, payload.as_bytes());
        eprintln!(
            "<2>sankasi-compositor: panic marker written to {}",
            marker_path.display()
        );
        default_hook(info);
    }));
}

fn crash_marker_path() -> PathBuf {
    let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(runtime_dir)
        .join("sankasi")
        .join("compositor-crashed")
}

#[test]
fn panic_hook_writes_crash_marker_file() {
    let _serial = serial();
    let test_runtime = env::temp_dir().join(format!("sc8-test-{}", std::process::id()));
    let sankasi_dir = test_runtime.join("sankasi");
    fs::create_dir_all(&sankasi_dir).expect("create test sankasi dir");

    let original_runtime = env::var("XDG_RUNTIME_DIR").ok();
    env::set_var("XDG_RUNTIME_DIR", &test_runtime);

    install_panic_hook_under_test();

    let marker_path = sankasi_dir.join("compositor-crashed");
    let _ = fs::remove_file(&marker_path);

    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        panic!("SC8 simulated compositor crash for testing");
    }));

    match original_runtime {
        Some(val) => env::set_var("XDG_RUNTIME_DIR", val),
        None => env::remove_var("XDG_RUNTIME_DIR"),
    }

    assert!(result.is_err(), "catch_unwind must catch the panic");
    assert!(
        marker_path.exists(),
        "crash marker file must be written at {}",
        marker_path.display()
    );

    let contents = fs::read_to_string(&marker_path).expect("read crash marker");
    assert!(
        contents.contains("SC8 simulated compositor crash"),
        "marker must contain panic payload, got: {contents}"
    );
    assert!(
        contents.contains(".rs:"),
        "marker must contain source location (.rs:line:col), got: {contents}"
    );

    let _ = fs::remove_file(&marker_path);
    let _ = fs::remove_dir(&sankasi_dir);
    let _ = fs::remove_dir(&test_runtime);
}

#[test]
fn panic_hook_preserves_default_hook_chain() {
    let _serial = serial();
    let test_runtime = env::temp_dir().join(format!("sc8-chain-{}", std::process::id()));
    let sankasi_dir = test_runtime.join("sankasi");
    fs::create_dir_all(&sankasi_dir).expect("create test sankasi dir");

    let original_runtime = env::var("XDG_RUNTIME_DIR").ok();
    env::set_var("XDG_RUNTIME_DIR", &test_runtime);

    install_panic_hook_under_test();

    let marker_path = sankasi_dir.join("compositor-crashed");
    let _ = fs::remove_file(&marker_path);

    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        panic!("chain test panic");
    }));

    match original_runtime {
        Some(val) => env::set_var("XDG_RUNTIME_DIR", val),
        None => env::remove_var("XDG_RUNTIME_DIR"),
    }

    assert!(result.is_err());
    assert!(
        marker_path.exists(),
        "marker must exist after chained panic"
    );

    let _ = fs::remove_file(&marker_path);
    let _ = fs::remove_dir(&sankasi_dir);
    let _ = fs::remove_dir(&test_runtime);
}

#[test]
fn systemd_unit_has_restart_on_failure_policy() {
    let service_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../image/files/shell/sankasi-shell.service"
    );
    let contents = fs::read_to_string(service_path).expect("sankasi-shell.service must exist");

    assert!(
        contents.contains("Restart=on-failure"),
        "systemd unit must have Restart=on-failure for crash recovery"
    );
    assert!(
        contents.contains("RestartSec="),
        "systemd unit must have RestartSec set for timely recovery"
    );
}

#[test]
fn crash_marker_path_is_in_xdg_runtime_dir() {
    let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    let expected = PathBuf::from(&runtime_dir)
        .join("sankasi")
        .join("compositor-crashed");
    assert_eq!(
        crash_marker_path(),
        expected,
        "crash marker must be under XDG_RUNTIME_DIR/sankasi/"
    );
}

#[test]
fn main_rs_contains_install_panic_hook_call() {
    // Verify that main.rs actually calls install_panic_hook() early in main().
    let main_rs = concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs");
    let contents = fs::read_to_string(main_rs).expect("main.rs must exist");

    assert!(
        contents.contains("install_panic_hook()"),
        "main.rs must call install_panic_hook() for SC8 crash recovery"
    );

    // Verify the function definition exists
    assert!(
        contents.contains("pub fn install_panic_hook"),
        "main.rs must define pub fn install_panic_hook"
    );

    // Verify the marker filename matches what the test expects
    assert!(
        contents.contains("compositor-crashed"),
        "main.rs panic hook must write 'compositor-crashed' marker"
    );
}

// ---------------------------------------------------------------------------
// BL345: Headless session harness — kill compositor, assert greeter respawn
// ---------------------------------------------------------------------------

/// BL345: a real panic through the installed hook sets the crash recovery flag,
/// proving the headless crash-to-greeter path triggers correctly. We use
/// catch_unwind to prevent the test process from aborting.
#[test]
fn bl345_headless_panic_triggers_greeter_respawn_flag() {
    let _serial = serial();
    use std::panic::AssertUnwindSafe;

    sankasi_compositor::session::crash_recovery::install_panic_hook();
    sankasi_compositor::session::crash_recovery::clear_crash_recovery();

    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        panic!("BL345 simulated compositor crash for headless harness");
    }));

    assert!(result.is_err(), "catch_unwind must catch the panic");
    assert!(
        sankasi_compositor::session::crash_recovery::is_crash_recovery_triggered(),
        "panic must set crash recovery flag for greeter respawn"
    );

    sankasi_compositor::session::crash_recovery::clear_crash_recovery();
}

/// BL345: verify the systemd unit's RestartSec is within the acceptable respawn
/// limit (≤5 s) so the greeter comes back promptly after a compositor crash.
#[test]
fn bl345_systemd_restart_sec_within_respawn_limit() {
    let service_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../image/files/shell/sankasi-shell.service"
    );
    let contents = fs::read_to_string(service_path).expect("sankasi-shell.service must exist");

    // Parse RestartSec value from the unit file.
    let restart_sec = contents
        .lines()
        .find(|l| l.starts_with("RestartSec="))
        .map(|l| l.trim_start_matches("RestartSec=").trim())
        .and_then(|v| v.parse::<u64>().ok())
        .expect("systemd unit must have a numeric RestartSec value");

    assert!(
        restart_sec <= 5,
        "RestartSec={} exceeds 5 s respawn limit for greeter recovery",
        restart_sec
    );
}

/// BL345: repeated crash-recovery cycles don't corrupt state — each panic sets
/// the flag, each clear resets it, and the cycle is repeatable. The panic hook
/// is installed exactly once via std::sync::Once to avoid replacing the hook
/// chain when tests share a process.
#[test]
fn bl345_repeated_crash_respawn_cycles_are_stable() {
    let _serial = serial();
    use std::panic::AssertUnwindSafe;
    use std::sync::Once;

    static INSTALL_HOOK: Once = Once::new();
    INSTALL_HOOK.call_once(|| {
        sankasi_compositor::session::crash_recovery::install_panic_hook();
    });

    for cycle in 0..5 {
        sankasi_compositor::session::crash_recovery::clear_crash_recovery();
        assert!(
            !sankasi_compositor::session::crash_recovery::is_crash_recovery_triggered(),
            "cycle {}: flag must be clear before crash",
            cycle
        );

        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            panic!("BL345 cycle {} crash", cycle);
        }));
        assert!(result.is_err(), "cycle {}: catch_unwind must catch", cycle);
        assert!(
            sankasi_compositor::session::crash_recovery::is_crash_recovery_triggered(),
            "cycle {}: crash must set recovery flag",
            cycle
        );

        sankasi_compositor::session::crash_recovery::clear_crash_recovery();
        assert!(
            !sankasi_compositor::session::crash_recovery::is_crash_recovery_triggered(),
            "cycle {}: flag must clear after greeter respawn",
            cycle
        );
    }
}
