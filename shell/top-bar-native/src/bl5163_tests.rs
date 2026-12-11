//! BL5163 (loop37/motion-reversible, P2): shell-side tests verifying that
//! popover/launcher animations are interruptible and reversible from their
//! current state, and that reduced-motion is applied consistently across
//! popover, launcher and highlight surfaces (cross-fade only). The macOS
//! review item 10 found transitions not reversible mid-way and reduced-motion
//! inconsistent between shell and apps. These tests exercise the shipped
//! motion paths to pin the invariants; window motion tests live in
//! compositor/src/bl5163_tests.rs.

use crate::motion::{popover_frame, popover_frame_from, popover_duration_ms, popover_duration_kind, HighlightTransition};

// ---------------------------------------------------------------------------
// Reduced-motion consistency
// ---------------------------------------------------------------------------

/// BL5163: under reduced-motion, popover/launcher open and close durations are
/// 0 ms — cross-fade only, matching the compositor's window motion behaviour.
#[test]
fn bl5163_reduced_motion_popover_launcher_are_instant() {
    assert_eq!(
        popover_duration_ms(true, true),
        0.0,
        "BL5163: popover open must be 0 ms under reduced-motion"
    );
    assert_eq!(
        popover_duration_ms(false, true),
        0.0,
        "BL5163: popover close must be 0 ms under reduced-motion"
    );
    // Control Centre (slow token) also instant under reduced-motion
    assert_eq!(
        popover_duration_kind(true, true, true),
        0.0,
        "BL5163: CC open must be 0 ms under reduced-motion"
    );
    // Launcher uses the same popover path — verified by popover_duration_ms
}

/// BL5163: under reduced-motion, the HighlightTransition used by bar buttons
/// (launcher trigger, popover tabs) snaps to the target value immediately —
/// no fade animation runs. This pins consistency with window and popover motion.
#[test]
fn bl5163_reduced_motion_highlight_transition_is_instant() {
    let now = std::time::Instant::now();
    let mut h = HighlightTransition::settled(false, now);
    h.retarget(true, now, true); // reduce_motion = true
    assert_eq!(
        h.value(now, true),
        1.0,
        "BL5163: highlight must snap to target under reduced-motion"
    );
    // Reverse direction
    h.retarget(false, now, true);
    assert_eq!(
        h.value(now, true),
        0.0,
        "BL5163: highlight reversal must snap under reduced-motion"
    );
}

// ---------------------------------------------------------------------------
// Interruption and reversibility
// ---------------------------------------------------------------------------

/// BL5163: a popover interrupted mid-open reverses from its current opacity,
/// not from 0 or 1. `popover_frame_from` takes the displayed frame and
/// interpolates toward the new target, so closing a half-open popover starts
/// from the displayed opacity, not from 1.0. The standard_ease curve is
/// ease-out, so at 50% elapsed time the opacity is already ~0.95 — the test
/// verifies the reversal preserves whatever the curve produced.
#[test]
fn bl5163_popover_interrupted_mid_open_reverses_from_current_state() {
    // Sample the opening at 70 ms of 140 ms — ease-out means this is near-complete
    let partial_open = popover_frame(true, 70.0, false);
    assert!(
        partial_open.opacity > 0.5 && partial_open.opacity <= 1.0,
        "BL5163: 70ms into 140ms open should show significant progress (got {})",
        partial_open.opacity
    );
    assert!(!partial_open.done, "BL5163: 70ms into 140ms open should not be done");

    // Now reverse: start closing from the partially-open state
    let reversed = popover_frame_from(partial_open, false, 0.0, false);
    // At elapsed=0 after retarget, the frame must preserve the displayed opacity
    assert!(
        (reversed.opacity - partial_open.opacity).abs() < 0.01,
        "BL5163: reversed popover must start from current opacity ({}) not reset (got {})",
        partial_open.opacity,
        reversed.opacity
    );

    // After some time closing, opacity must decrease from the captured value
    let closing = popover_frame_from(partial_open, false, 40.0, false);
    assert!(
        closing.opacity < partial_open.opacity,
        "BL5163: closing after reversal must decrease opacity from {} (got {})",
        partial_open.opacity,
        closing.opacity
    );
}

/// BL5163: a popover interrupted mid-close re-opens from its current opacity,
/// not from 0. This verifies bidirectional reversibility on the shipped path.
/// Ease-out means at 50% elapsed close time, opacity is already near 0.
#[test]
fn bl5163_popover_interrupted_mid_close_reopens_from_current_state() {
    // Sample the closing at 40 ms of 80 ms — ease-out means this is near-complete
    let partial_close = popover_frame(false, 40.0, false);
    assert!(
        partial_close.opacity >= 0.0 && partial_close.opacity < 0.5,
        "BL5163: 40ms into 80ms close should show significant progress (got {})",
        partial_close.opacity
    );
    assert!(!partial_close.done, "BL5163: 40ms into 80ms close should not be done");

    // Now reverse: start opening from the partially-closed state
    let reopened = popover_frame_from(partial_close, true, 0.0, false);
    assert!(
        (reopened.opacity - partial_close.opacity).abs() < 0.01,
        "BL5163: reopened popover must start from current opacity ({}) not reset (got {})",
        partial_close.opacity,
        reopened.opacity
    );

    // After some time opening, opacity must increase from the captured value
    let opening = popover_frame_from(partial_close, true, 70.0, false);
    assert!(
        opening.opacity > partial_close.opacity,
        "BL5163: opening after reversal must increase opacity from {} (got {})",
        partial_close.opacity,
        opening.opacity
    );
}

/// BL5163: the HighlightTransition used by bar buttons (launcher trigger,
/// popover tabs, app icons) reverses from its currently displayed value when
/// retargeted mid-animation, never resetting to 0 or 1. The standard_ease
/// curve is ease-out, so at 50% elapsed the value is already high (~0.95).
#[test]
fn bl5163_highlight_transition_reverses_from_current_value() {
    let now = std::time::Instant::now();
    let mut h = HighlightTransition::settled(false, now);

    // Start hovering
    h.retarget(true, now, false);
    // Advance 70 ms into the 140 ms transition — ease-out means near-complete
    let later = now + std::time::Duration::from_millis(70);
    let mid_value = h.value(later, false);
    assert!(
        mid_value > 0.5 && mid_value <= 1.0,
        "BL5163: 70ms into 140ms hover should show significant progress (got {})",
        mid_value
    );

    // Reverse mid-hover — must capture the current displayed value
    h.retarget(false, later, false);
    let reversed = h.value(later, false);
    assert!(
        (reversed - mid_value).abs() < 0.01,
        "BL5163: reversed highlight must start from current value ({}) not reset (got {})",
        mid_value,
        reversed
    );

    // After more time, value must decrease toward 0
    let further = later + std::time::Duration::from_millis(70);
    let fading = h.value(further, false);
    assert!(
        fading < reversed,
        "BL5163: fading after reversal must decrease from {} (got {})",
        reversed,
        fading
    );
}