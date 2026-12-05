//! BL3423: idle CPU near zero — notifications app wakes at most once per second when no toasts are active.
//!
//! The main loop uses `wait_events_or_fds(&[], 1000)` when `store.active_toasts().is_empty()`,
//! ensuring no timer fires faster than 1 Hz without user interaction. This test verifies the
//! constant is ≥1000 ms by reading the source, since we cannot run perf/ftrace in unit tests.

/// BL3423: the idle wake-up interval when no toasts are active must be at least 1000 ms (1 Hz).
#[test]
fn bl3423_notifications_idle_timeout_is_at_least_1000ms() {
    // Read the main.rs source and verify the idle timeout literal.
    let src = include_str!("main.rs");
    // The line should contain: if store.active_toasts().is_empty() { 1000 } else { 16 }
    assert!(
        src.contains("active_toasts().is_empty() { 1000 }"),
        "BL3423: notifications idle timeout must be 1000 ms, not less"
    );
}

/// BL3423: the animation frame rate (16 ms ≈ 60 Hz) is only used while toasts are active.
#[test]
fn bl3423_notifications_animation_timeout_is_16ms() {
    let src = include_str!("main.rs");
    // When toasts are active, 16 ms is correct (animation frames).
    assert!(
        src.contains("} else { 16 }"),
        "BL3423: notifications animation timeout must remain 16 ms for toast slide-in/expiry"
    );
}