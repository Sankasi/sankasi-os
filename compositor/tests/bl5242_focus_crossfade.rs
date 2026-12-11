//!︉ BL5242 (astra27/motion-focus-crossfade): window focus transition crossfades
//! chrome rim alpha (0.06 to 0.14) and backdrop blur (36 px to 20 px) over the
//! standard ease; content remains stable (no translation or scale).

/// BL5242: focus_tokens returns rim_alpha 0.06 when fully unfocused (mix=0.0).
#[test]
fn bl5242_focus_tokens_unfocused_rim_is_0_06() {
    let t = sankasi_compositor::window_acrylic::focus_tokens(true, 0.0);
    assert!(
        (t.rim_alpha - 0.06).abs() < 0.001,
        "BL5242: unfocused rim_alpha must be 0.06, got {}",
        t.rim_alpha
    );
}

/// BL5242: focus_tokens returns rim_alpha 0.14 when fully focused (mix=1.0).
#[test]
fn bl5242_focus_tokens_focused_rim_is_0_14() {
    let t = sankasi_compositor::window_acrylic::focus_tokens(true, 1.0);
    assert!(
        (t.rim_alpha - 0.14).abs() < 0.001,
        "BL5242: focused rim_alpha must be 0.14, got {}",
        t.rim_alpha
    );
}

/// BL5242: focus_tokens returns blur 36 px when fully unfocused (mix=0.0).
#[test]
fn bl5242_focus_tokens_unfocused_blur_is_36() {
    let t = sankasi_compositor::window_acrylic::focus_tokens(true, 0.0);
    assert_eq!(
        t.blur, 36,
        "BL5242: unfocused blur must be 36 px, got {}",
        t.blur
    );
}

/// BL5242: focus_tokens returns blur 20 px when fully focused (mix=1.0).
#[test]
fn bl5242_focus_tokens_focused_blur_is_20() {
    let t = sankasi_compositor::window_acrylic::focus_tokens(true, 1.0);
    assert_eq!(
        t.blur, 20,
        "BL5242: focused blur must be 20 px, got {}",
        t.blur
    );
}

/// BL5242: focus_tokens mid-transition (mix=0.5) interpolates rim_alpha linearly.
#[test]
fn bl5242_focus_tokens_mid_transition_rim_interpolates() {
    let t = sankasi_compositor::window_acrylic::focus_tokens(true, 0.5);
    let expected = 0.06 + (0.14 - 0.06) * 0.5; // 0.10
    assert!(
        (t.rim_alpha - expected).abs() < 0.001,
        "BL5242: mid-transition rim_alpha must be ~{expected}, got {}",
        t.rim_alpha
    );
}

/// BL5242: focus_tokens mid-transition (mix=0.5) interpolates blur linearly.
#[test]
fn bl5242_focus_tokens_mid_transition_blur_interpolates() {
    let t = sankasi_compositor::window_acrylic::focus_tokens(true, 0.5);
    // 36 - (36-20)*0.5 = 36 - 8 = 28
    assert_eq!(
        t.blur, 28,
        "BL5242: mid-transition blur must be 28 px, got {}",
        t.blur
    );
}

/// BL5242: motion.rs uses focus_tokens instead of active_tokens for per-window rendering.
#[test]
fn bl5242_motion_uses_focus_tokens() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("focus_tokens"),
        "BL5242: motion.rs must call focus_tokens for focus-aware acrylic rendering"
    );
}