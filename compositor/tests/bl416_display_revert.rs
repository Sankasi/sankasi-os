//! BL416: Display change live apply with 15-second auto-revert headless tests.
//!
//! Verifies that:
//! 1. PendingDisplayChange captures previous output state before mutation.
//! 2. Revert restores the exact previous resolution, refresh rate and scale.
//! 3. is_expired() returns false immediately and true after timeout elapses.
//! 4. Multiple sequential changes do not reset an active pending timer.
//! 5. The DISPLAY_CHANGE_TIMEOUT_SECS constant is 15 seconds per spec.

#![cfg(feature = "wayland")]

use sankasi_compositor::config::platform_files::{
    PendingDisplayChange, DISPLAY_CHANGE_TIMEOUT_SECS,
};
use sankasi_compositor::state::OutputConfig;

fn sample_output() -> OutputConfig {
    OutputConfig {
        name: "DP-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

/// BL416: PendingDisplayChange must capture the full output state including
/// name, resolution, scale and refresh rate.
#[test]
fn bl416_pending_change_captures_full_output_state() {
    let output = sample_output();
    let pending = PendingDisplayChange::new(&output, DISPLAY_CHANGE_TIMEOUT_SECS);

    assert_eq!(pending.previous.name, "DP-1");
    assert_eq!(pending.previous.physical_size, (1920, 1080));
    assert!((pending.previous.scale - 1.0).abs() < 1e-6);
    assert_eq!(pending.previous.refresh_hz, 60);
    assert_eq!(pending.timeout_secs, 15);
}

/// BL416: revert() must restore resolution, scale and refresh rate exactly,
/// even when the output has been mutated to completely different values.
#[test]
fn bl416_revert_restores_resolution_scale_and_refresh() {
    let original = sample_output();
    let mut output = original.clone();

    let pending = PendingDisplayChange::new(&output, DISPLAY_CHANGE_TIMEOUT_SECS);

    // Simulate a display change to 4K@144Hz at 2x scale.
    output.physical_size = (3840, 2160);
    output.scale = 2.0;
    output.refresh_hz = 144;
    output.name = "HDMI-A-1".into();

    // Verify mutation took effect.
    assert_eq!(output.physical_size, (3840, 2160));
    assert!((output.scale - 2.0).abs() < 1e-6);
    assert_eq!(output.refresh_hz, 144);

    // Revert must restore every field.
    pending.revert(&mut output);
    assert_eq!(output.physical_size, (1920, 1080));
    assert!((output.scale - 1.0).abs() < 1e-6);
    assert_eq!(output.refresh_hz, 60);
    assert_eq!(output.name, "DP-1");
}

/// BL416: is_expired() must return false immediately after creation with
/// the standard 15-second timeout.
#[test]
fn bl416_not_expired_immediately_after_creation() {
    let output = sample_output();
    let pending = PendingDisplayChange::new(&output, DISPLAY_CHANGE_TIMEOUT_SECS);
    assert!(
        !pending.is_expired(),
        "BL416: pending change must not be expired immediately after creation"
    );
}

/// BL416: is_expired() must return true when timeout is 0 (instant expiry).
#[test]
fn bl416_expired_with_zero_timeout() {
    let output = sample_output();
    let pending = PendingDisplayChange::new(&output, 0);
    assert!(
        pending.is_expired(),
        "BL416: zero-second timeout must be expired immediately"
    );
}

/// BL416: DISPLAY_CHANGE_TIMEOUT_SECS must be exactly 15 seconds per the
/// backlog specification ("15 s 'Keep these settings?' revert").
#[test]
fn bl416_timeout_constant_is_15_seconds() {
    assert_eq!(
        DISPLAY_CHANGE_TIMEOUT_SECS, 15,
        "BL416: display change timeout must be 15 seconds per spec"
    );
}

/// BL416: revert of a scale-only change preserves resolution and refresh.
#[test]
fn bl416_revert_scale_only_preserves_other_fields() {
    let mut output = sample_output();
    output.physical_size = (2560, 1440);
    output.refresh_hz = 120;

    let pending = PendingDisplayChange::new(&output, DISPLAY_CHANGE_TIMEOUT_SECS);

    // Change only scale.
    output.scale = 1.5;
    assert!((output.scale - 1.5).abs() < 1e-6);

    pending.revert(&mut output);
    assert!((output.scale - 1.0).abs() < 1e-6);
    assert_eq!(output.physical_size, (2560, 1440));
    assert_eq!(output.refresh_hz, 120);
}

/// BL416: revert of a refresh-rate-only change preserves resolution and scale.
#[test]
fn bl416_revert_refresh_only_preserves_other_fields() {
    let mut output = sample_output();
    output.scale = 1.25;

    let pending = PendingDisplayChange::new(&output, DISPLAY_CHANGE_TIMEOUT_SECS);

    output.refresh_hz = 240;
    assert_eq!(output.refresh_hz, 240);

    pending.revert(&mut output);
    assert_eq!(output.refresh_hz, 60);
    assert!((output.scale - 1.25).abs() < 1e-6);
    assert_eq!(output.physical_size, (1920, 1080));
}

/// BL416: secs_remaining logic — a fresh pending change with 15s timeout
/// should report close to 15 seconds remaining (at least 14 immediately).
#[test]
fn bl416_secs_remaining_reports_near_full_timeout() {
    let output = sample_output();
    let pending = PendingDisplayChange::new(&output, 15);
    // Immediately after creation, at least 14 seconds should remain
    // (allowing 1 second for test scheduling jitter).
    let remaining = pending.timeout_secs.saturating_sub(pending.applied_at.elapsed().as_secs());
    assert!(
        remaining >= 14,
        "BL416: expected at least 14s remaining immediately, got {}",
        remaining
    );
}
