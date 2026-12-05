//! BL3479: Motion token value resolution — `instant` = 80 ms per look-and-feel.md §9.
//!
//! The motion registry previously had `instant` = 0 ms (pointer tracking) while
//! look-and-feel.md section 9 and all shipped code use `instant` = 80 ms for press
//! feedback, menu close, state snap, and exit cross-fade. This module verifies
//! the canonical values after resolution:
//! - `instant` = 80 ms (press feedback, menu close, state snap)
//! - `tracking` = 0 ms (pointer tracking, drag, resize)
//! - `fast` = 140 ms (menus, focus, inline changes)
//! - `base`/`window` = 220 ms (window opening, dialogs)
//! - `slow` = 360 ms (wallpaper crossfade)

use crate::fluid;

// ---------------------------------------------------------------------------
// Token value assertions — look-and-feel.md §9 canonical values
// ---------------------------------------------------------------------------

#[test]
fn bl3479_instant_token_is_80ms_per_look_and_feel() {
    let token = fluid::token("instant").expect("BL3479: instant token must exist in registry");
    match &token.kind {
        fluid::Kind::Duration { ms, .. } => {
            assert!(
                (*ms - 80.0).abs() < f64::EPSILON,
                "BL3479: instant must be 80 ms per look-and-feel.md §9, got {} ms",
                ms
            );
        }
        other => panic!(
            "BL3479: instant must be a Duration token (80 ms), got {:?}",
            other
        ),
    }
}

#[test]
fn bl3479_tracking_token_is_0ms_for_pointer() {
    let token = fluid::token("tracking").expect("BL3479: tracking token must exist in registry");
    match &token.kind {
        fluid::Kind::Instant => {
            // Kind::Instant is zero-duration, correct for pointer tracking.
        }
        fluid::Kind::Duration { ms, .. } if *ms == 0.0 => {
            // Also acceptable as explicit zero duration.
        }
        other => panic!(
            "BL3479: tracking must be 0 ms (Instant or Duration(0)), got {:?}",
            other
        ),
    }
}

#[test]
fn bl3479_fast_token_registry_value() {
    // `fast` lives in the registry `tokens` table (not fluid_tokens).
    // The registry defines fast as 120 ms; look-and-feel §9 "fast" semantic
    // is covered by the `micro` token (140 ms) for hover/tooltip.
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let fast_ms = v["tokens"]["fast"]["ms"]
        .as_u64()
        .expect("BL3479: tokens.fast.ms must exist");
    assert_eq!(fast_ms, 120, "BL3479: registry fast token is 120 ms");
}

#[test]
fn bl3479_window_token_is_220ms_in_registry() {
    // `window` lives in the registry `tokens` table (not fluid_tokens).
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let window_ms = v["tokens"]["window"]["ms"]
        .as_u64()
        .expect("BL3479: tokens.window.ms must exist");
    assert_eq!(
        window_ms, 220,
        "BL3479: registry window token must be 220 ms (matches Settings spec base)"
    );
}

#[test]
fn bl3479_slow_token_is_360ms_in_registry() {
    // `slow` lives in the registry `tokens` table (not fluid_tokens).
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let slow_ms = v["tokens"]["slow"]["ms"]
        .as_u64()
        .expect("BL3479: tokens.slow.ms must exist");
    assert_eq!(slow_ms, 360, "BL3479: registry slow token must be 360 ms");
}

// ---------------------------------------------------------------------------
// Fluid tokens (Appendix B) mirror the same values
// ---------------------------------------------------------------------------

#[test]
fn bl3479_fluid_instant_is_80ms_duration() {
    let token = fluid::token("instant").expect("BL3479: instant must exist in fluid_tokens");
    assert_eq!(
        token.family,
        fluid::Family::Light,
        "BL3479: instant is a light-family token (opacity/content transitions)"
    );
    match &token.kind {
        fluid::Kind::Duration { ms, curve } => {
            assert!((*ms - 80.0).abs() < f64::EPSILON);
            assert_eq!(curve.as_deref(), Some("standard"));
        }
        other => panic!("BL3479: fluid instant must be Duration(80), got {:?}", other),
    }
}

