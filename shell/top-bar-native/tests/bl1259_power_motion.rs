//! BL1259 (shell, P2 motion): Motion for bar-power — crossfade transient row
//! feedback and update the applied checkmark clearly. Session actions need
//! immediate press and pending-state feedback.
//!
//! Headless tests verify:
//! 1. Press feedback uses PRESS_CLOSE_MS (80 ms) with crisp easing.
//! 2. Hover/focus crossfade uses HOVER_FOCUS_MS (140 ms) with standard easing.
//! 3. Reduced-motion path skips animation entirely (instant endpoint).
//! 4. PressTransition reverses from current value on early release.
//! 5. HighlightTransition retargets smoothly without jumping.

use std::time::{Duration, Instant};
use sankasi_top_bar_native::motion::{
    crisp_ease, hover_alpha, standard_ease, HighlightTransition, PressTransition,
    HOVER_FOCUS_MS, PRESS_CLOSE_MS,
};

// ---------------------------------------------------------------------------
// Timing constants match spec
// ---------------------------------------------------------------------------

#[test]
fn bl1259_press_duration_is_80ms() {
    assert_eq!(
        PRESS_CLOSE_MS, 80,
        "BL1259: press/close feedback must be 80 ms per look-and-feel §9"
    );
}

#[test]
fn bl1259_hover_focus_duration_is_140ms() {
    assert_eq!(
        HOVER_FOCUS_MS, 140,
        "BL1259: hover/focus crossfade must be 140 ms per look-and-feel §9"
    );
}

// ---------------------------------------------------------------------------
// Easing curves produce correct endpoints
// ---------------------------------------------------------------------------

#[test]
fn bl1259_standard_ease_endpoints() {
    assert!((standard_ease(0.0)).abs() < 1e-9, "standard_ease(0) must be 0");
    assert!(
        (standard_ease(1.0) - 1.0).abs() < 1e-9,
        "standard_ease(1) must be 1"
    );
    // Mid-point should be > 0.5 (ease-out character).
    let mid = standard_ease(0.5);
    assert!(
        mid > 0.5,
        "BL1259: standard_ease(0.5)={} must be > 0.5 (ease-out)",
        mid
    );
}

#[test]
fn bl1259_crisp_ease_endpoints() {
    assert!((crisp_ease(0.0)).abs() < 1e-9, "crisp_ease(0) must be 0");
    assert!(
        (crisp_ease(1.0) - 1.0).abs() < 1e-9,
        "crisp_ease(1) must be 1"
    );
}

// ---------------------------------------------------------------------------
// PressTransition: immediate press feedback with crisp easing
// ---------------------------------------------------------------------------

#[test]
fn bl1259_press_transition_reaches_endpoint_at_80ms() {
    let now = Instant::now();
    let mut press = PressTransition::new(now);
    press.retarget(true, now, false);

    // At t=0, value should be near 0 (just started pressing).
    let v0 = press.value(now, false);
    assert!(v0 < 0.1, "BL1259: press at t=0 should be near 0, got {}", v0);

    // At t=80ms, value should reach 1.0.
    let later = now + Duration::from_millis(PRESS_CLOSE_MS);
    let v_end = press.value(later, false);
    assert!(
        (v_end - 1.0).abs() < 0.01,
        "BL1259: press at {}ms should be ~1.0, got {}",
        PRESS_CLOSE_MS,
        v_end
    );
}

#[test]
fn bl1259_press_transition_reverses_from_current_on_release() {
    let now = Instant::now();
    let mut press = PressTransition::new(now);
    press.retarget(true, now, false);

    // Advance halfway through the press animation.
    let half = now + Duration::from_millis(PRESS_CLOSE_MS / 2);
    let v_half = press.value(half, false);
    assert!(
        v_half > 0.0 && v_half < 1.0,
        "BL1259: press at half-duration should be mid-animation, got {}",
        v_half
    );

    // Release at half-way: the release should start from v_half, not jump to 0.
    press.retarget(false, half, false);
    let v_after_release = press.value(half, false);
    assert!(
        (v_after_release - v_half).abs() < 0.05,
        "BL1259: release must continue from current value {}, got {}",
        v_half,
        v_after_release
    );
}

