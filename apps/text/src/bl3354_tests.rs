//! BL3354: Text editor line numbers toggle with 220 ms base-token gutter animation.
//! Tests verify animated_gutter_width interpolation, toggle state, constants, and key handler.

use crate::app::{animated_gutter_width, GUTTER_ANIM_MS, GUTTER_FIXED, KEY_L};
use std::time::{Duration, Instant};

/// BL3354: GUTTER_FIXED is 48 px per design decision (fits 5-digit lines at scale 1).
#[test]
fn bl3354_gutter_fixed_is_48() {
    assert_eq!(GUTTER_FIXED, 48);
}

/// BL3354: GUTTER_ANIM_MS is 220 ms (`base` token per look-and-feel.md §9).
#[test]
fn bl3354_gutter_anim_ms_is_220() {
    assert_eq!(GUTTER_ANIM_MS, 220);
}

/// BL3354: animated_gutter_width returns GUTTER_FIXED when on and no animation.
#[test]
fn bl3354_animated_gutter_on_no_anim() {
    let gw = animated_gutter_width(true, None);
    assert_eq!(gw, GUTTER_FIXED, "BL3354: on + no anim must return GUTTER_FIXED");
}

/// BL3354: animated_gutter_width returns 0 when off and no animation.
#[test]
fn bl3354_animated_gutter_off_no_anim() {
    let gw = animated_gutter_width(false, None);
    assert_eq!(gw, 0, "BL3354: off + no anim must return 0");
}

/// BL3354: animated_gutter_width returns ~0 at the instant of toggling on.
#[test]
fn bl3354_animated_gutter_zero_at_toggle_on() {
    let now = Instant::now();
    let gw = animated_gutter_width(true, Some(now));
    assert!(gw < 5, "BL3354: at toggle-on instant must be ~0: got {}", gw);
}

/// BL3354: animated_gutter_width returns ~GUTTER_FIXED at the instant of toggling off.
#[test]
fn bl3354_animated_gutter_full_at_toggle_off() {
    let now = Instant::now();
    let gw = animated_gutter_width(false, Some(now));
    assert!(
        gw > GUTTER_FIXED - 5,
        "BL3354: at toggle-off instant must be ~GUTTER_FIXED: got {}",
        gw
    );
}

/// BL3354: animated_gutter_width returns GUTTER_FIXED after animation completes (on).
#[test]
fn bl3354_animated_gutter_full_after_anim_on() {
    let past = Instant::now() - Duration::from_millis(GUTTER_ANIM_MS as u64 + 10);
    let gw = animated_gutter_width(true, Some(past));
    assert_eq!(gw, GUTTER_FIXED, "BL3354: must reach GUTTER_FIXED after animation");
}

/// BL3354: animated_gutter_width returns 0 after animation completes (off).
#[test]
fn bl3354_animated_gutter_zero_after_anim_off() {
    let past = Instant::now() - Duration::from_millis(GUTTER_ANIM_MS as u64 + 10);
    let gw = animated_gutter_width(false, Some(past));
    assert_eq!(gw, 0, "BL3354: must reach 0 after animation");
}

/// BL3354: animated_gutter_width interpolates to ~half at midpoint of animation.
#[test]
fn bl3354_animated_gutter_half_at_midpoint() {
    let half = Instant::now() - Duration::from_millis((GUTTER_ANIM_MS / 2) as u64);
    let gw = animated_gutter_width(true, Some(half));
    let expected = GUTTER_FIXED / 2;
    assert!(
        (gw as i32 - expected as i32).abs() <= 5,
        "BL3354: halfway must be ~{}: got {}",
        expected,
        gw
    );
}

/// BL3354: KEY_L evdev constant is 38.
#[test]
fn bl3354_key_l_evdev() {
    assert_eq!(KEY_L, 38, "BL3354: KEY_L must be evdev 38");
}

/// BL3354: Ctrl+Shift+L toggles show_line_numbers and starts animation.
#[test]
fn bl3354_ctrl_shift_l_toggles() {
    let mut app = crate::app::App::new(crate::Document::default());
    assert!(app.show_line_numbers, "BL3354: must default to on");
    assert!(app.gutter_anim_start.is_none(), "BL3354: no animation initially");
    // Toggle off.
    app.key(KEY_L, true, true);
    assert!(!app.show_line_numbers, "BL3354: Ctrl+Shift+L must toggle off");
    assert!(
        app.gutter_anim_start.is_some(),
        "BL3354: toggle must start animation"
    );
    // Toggle back on.
    app.key(KEY_L, true, true);
    assert!(app.show_line_numbers, "BL3354: second Ctrl+Shift+L must toggle on");
}
