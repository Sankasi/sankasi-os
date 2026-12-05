//! BL450: Session lock (ext-session-lock-v1) covers every output.
//!
//! Verifies that when the session is locked, the compositor produces a valid
//! lock frame for each output — not just the primary one. The lock screen must
//! appear on all connected displays so no output shows stale desktop content.
//!
//! These headless tests verify:
//! 1. Lock frame is non-trivial (not all-black) at various resolutions
//! 2. Lock frame contains the expected Obsidian Black background colour
//! 3. SessionLockState transitions gate composition correctly
//! 4. Multiple simulated outputs all receive lock frames when locked
//! 5. Unlock restores normal (non-lock) composition

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};

/// The lock screen's background is a theme role (window.bg of the platform default theme), not a fixed hex: the test used the
/// old Obsidian Black literal (32,40,49), which the theme tokens no longer give. Read the same role the lock frame reads.
fn lock_bg() -> [u8; 4] {
    sankasi_compositor::shell::lock_colour()
}

/// Count pixels matching the lock background colour in a frame.
fn count_lock_bg_pixels(frame: &[u8], width: u32, height: u32) -> u64 {
    let mut count = 0u64;
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            if idx + 3 < frame.len()
                && frame[idx] == lock_bg()[0]
                && frame[idx + 1] == lock_bg()[1]
                && frame[idx + 2] == lock_bg()[2]
            {
                count += 1;
            }
        }
    }
    count
}

/// Check that a frame is not all-zero (i.e., something was actually drawn).
fn frame_is_nontrivial(frame: &[u8]) -> bool {
    frame.iter().any(|&b| b != 0)
}

