//! BL13: screen-capture indicator in the bar.
//!
//! Verifies that the compositor writes the capture indicator state to
//! `$XDG_RUNTIME_DIR/sankasi/capture-state` so the bar can poll it.
//! The bar reads this file every 200ms and shows/hides a red dot accordingly.
//!
//! This test checks the compositor-side file write by:
//! 1. Setting up a headless compositor with a known XDG_RUNTIME_DIR
//! 2. Triggering capture state (screenshot notification)
//! 3. Polling the compositor to process the state change
//! 4. Reading the capture-state file and verifying it contains "1"
//! 5. Letting the minimum on-time expire and verifying it returns to "0"

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::time::{Duration, Instant};

fn setup_headless(tag: &str) -> (CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!(
        "sankasi-bl13-{}-{}-{}",
        tag,
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_dir_all(&rt);
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    (state, sock, rt)
}

/// Pump the compositor for a given duration to let it write state files.
fn pump_for(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    duration: Duration,
) {
    let t0 = Instant::now();
    while t0.elapsed() < duration {
        sock.poll_clients(state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
#[serial]
fn bl13_capture_state_file_written_on_screenshot() {
    let (mut state, mut sock, rt) = setup_headless("screenshot");

    // Initially, capture should be inactive
    pump_for(&mut sock, &mut state, Duration::from_millis(50));

    let capture_path = rt.join("sankasi").join("capture-state");
    let initial = std::fs::read_to_string(&capture_path).unwrap_or_default();
    assert_eq!(
        initial.trim(),
        "0",
        "capture state should be '0' initially, got '{}'",
        initial
    );

    // Trigger a screenshot notification — this activates the capture indicator
    // with a minimum on-time of 2 seconds.
    state.privacy_indicators.notify_screenshot();

    // Pump to let the compositor write the updated state file
    pump_for(&mut sock, &mut state, Duration::from_millis(100));

    let active = std::fs::read_to_string(&capture_path).unwrap_or_default();
    assert_eq!(
        active.trim(),
        "1",
        "BL13 FAIL: capture state should be '1' after screenshot notification, got '{}'.\n\
         The bar will not show the red dot during screen capture.",
        active
    );

    // Wait for the minimum on-time to expire (2s + margin)
    std::thread::sleep(Duration::from_millis(2200));
    pump_for(&mut sock, &mut state, Duration::from_millis(100));

    let after_expire = std::fs::read_to_string(&capture_path).unwrap_or_default();
    assert_eq!(
        after_expire.trim(),
        "0",
        "BL13 FAIL: capture state should return to '0' after minimum on-time expires, got '{}'.\n\
         The bar will show a stale red dot after capture ends.",
        after_expire
    );

    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn bl13_capture_state_file_written_on_recording() {
    let (mut state, mut sock, rt) = setup_headless("recording");

    // Initially inactive
    pump_for(&mut sock, &mut state, Duration::from_millis(50));

    let capture_path = rt.join("sankasi").join("capture-state");

    // Simulate recording start via sync(true, false)
    state.privacy_indicators.sync(true, false);
    pump_for(&mut sock, &mut state, Duration::from_millis(100));

    let active = std::fs::read_to_string(&capture_path).unwrap_or_default();
    assert_eq!(
        active.trim(),
        "1",
        "BL13 FAIL: capture state should be '1' during recording, got '{}'",
        active
    );

    // Stop recording
    state.privacy_indicators.sync(false, false);
    // Pump enough for minimum on-time to expire
    std::thread::sleep(Duration::from_millis(2200));
    pump_for(&mut sock, &mut state, Duration::from_millis(100));

    let after_stop = std::fs::read_to_string(&capture_path).unwrap_or_default();
    assert_eq!(
        after_stop.trim(),
        "0",
        "BL13 FAIL: capture state should return to '0' after recording stops, got '{}'",
        after_stop
    );

    let _ = std::fs::remove_dir_all(&rt);
}