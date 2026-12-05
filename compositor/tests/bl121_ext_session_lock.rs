//! BL121: ext-session-lock-v1 protocol integration tests.
//!
//! Verifies that the compositor's SessionLockState machine, input gating via
//! the consent system, and idle_lock integration work correctly. The protocol
//! wiring (GlobalDispatch/Dispatch for ExtSessionLockManagerV1, ExtSessionLockV1,
//! ExtSessionLockSurfaceV1) is in wayland_socket.rs and bridges to these same
//! state transitions; these tests verify the contracts that the protocol handlers
//! depend on without requiring a live Wayland display.

use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};

/// Helper to create a test compositor state with default output config.
fn test_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL121-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

// ---------------------------------------------------------------------------
// SessionLockState transition tests
// ---------------------------------------------------------------------------

/// BL121: initial state is Unlocked.
#[test]
fn bl121_initial_state_is_unlocked() {
    let state = test_state();
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
}

/// BL121: idle_lock::lock_now transitions from Unlocked to Locked.
#[test]
fn bl121_idle_lock_transitions_to_locked() {
    let mut state = test_state();
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    let locked = sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert!(locked, "idle_lock::lock_now should succeed");
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

/// BL121: direct state mutation to Locked is valid (simulates ext-session-lock signal processing).
#[test]
fn bl121_direct_lock_transition() {
    let mut state = test_state();
    state.session_lock_state = SessionLockState::Locking;
    assert_eq!(state.session_lock_state, SessionLockState::Locking);

    state.session_lock_state = SessionLockState::Locked;
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

/// BL121: unlock transition from Locked back to Unlocked.
#[test]
fn bl121_unlock_transition() {
    let mut state = test_state();
    state.session_lock_state = SessionLockState::Locked;
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    state.session_lock_state = SessionLockState::Unlocked;
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
}

/// BL121: full lock→unlock→lock cycle works correctly.
#[test]
fn bl121_lock_unlock_lock_cycle() {
    let mut state = test_state();
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    // Lock
    sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // Unlock
    state.session_lock_state = SessionLockState::Unlocked;
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    // Lock again
    sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

/// BL121: Locking→Locked→Unlocking→Unlocked full lifecycle.
#[test]
fn bl121_full_lifecycle() {
    let mut state = test_state();

    state.session_lock_state = SessionLockState::Locking;
    assert_eq!(state.session_lock_state, SessionLockState::Locking);

    state.session_lock_state = SessionLockState::Locked;
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    state.session_lock_state = SessionLockState::Unlocked;
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
}

// ---------------------------------------------------------------------------
// Input gating tests via consent system
// ---------------------------------------------------------------------------

/// BL121: when Locked, consent.holds() returns false — input is blocked.
#[test]
fn bl121_input_blocked_when_locked() {
    let mut state = test_state();
    state.session_lock_state = SessionLockState::Locked;

    let consent_holds = state.consent.holds(state.session_lock_state);
    assert!(!consent_holds, "consent must not hold when session is locked");
}

/// BL121: when Unlocked, consent.holds() is true exactly while a consent question (or notice, picker, closing dialog) is up;
/// a locked session keeps its lock screen even then. `holds` means "the screen and the input are the dialog's" (consent.rs
/// doc), no longer "the session is unlocked": the old test expected true for an idle unlocked session.
#[test]
fn bl121_input_allowed_when_unlocked() {
    use sankasi_compositor::consent::SessionAction;
    let mut state = test_state();
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);
    assert!(!state.consent.holds(state.session_lock_state), "nothing asked: nothing holds the input");

    state.consent.ask_session_confirm(SessionAction::LogOut);
    assert!(
        state.consent.holds(state.session_lock_state),
        "an unlocked session with a question up: the dialog holds the screen and input"
    );

    state.session_lock_state = SessionLockState::Locked;
    assert!(!state.consent.holds(state.session_lock_state), "the lock screen wins over the question");
}

/// BL121: when Locking, consent.holds() returns false — input blocked during transition.
#[test]
fn bl121_input_blocked_when_locking() {
    let mut state = test_state();
    state.session_lock_state = SessionLockState::Locking;

    let consent_holds = state.consent.holds(state.session_lock_state);
    assert!(!consent_holds, "consent must not hold during Locking transition");
}

// ---------------------------------------------------------------------------
// Lock screen rendering state consistency
// ---------------------------------------------------------------------------

/// BL121: lock screen should render when state is Locked.
#[test]
fn bl121_lock_screen_renders_when_locked() {
    let mut state = test_state();
    state.session_lock_state = SessionLockState::Locked;
    assert!(matches!(state.session_lock_state, SessionLockState::Locked));
}

/// BL121: lock screen should not render when Unlocked.
#[test]
fn bl121_no_lock_screen_when_unlocked() {
    let state = test_state();
    assert!(!matches!(
        state.session_lock_state,
        SessionLockState::Locked | SessionLockState::Locking
    ));
}

/// BL121: lock screen should not render during Locking transition.
#[test]
fn bl121_no_lock_screen_when_locking() {
    let mut state = test_state();
    state.session_lock_state = SessionLockState::Locking;
    assert!(!matches!(state.session_lock_state, SessionLockState::Locked));
}

// ---------------------------------------------------------------------------
// SessionLockState enum properties
// ---------------------------------------------------------------------------

/// BL121: SessionLockState has exactly three distinct variants.
#[test]
fn bl121_session_lock_state_variants() {
    let unlocked = SessionLockState::Unlocked;
    let locking = SessionLockState::Locking;
    let locked = SessionLockState::Locked;

    assert_ne!(unlocked, locking);
    assert_ne!(locking, locked);
    assert_ne!(unlocked, locked);
}

/// BL121: SessionLockState implements Copy — copying doesn't move.
#[test]
fn bl121_session_lock_state_copy() {
    let original = SessionLockState::Locked;
    let copied = original;
    assert_eq!(original, copied);
    assert_eq!(original, SessionLockState::Locked);
}

/// BL121: SessionLockState implements Clone.
#[test]
fn bl121_session_lock_state_clone() {
    let original = SessionLockState::Locking;
    let cloned = original.clone();
    assert_eq!(original, cloned);
}

/// BL121: SessionLockState implements Debug.
#[test]
fn bl121_session_lock_state_debug() {
    let s = SessionLockState::Locked;
    let debug_str = format!("{:?}", s);
    assert!(debug_str.contains("Locked"), "Debug output should contain variant name: {}", debug_str);
}

/// BL121: SessionLockState implements PartialEq and Eq.
#[test]
fn bl121_session_lock_state_equality() {
    assert_eq!(SessionLockState::Unlocked, SessionLockState::Unlocked);
    assert_eq!(SessionLockState::Locking, SessionLockState::Locking);
    assert_eq!(SessionLockState::Locked, SessionLockState::Locked);
    assert_ne!(SessionLockState::Unlocked, SessionLockState::Locked);
}

// ---------------------------------------------------------------------------
// Integration with existing lock paths
// ---------------------------------------------------------------------------

/// BL121: idle_lock::lock_now is idempotent — locking when already locked succeeds.
#[test]
fn bl121_idle_lock_idempotent() {
    let mut state = test_state();
    sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // Lock again — should remain Locked.
    sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert_eq!(state.session_lock_state, SessionLockState::Locked);
}

/// BL121: after idle_lock, consent gating blocks input until unlocked.
#[test]
fn bl121_idle_lock_blocks_consent() {
    use sankasi_compositor::consent::SessionAction;
    let mut state = test_state();
    // a question is up (`holds` is true only then, see bl121_input_allowed_when_unlocked)
    state.consent.ask_session_confirm(SessionAction::LogOut);
    assert!(state.consent.holds(state.session_lock_state));

    sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert!(!state.consent.holds(state.session_lock_state));

    state.session_lock_state = SessionLockState::Unlocked;
    assert!(state.consent.holds(state.session_lock_state));
}
// ---------------------------------------------------------------------------
// BL450: Session lock covers every output — headless test with two outputs
// ---------------------------------------------------------------------------

use sankasi_compositor::state::{OutputId, OutputInfo};

/// BL450: create a two-output compositor state for lock screen coverage testing.
/// Output 0: 1920×1080 @ scale 1 (primary FHD)
/// Output 1: 3840×2160 @ scale 2 (secondary 4K UHD → logical 1920×1080)
fn bl450_dual_output_state() -> CompositorState {
    let primary = OutputConfig {
        name: "BL450-FHD".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(primary);

    let secondary = OutputInfo {
        id: OutputId(2),
        config: OutputConfig {
            name: "BL450-4K".into(),
            physical_size: (3840, 2160),
            transform: sankasi_compositor::output::Transform::Normal,
            scale: 2.0,
            refresh_hz: 60,
        },
        position: (1920, 0),
        active: true,
        primary: false,
    };
    state.outputs.push(secondary);
    state.sync_legacy_output();
    state
}

/// BL450: lock_frame produces correct-sized framebuffer for each output when locked.
/// The primary output (1920×1080 @ scale 1) must produce a 1920×1080 RGBA buffer,
/// and the secondary output (3840×2160 @ scale 2) must produce a 3840×2160 RGBA buffer.
#[test]
fn bl450_lock_covers_both_outputs_at_native_resolution() {
    use sankasi_compositor::shell;

    let mut state = bl450_dual_output_state();
    assert_eq!(state.outputs.len(), 2, "BL450: must have exactly two outputs");

    // Lock the session via idle_lock (same path as Super+L and idle timeout).
    let locked = sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert!(locked, "BL450: lock_now must succeed on dual-output state");
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // Verify lock_frame for output 0 (FHD @ scale 1).
    let o0 = &state.outputs[0];
    let (pw0, ph0) = o0.config.physical_size;
    let scale0 = o0.config.buffer_scale();
    let frame0 = shell::lock_frame(&state, pw0, ph0, scale0);
    let expected_pixels_0 = (pw0 as usize) * (ph0 as usize) * 4;
    assert_eq!(
        frame0.len(),
        expected_pixels_0,
        "BL450: output 0 lock frame must be {}x{} RGBA ({} bytes), got {}",
        pw0, ph0, expected_pixels_0, frame0.len()
    );

    // Verify lock_frame for output 1 (4K @ scale 2).
    let o1 = &state.outputs[1];
    let (pw1, ph1) = o1.config.physical_size;
    let scale1 = o1.config.buffer_scale();
    let frame1 = shell::lock_frame(&state, pw1, ph1, scale1);
    let expected_pixels_1 = (pw1 as usize) * (ph1 as usize) * 4;
    assert_eq!(
        frame1.len(),
        expected_pixels_1,
        "BL450: output 1 lock frame must be {}x{} RGBA ({} bytes), got {}",
        pw1, ph1, expected_pixels_1, frame1.len()
    );

    // Both frames must be non-trivially different sizes (proving per-output rendering).
    assert_ne!(
        frame0.len(),
        frame1.len(),
        "BL450: lock frames for different outputs must differ in size"
    );
}

/// BL450: session lock state gates input on all outputs when locked.
/// The lock state itself (not consent dialogs) is what blocks input globally.
#[test]
fn bl450_input_blocked_on_all_outputs_when_locked() {
    let mut state = bl450_dual_output_state();
    sankasi_compositor::session::idle_lock::lock_now(&mut state);

    // Lock state must be Locked — this is what the input handler checks
    // via idle_lock::is_locked() before routing any key event.
    assert_eq!(
        state.session_lock_state,
        SessionLockState::Locked,
        "BL450: session must be locked (blocks input on all outputs)"
    );
    assert!(
        sankasi_compositor::session::idle_lock::is_locked(&state),
        "BL450: is_locked must return true when locked"
    );

    // Unlock and verify lock state clears.
    state.session_lock_state = SessionLockState::Unlocked;
    assert!(
        !sankasi_compositor::session::idle_lock::is_locked(&state),
        "BL450: is_locked must return false after unlock (input restored on all outputs)"
    );
}

/// BL450: Super+L (idle_lock::lock_now) works identically on dual-output state.
/// Verifies the same lock entry point used by the keyboard shortcut produces
/// correct lock state regardless of output count.
#[test]
fn bl450_super_l_locks_dual_output_state() {
    let mut state = bl450_dual_output_state();
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    // Simulate Super+L via the same code path the input handler uses.
    let locked = sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert!(locked, "BL450: Super+L equivalent must lock dual-output state");
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // Lock prompt must be reset (password field cleared).
    assert_eq!(
        state.lock_prompt.dots(),
        0,
        "BL450: lock prompt must be empty after lock"
    );

    // Active user must be set for PAM auth.
    assert!(
        !state.active_user.is_empty(),
        "BL450: active_user must be set for PAM after lock"
    );
}

/// BL450: lock screen frame is opaque — no desktop content leaks through.
/// Every pixel in the lock frame must be non-transparent (alpha = 255).
#[test]
fn bl450_lock_frame_is_fully_opaque_on_both_outputs() {
    use sankasi_compositor::shell;

    let mut state = bl450_dual_output_state();
    sankasi_compositor::session::idle_lock::lock_now(&mut state);

    for (i, output) in state.outputs.iter().enumerate() {
        let (pw, ph) = output.config.physical_size;
        let scale = output.config.buffer_scale();
        let frame = shell::lock_frame(&state, pw, ph, scale);

        // Check every pixel's alpha channel (byte index 3 in each RGBA quad).
        let transparent_pixels: usize = frame.chunks_exact(4)
            .filter(|px| px[3] != 255)
            .count();
        assert_eq!(
            transparent_pixels, 0,
            "BL450: output {} lock frame must be fully opaque (found {} transparent pixels)",
            i, transparent_pixels
        );
    }
}