// ---------------------------------------------------------------------------
// Reduced-motion path: instant endpoint, no animation
// ---------------------------------------------------------------------------

#[test]
fn bl1259_press_reduced_motion_is_instant() {
    let now = Instant::now();
    let mut press = PressTransition::new(now);
    press.retarget(true, now, true); // reduced_motion = true

    let v = press.value(now, true);
    assert!(
        (v - 1.0).abs() < 1e-9,
        "BL1259: reduced-motion press must be instant 1.0, got {}",
        v
    );
}

#[test]
fn bl1259_hover_reduced_motion_is_instant() {
    let v_hovered = hover_alpha(true, 0, true);
    assert!(
        (v_hovered - 1.0).abs() < 1e-9,
        "BL1259: reduced-motion hover must be instant 1.0, got {}",
        v_hovered
    );
    let v_unhovered = hover_alpha(false, 0, true);
    assert!(
        v_unhovered.abs() < 1e-9,
        "BL1259: reduced-motion unhover must be instant 0.0, got {}",
        v_unhovered
    );
}

// ---------------------------------------------------------------------------
// HighlightTransition: smooth retarget without jumping
// ---------------------------------------------------------------------------

#[test]
fn bl1259_highlight_retarget_continues_from_current_value() {
    let now = Instant::now();
    let mut hl = HighlightTransition::settled(false, now);

    // Start fading in.
    hl.retarget(true, now, false);
    let half = now + Duration::from_millis(HOVER_FOCUS_MS / 2);
    let v_half = hl.value(half, false);
    assert!(
        v_half > 0.0 && v_half < 1.0,
        "BL1259: highlight at half-duration should be mid-fade, got {}",
        v_half
    );

    // Retarget back to false at half-way: must continue from v_half.
    hl.retarget(false, half, false);
    let v_after = hl.value(half, false);
    assert!(
        (v_after - v_half).abs() < 0.05,
        "BL1259: highlight retarget must continue from {}, got {}",
        v_half,
        v_after
    );
}

#[test]
fn bl1259_highlight_reduced_motion_skips_animation() {
    let now = Instant::now();
    let mut hl = HighlightTransition::settled(false, now);
    hl.retarget(true, now, true); // reduced_motion = true

    let v = hl.value(now, true);
    assert!(
        (v - 1.0).abs() < 1e-9,
        "BL1259: reduced-motion highlight must be instant 1.0, got {}",
        v
    );
}

// ---------------------------------------------------------------------------
// Hover alpha crossfade timing
// ---------------------------------------------------------------------------

#[test]
fn bl1259_hover_alpha_fades_in_over_140ms() {
    let v_start = hover_alpha(true, 0, false);
    assert!(
        v_start.abs() < 0.01,
        "BL1259: hover at t=0 should be ~0, got {}",
        v_start
    );
    let v_end = hover_alpha(true, HOVER_FOCUS_MS, false);
    assert!(
        (v_end - 1.0).abs() < 0.01,
        "BL1259: hover at {}ms should be ~1.0, got {}",
        HOVER_FOCUS_MS,
        v_end
    );
}

#[test]
fn bl1259_hover_alpha_fades_out_over_140ms() {
    let v_start = hover_alpha(false, 0, false);
    assert!(
        (v_start - 1.0).abs() < 0.01,
        "BL1259: unhover at t=0 should be ~1.0, got {}",
        v_start
    );
    let v_end = hover_alpha(false, HOVER_FOCUS_MS, false);
    assert!(
        v_end.abs() < 0.01,
        "BL1259: unhover at {}ms should be ~0, got {}",
        HOVER_FOCUS_MS,
        v_end
    );
}