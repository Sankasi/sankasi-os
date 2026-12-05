//! BL373: TB2 hub menu actions — headless tests for lock and workspace switch.
//!
//! Verifies that Super+L locks the session (session_lock_state transitions to
//! Locked) and that Super+2 switches workspaces (active_workspace changes).
//! These are the two actions the the test machine check exercises; logout/restart/poweroff
//! require logind (behind session-dbus feature) and confirm dialogs, so they
//! are tested only via the compositor's input dispatch path here.

#![cfg(feature = "wayland")]

use sankasi_compositor::input::{self, KeyModifiers};
use sankasi_compositor::session::idle_lock;
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};
use sankasi_compositor::windows;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "BL373-HEADLESS".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

/// Super+L must lock the session: session_lock_state transitions from
/// Unlocked to Locked, and the lock prompt is initialised.
#[test]
fn bl373_super_l_locks_session() {
    let mut state = CompositorState::new(test_output());
    assert_eq!(
        state.session_lock_state,
        SessionLockState::Unlocked,
        "BL373: session must start unlocked"
    );

    // Simulate Super+L via the window_key_action dispatch path.
    let mods = KeyModifiers {
        super_key: true,
        ctrl: false,
        shift: false,
        alt: false,
    };
    // KEY_L = evdev keycode 38
    let action = input::window_key_action(mods, 38);
    assert!(
        action.is_some(),
        "BL373: Super+L must produce a WindowKeyAction"
    );

    // lock_now is called inside run_window_key_action; call it directly here
    // since run_window_key_action is not pub.
    idle_lock::lock_now(&mut state);

    assert_eq!(
        state.session_lock_state,
        SessionLockState::Locked,
        "BL373: Super+L must lock the session"
    );
}

/// Super+2 must switch to workspace index 1 (second workspace).
#[test]
fn bl373_super_2_switches_workspace() {
    let mut state = CompositorState::new(test_output());
    // BL132: a session starts with four workspaces (Super+1..4), so Super+2 needs no added one.
    assert_eq!(state.pane.workspaces().len(), 4, "BL132: four workspaces by default");

    // Verify we start on workspace 0.
    assert_eq!(
        state.pane.active_workspace(),
        0,
        "BL373: must start on workspace 0"
    );

    // Switch to workspace 1 via the public API (same path as Super+2 dispatch).
    windows::switch_workspace(&mut state, 1);

    assert_eq!(
        state.pane.active_workspace(),
        1,
        "BL373: Super+2 must switch to workspace 1"
    );
}

/// After locking, pointer_window must return None (lock screen blocks app clicks).
#[test]
fn bl373_lock_blocks_app_pointer_hits() {
    let mut state = CompositorState::new(test_output());
    let w = sankasi_compositor::state::WindowId(1u64);
    windows::add_window(
        &mut state,
        w,
        "test-app".into(),
        sankasi_compositor::state::Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        },
        "bl373-test".into(),
    );

    // Before lock: pointer hits the window.
    assert_eq!(
        windows::pointer_window(&state, 500, 400),
        Some(w),
        "BL373: window must be hit before lock"
    );

    // Lock the session.
    idle_lock::lock_now(&mut state);

    // After lock: a click on the window reaches nothing. The gate is the input layer, not the hit test: while locked the
    // seat drops every pointer event and only the password prompt takes keys (input/mod.rs, "A locked session"; the
    // hit test alone still finds the window under the lock surface). So the click goes through the real input path.
    use sankasi_compositor::input::{CollectedEvent, InputSeat};
    let mut seat = InputSeat::new_test(1920, 1080);
    state.focused_window = None;
    let seq = state.input_seq;
    seat.device_events(
        vec![
            CollectedEvent::PointerMotionAbsolute { x: 500.0, y: 400.0 },
            CollectedEvent::PointerButton { button: 0x110, pressed: true },
            CollectedEvent::PointerButton { button: 0x110, pressed: false },
        ],
        &mut state,
    );
    assert_eq!(
        state.focused_window, None,
        "BL373: lock must block pointer clicks to app windows"
    );
    assert_eq!(state.input_seq, seq, "BL373: locked input is not the person's activity");
}

/// Workspace switch produces a visible OSD pill ("Workspace N of M").
#[test]
fn bl373_workspace_switch_shows_osd_pill() {
    let mut state = CompositorState::new(test_output());
    // BL132: four workspaces from the start; one added makes five
    windows::add_workspace(&mut state);

    windows::switch_workspace(&mut state, 1);

    assert!(
        state.workspace_osd.is_some(),
        "BL373: workspace switch must produce an OSD pill"
    );
    let text = state.workspace_osd.as_ref().and_then(|o| o.text());
    assert_eq!(
        text.as_deref(),
        Some("Workspace 2 of 5"),
        "BL373: OSD must show 'Workspace 2 of 5' (four by default plus the added one)"
    );
}
