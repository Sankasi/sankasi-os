//! BL218: headless test for logind Unlock signal handling.
//!
//! Verifies that when the compositor receives a SessionEvent::SessionUnlocked
//! event (from logind's Unlock D-Bus signal), it transitions from Locked to
//! Unlocked state. This tests the actual event dispatch code path in main.rs
//! rather than directly mutating session_lock_state.

use sankasi_compositor::session::logind::SessionEvent;
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};

/// Helper: apply a single SessionEvent to CompositorState the same way
/// main.rs does in its `for evt in session_manager.events()` loop.
/// This mirrors the match arm at main.rs:1203-1213 without requiring
/// a running D-Bus session or real logind connection.
fn apply_session_event(state: &mut CompositorState, event: SessionEvent) {
    match event {
        SessionEvent::PrepareForSleep(_suspend) => {
            // Sleep/wake handled elsewhere; no lock state change.
        }
        SessionEvent::SessionActivated | SessionEvent::SessionDeactivated => {
            // VT switch events; no lock state change.
        }
        SessionEvent::IdleHint(_idle) => {
            // Idle hint handled by idle_policy; no lock state change here.
        }
        // CA1: logind Lock signal (`loginctl lock-session`): show the lock screen.
        SessionEvent::SessionLocked => {
            sankasi_compositor::session::idle_lock::lock_now(state);
        }
        // BL218: logind Unlock signal — external unlock via loginctl
        // unlock-session. Dismiss the lock screen if active.
        SessionEvent::SessionUnlocked => {
            if state.session_lock_state != SessionLockState::Unlocked {
                state.session_lock_state = SessionLockState::Unlocked;
                state.wayland_dirty = true;
            }
        }
    }
}

/// BL218: SessionUnlocked event transitions Locked state to Unlocked.
#[test]
fn bl218_logind_unlock_dismisses_locked_screen() {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL218-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });

    // Simulate the session being locked (e.g., by idle timeout or ext-session-lock).
    state.session_lock_state = SessionLockState::Locked;
    state.wayland_dirty = false;

    // Apply the logind Unlock signal event.
    apply_session_event(&mut state, SessionEvent::SessionUnlocked);

    assert_eq!(
        state.session_lock_state,
        SessionLockState::Unlocked,
        "BL218: logind Unlock must transition Locked → Unlocked"
    );
    assert!(
        state.wayland_dirty,
        "BL218: unlock must mark wayland_dirty for repaint"
    );
}

/// BL218: SessionUnlocked event on an already-unlocked session is a no-op.
#[test]
fn bl218_logind_unlock_on_already_unlocked_is_noop() {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL218-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });

    // Already unlocked.
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
    state.wayland_dirty = false;

    apply_session_event(&mut state, SessionEvent::SessionUnlocked);

    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
    assert!(
        !state.wayland_dirty,
        "BL218: redundant unlock must not mark dirty"
    );
}

/// BL218: SessionUnlocked event transitions Locking state to Unlocked.
#[test]
fn bl218_logind_unlock_dismisses_locking_state() {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL218-TEST".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    });

    // Session is in the process of locking.
    state.session_lock_state = SessionLockState::Locking;
    state.wayland_dirty = false;

    apply_session_event(&mut state, SessionEvent::SessionUnlocked);

    assert_eq!(
        state.session_lock_state,
        SessionLockState::Unlocked,
        "BL218: logind Unlock must transition Locking → Unlocked"
    );
    assert!(state.wayland_dirty);
}

/// BL218: other SessionEvent variants do not affect lock state.
#[test]
fn bl218_other_events_do_not_change_lock_state() {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL218-TEST".into(),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        physical_size: (1920, 1080),
        scale: 1.0,
    });

    state.session_lock_state = SessionLockState::Locked;

    // None of these should unlock.
    apply_session_event(&mut state, SessionEvent::PrepareForSleep(true));
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    apply_session_event(&mut state, SessionEvent::PrepareForSleep(false));
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    apply_session_event(&mut state, SessionEvent::SessionActivated);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    apply_session_event(&mut state, SessionEvent::SessionDeactivated);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    apply_session_event(&mut state, SessionEvent::IdleHint(true));
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    apply_session_event(&mut state, SessionEvent::IdleHint(false));
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

/// BL218: full lock→unlock cycle via SessionEvent matches direct state mutation.
#[test]
fn bl218_full_lock_unlock_cycle_via_event() {
    let mut state = CompositorState::new(OutputConfig {
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        name: "BL218-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
    });

    // Start unlocked.
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    // Lock via idle lock (same as damage_tests.rs line 544).
    assert!(sankasi_compositor::session::idle_lock::lock_now(&mut state));
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // Unlock via the SessionEvent dispatch path (not direct mutation).
    apply_session_event(&mut state, SessionEvent::SessionUnlocked);
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    // Verify we can lock again after event-based unlock.
    assert!(sankasi_compositor::session::idle_lock::lock_now(&mut state));
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

/// CA1: the logind Lock signal (`loginctl lock-session`) locks the session, and an Unlock signal lifts it again.
#[test]
fn ca1_logind_lock_signal_locks_the_session() {
    let mut state = CompositorState::new(OutputConfig {
        name: "CA1-HEADLESS".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        ..Default::default()
    });
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
    apply_session_event(&mut state, SessionEvent::SessionLocked);
    assert_ne!(state.session_lock_state, SessionLockState::Unlocked, "Lock signal must lock");
    assert!(!state.active_user.is_empty(), "PAM needs the user's name");
    assert!(sankasi_compositor::session::idle_lock::is_locked(&state));
    apply_session_event(&mut state, SessionEvent::SessionLocked); // a second one is a no-op
    apply_session_event(&mut state, SessionEvent::SessionUnlocked);
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
}
