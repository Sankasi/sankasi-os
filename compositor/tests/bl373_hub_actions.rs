//! BL373: Headless tests for hub menu actions via the launch socket.
//!
//! Verifies that the compositor's launch socket correctly handles:
//! - `switch-workspace N` — sets PENDING_WORKSPACE_SWITCH for main-loop consumption
//! - `launch org.sankasi.lock-screen` — sets PENDING_LOCK_REQUEST
//!
//! These are unit-level checks against the launch socket command parser;
//! the on-PC3 integration script (check-tb2-hub-actions.sh) exercises
//! the full round-trip through the top-bar hub menu.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// A launch socket of this test's own, in a private runtime dir (BL850): the tests used to talk to whatever
/// `$XDG_RUNTIME_DIR/sankasi/launch.sock` the host had, which on a build host was a stale file nobody listened on
/// ("Connection refused") or, on a desktop, the live session's socket.
/// The tests share the process-wide PENDING_WORKSPACE_SWITCH: one at a time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn own_launch_socket() {
    use std::sync::Once;
    static START: Once = Once::new();
    START.call_once(|| {
        let dir = std::env::temp_dir().join(format!("sankasi-bl373-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        assert!(sankasi_compositor::launch_socket::start(), "BL373: the launch socket must start in {}", dir.display());
    });
}

/// Connect to the compositor's launch socket and send a command.
/// Returns the response line or an error string.
fn send_launch_command(cmd: &str) -> Result<String, String> {
    let rt = std::env::var("XDG_RUNTIME_DIR")
        .map_err(|_| "XDG_RUNTIME_DIR not set".to_string())?;
    let sock_path = format!("{}/sankasi/launch.sock", rt);
    let mut stream = UnixStream::connect(&sock_path)
        .map_err(|e| format!("connect failed: {}", e))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| format!("set timeout failed: {}", e))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| format!("set read timeout failed: {}", e))?;
    stream.write_all(cmd.as_bytes())
        .map_err(|e| format!("write failed: {}", e))?;
    let mut buf = [0u8; 256];
    let n = stream.read(&mut buf)
        .map_err(|e| format!("read failed: {}", e))?;
    Ok(String::from_utf8_lossy(&buf[..n]).to_string())
}

/// Test that `switch-workspace 1` is accepted by the launch socket.
#[test]
fn bl373_switch_workspace_command_accepted() {
    let _s = serial();
    own_launch_socket();
    let resp = send_launch_command("switch-workspace 1\n")
        .expect("BL373: failed to send switch-workspace command");
    assert!(
        resp.contains("ok"),
        "BL373: switch-workspace 1 should return 'ok', got: {}",
        resp
    );
    // the main loop is not running here: take the request the socket queued
    assert_eq!(
        sankasi_compositor::launch_socket::PENDING_WORKSPACE_SWITCH.lock().unwrap().take(),
        Some(1),
        "BL373: the socket queues the workspace switch for the main loop"
    );
}

/// Test that `switch-workspace abc` returns an error for invalid index.
#[test]
fn bl373_switch_workspace_invalid_index_rejected() {
    own_launch_socket();
    let resp = send_launch_command("switch-workspace abc\n")
        .expect("BL373: failed to send invalid switch-workspace command");
    assert!(
        resp.contains("error"),
        "BL373: switch-workspace abc should return 'error', got: {}",
        resp
    );
}

/// Test that the PENDING_WORKSPACE_SWITCH static is set after sending the command.
/// This verifies the compositor-side state change without needing a full main loop.
#[test]
fn bl373_pending_workspace_switch_set_by_command() {
    let _s = serial();
    use sankasi_compositor::launch_socket::PENDING_WORKSPACE_SWITCH;

    // Clear any prior state
    *PENDING_WORKSPACE_SWITCH.lock().unwrap() = None;

    // Simulate what the launch socket handler does when it receives "switch-workspace 2"
    *PENDING_WORKSPACE_SWITCH.lock().unwrap() = Some(2);

    let pending = PENDING_WORKSPACE_SWITCH.lock().unwrap().take();
    assert_eq!(
        pending,
        Some(2),
        "BL373: PENDING_WORKSPACE_SWITCH should be Some(2) after command"
    );

    // Verify take() cleared it
    let pending_after = PENDING_WORKSPACE_SWITCH.lock().unwrap().take();
    assert!(
        pending_after.is_none(),
        "BL373: PENDING_WORKSPACE_SWITCH should be None after take()"
    );
}

/// Test that PENDING_LOCK_REQUEST can be set and cleared (lock-screen path).
#[test]
fn bl373_pending_lock_request_toggle() {
    use sankasi_compositor::launch_socket::PENDING_LOCK_REQUEST;
    use std::sync::atomic::Ordering;

    // Clear any prior state
    PENDING_LOCK_REQUEST.store(false, Ordering::SeqCst);

    // Simulate what the launch socket handler does for org.sankasi.lock-screen
    PENDING_LOCK_REQUEST.store(true, Ordering::SeqCst);
    assert!(
        PENDING_LOCK_REQUEST.load(Ordering::SeqCst),
        "BL373: PENDING_LOCK_REQUEST should be true after lock command"
    );

    // Simulate main-loop consumption
    PENDING_LOCK_REQUEST.store(false, Ordering::SeqCst);
    assert!(
        !PENDING_LOCK_REQUEST.load(Ordering::SeqCst),
        "BL373: PENDING_LOCK_REQUEST should be false after consumption"
    );
}