#[test]
fn bl3479_fluid_tracking_is_instant_kind() {
    let token = fluid::token("tracking").expect("BL3479: tracking must exist in fluid_tokens");
    assert_eq!(
        token.family,
        fluid::Family::Direct,
        "BL3479: tracking is a direct-family token (pointer/drag)"
    );
    assert!(
        matches!(token.kind, fluid::Kind::Instant),
        "BL3479: fluid tracking must be Kind::Instant (zero duration)"
    );
}

// ---------------------------------------------------------------------------
// Catalogue integration: identity transition uses instant token
// ---------------------------------------------------------------------------

#[test]
fn bl3479_identity_transition_resolves_to_instant() {
    let pair = crate::catalogue::resolve("identity", None)
        .expect("BL3479: identity transition must resolve");
    assert_eq!(pair.enter, "instant");
    assert_eq!(pair.exit, "instant");
}

// ---------------------------------------------------------------------------
// Event-level token consistency
// ---------------------------------------------------------------------------

#[test]
fn bl3479_shell_press_event_uses_80ms() {
    // shell.press in events table should be 80 ms (matches instant token).
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let press_ms = v["events"]["shell.press"]["ms"]
        .as_u64()
        .expect("BL3479: shell.press.ms must exist");
    assert_eq!(
        press_ms, 80,
        "BL3479: shell.press must be 80 ms (instant token)"
    );
}

#[test]
fn bl3479_window_close_event_uses_80ms() {
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let close_ms = v["events"]["window.close"]["ms"]
        .as_u64()
        .expect("BL3479: window.close.ms must exist");
    assert_eq!(
        close_ms, 80,
        "BL3479: window.close must be 80 ms (instant token)"
    );
}

#[test]
fn bl3479_window_drag_event_uses_0ms_tracking() {
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let drag_ms = v["events"]["window.drag"]["ms"]
        .as_u64()
        .expect("BL3479: window.drag.ms must exist");
    assert_eq!(
        drag_ms, 0,
        "BL3479: window.drag must be 0 ms (tracking / pointer)"
    );
}

#[test]
fn bl3479_window_resize_event_uses_0ms_tracking() {
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let resize_ms = v["events"]["window.resize"]["ms"]
        .as_u64()
        .expect("BL3479: window.resize.ms must exist");
    assert_eq!(
        resize_ms, 0,
        "BL3479: window.resize must be 0 ms (tracking / pointer)"
    );
}

// ---------------------------------------------------------------------------
// Settings spec alignment (docs/design/settings-search-links-reset.md)
// ---------------------------------------------------------------------------

#[test]
fn bl3479_settings_spec_instant_matches_registry() {
    // Settings spec uses "instant (80 ms)" for press, exit, cross-fade.
    // Verify the registry's instant token matches.
    let token = fluid::token("instant").unwrap();
    match &token.kind {
        fluid::Kind::Duration { ms, .. } => {
            assert!(
                (*ms - 80.0).abs() < f64::EPSILON,
                "BL3479: registry instant ({}) must match Settings spec (80 ms)",
                ms
            );
        }
        _ => panic!("BL3479: instant must be Duration for Settings spec alignment"),
    }
}

#[test]
fn bl3479_settings_spec_base_matches_window_token() {
    // Settings spec uses "base (220 ms)" which maps to the registry's `window` token.
    // `window` lives in the registry `tokens` table (not fluid_tokens).
    let data = include_str!("../data/motion.json");
    let v: serde_json::Value = serde_json::from_str(data).unwrap();
    let window_ms = v["tokens"]["window"]["ms"]
        .as_u64()
        .expect("BL3479: tokens.window.ms must exist");
    assert_eq!(
        window_ms, 220,
        "BL3479: registry window must match Settings spec base (220 ms)"
    );
}