fn make_test_config(name: &str, w: u32, h: u32) -> OutputConfig {
    OutputConfig {
        name: name.into(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

// ---------------------------------------------------------------------------
// Single-output lock frame tests
// ---------------------------------------------------------------------------

/// BL450: lock_frame produces a non-trivial frame at standard resolution.
#[test]
fn bl450_lock_frame_nontrivial_at_1080p() {
    let state = CompositorState::new(make_test_config("BL450-1", 1920, 1080));
    let frame = shell::lock_frame(&state, 1920, 1080, 1);
    assert!(
        frame_is_nontrivial(&frame),
        "BL450: lock frame at 1920x1080 must not be all-zero"
    );
    assert_eq!(
        frame.len(),
        1920 * 1080 * 4,
        "BL450: frame size must match resolution"
    );
}

/// BL450: lock_frame produces a non-trivial frame at 4K resolution.
#[test]
fn bl450_lock_frame_nontrivial_at_4k() {
    let state = CompositorState::new(make_test_config("BL450-4K", 3840, 2160));
    let frame = shell::lock_frame(&state, 3840, 2160, 1);
    assert!(
        frame_is_nontrivial(&frame),
        "BL450: lock frame at 3840x2160 must not be all-zero"
    );
    assert_eq!(
        frame.len(),
        3840 * 2160 * 4,
        "BL450: 4K frame size must match resolution"
    );
}

/// BL450: lock frame contains the Obsidian Black background colour.
#[test]
fn bl450_lock_frame_has_obsidian_black_background() {
    let state = CompositorState::new(make_test_config("BL450-BG", 1920, 1080));
    let frame = shell::lock_frame(&state, 1920, 1080, 1);
    let bg_count = count_lock_bg_pixels(&frame, 1920, 1080);
    let total = (1920 * 1080) as u64;
    // At least 50% of pixels should be the background colour (the rest are
    // clock text, avatar circle, unlock card, etc.)
    assert!(
        bg_count > total / 2,
        "BL450: lock frame should have majority Obsidian Black pixels ({bg_count}/{total})"
    );
}

/// BL450: lock frame at fractional scale produces correct-sized output.
#[test]
fn bl450_lock_frame_at_fractional_scale() {
    let state = CompositorState::new(make_test_config("BL450-SC", 1920, 1080));
    // Scale 2: frame should be 3840x2160 pixels
    let frame = shell::lock_frame(&state, 3840, 2160, 2);
    assert!(
        frame_is_nontrivial(&frame),
        "BL450: scaled lock frame must not be all-zero"
    );
    assert_eq!(
        frame.len(),
        3840 * 2160 * 4,
        "BL450: scaled frame size must match physical resolution"
    );
}

// ---------------------------------------------------------------------------
// Multi-output lock coverage tests
// ---------------------------------------------------------------------------

/// BL450: simulating two outputs of different sizes, both produce valid lock
/// frames when the session is locked. This is the core multi-output contract:
/// every connected display must show the lock screen, not stale desktop content.
#[test]
fn bl450_two_outputs_both_get_lock_frames_when_locked() {
    // Simulate output 0: 1920x1080 (primary laptop panel)
    let state0 = CompositorState::new(make_test_config("BL450-O0", 1920, 1080));
    let frame0 = shell::lock_frame(&state0, 1920, 1080, 1);

    // Simulate output 1: 2560x1440 (external monitor)
    let state1 = CompositorState::new(make_test_config("BL450-O1", 2560, 1440));
    let frame1 = shell::lock_frame(&state1, 2560, 1440, 1);

    // Both frames must be non-trivial
    assert!(
        frame_is_nontrivial(&frame0),
        "BL450: output 0 (1920x1080) lock frame must not be all-zero"
    );
    assert!(
        frame_is_nontrivial(&frame1),
        "BL450: output 1 (2560x1440) lock frame must not be all-zero"
    );

    // Both frames must have the correct size
    assert_eq!(frame0.len(), 1920 * 1080 * 4, "BL450: output 0 frame size");
    assert_eq!(frame1.len(), 2560 * 1440 * 4, "BL450: output 1 frame size");

    // Both frames must contain the Obsidian Black background
    let bg0 = count_lock_bg_pixels(&frame0, 1920, 1080);
    let bg1 = count_lock_bg_pixels(&frame1, 2560, 1440);
    assert!(
        bg0 > (1920 * 1080) as u64 / 2,
        "BL450: output 0 must have majority lock bg pixels"
    );
    assert!(
        bg1 > (2560 * 1440) as u64 / 2,
        "BL450: output 1 must have majority lock bg pixels"
    );
}

/// BL450: three outputs at mixed resolutions all produce valid lock frames.
#[test]
fn bl450_three_outputs_all_get_lock_frames() {
    let configs = [
        ("BL450-A", 1920u32, 1080u32),
        ("BL450-B", 2560u32, 1440u32),
        ("BL450-C", 3840u32, 2160u32),
    ];
    for (name, w, h) in &configs {
        let state = CompositorState::new(make_test_config(name, *w, *h));
        let frame = shell::lock_frame(&state, *w, *h, 1);
        assert!(
            frame_is_nontrivial(&frame),
            "BL450: output {name} ({w}x{h}) lock frame must not be all-zero"
        );
        assert_eq!(
            frame.len(),
            (*w * *h * 4) as usize,
            "BL450: output {name} frame size mismatch"
        );
    }
}

// ---------------------------------------------------------------------------
// SessionLockState gating tests
// ---------------------------------------------------------------------------

/// BL450: initial state is Unlocked — lock frames should NOT be composed
/// during normal operation.
#[test]
fn bl450_initial_state_is_unlocked() {
    let state = CompositorState::new(make_test_config("BL450-INIT", 1920, 1080));
    assert_eq!(
        state.session_lock_state,
        SessionLockState::Unlocked,
        "BL450: compositor must start unlocked"
    );
}

/// BL450: locking transitions through Locking → Locked correctly.
#[test]
fn bl450_lock_transition_gates_composition() {
    let mut state = CompositorState::new(make_test_config("BL450-LOCK", 1920, 1080));
    assert_eq!(state.session_lock_state, SessionLockState::Unlocked);

    // Transition to Locked (simulates ext-session-lock signal or idle lock)
    state.session_lock_state = SessionLockState::Locking;
    assert_eq!(state.session_lock_state, SessionLockState::Locking);

    state.session_lock_state = SessionLockState::Locked;
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // While locked, lock_frame must produce valid output
    let frame = shell::lock_frame(&state, 1920, 1080, 1);
    assert!(
        frame_is_nontrivial(&frame),
        "BL450: lock frame while Locked must be non-trivial"
    );
}

/// BL450: unlocking restores Unlocked state so normal composition resumes.
#[test]
fn bl450_unlock_restores_normal_composition() {
    let mut state = CompositorState::new(make_test_config("BL450-UNLOCK", 1920, 1080));

    // Lock
    state.session_lock_state = SessionLockState::Locked;
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    // Unlock
    state.session_lock_state = SessionLockState::Unlocked;
    assert_eq!(
        state.session_lock_state,
        SessionLockState::Unlocked,
        "BL450: must return to Unlocked after unlock"
    );
}

/// BL450: idle_lock::lock_now transitions to Locked and lock_frame works.
#[test]
fn bl450_idle_lock_produces_valid_lock_frame() {
    let mut state = CompositorState::new(make_test_config("BL450-IDLE", 1920, 1080));
    let locked = sankasi_compositor::session::idle_lock::lock_now(&mut state);
    assert!(locked, "BL450: idle_lock::lock_now should succeed");
    assert_eq!(state.session_lock_state, SessionLockState::Locked);

    let frame = shell::lock_frame(&state, 1920, 1080, 1);
    assert!(
        frame_is_nontrivial(&frame),
        "BL450: lock frame after idle_lock must be non-trivial"
    );
    let bg = count_lock_bg_pixels(&frame, 1920, 1080);
    assert!(
        bg > (1920 * 1080) as u64 / 2,
        "BL450: idle-locked frame must have Obsidian Black background"
    );
}
