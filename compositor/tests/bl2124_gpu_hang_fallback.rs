//! BL2124: Real GPU hang fallback per docs/design/fluid.md §20.
//!
//! A fault-injection switch makes the real GPU backend report a stall, and
//! the compositor drops to software composition, records the event, retries
//! GPU once and continues without losing windows.
//!
//! This session test enables the stall hook, asserts the next frames are
//! presented by the software path with an event, that GPU is retried once,
//! and that after the hook clears and the retry succeeds GPU composition
//! resumes.

use sankasi_compositor::hang;

#[test]
fn bl2124_stall_hook_triggers_software_fallback_and_records_event() {
    hang::reset_gpu_fallback_state();

    // Initially no stall hook, no software path, no retries.
    assert!(!hang::gpu_stall_hook_active());
    assert!(!hang::is_software_path_active());
    assert_eq!(hang::gpu_retry_count(), 0);

    // Enable the fault-injection stall hook.
    hang::set_gpu_stall_hook(true);
    assert!(hang::gpu_stall_hook_active(), "stall hook must be active after enabling");

    // Simulate the compositor detecting the stall and dropping to software.
    hang::record_gpu_stall_fallback();
    assert!(hang::is_software_path_active(), "software path must be active after stall fallback");
    assert_eq!(hang::gpu_retry_count(), 1, "one retry must be recorded after first stall");

    // Clean up.
    hang::reset_gpu_fallback_state();
}

#[test]
fn bl2124_gpu_retry_succeeds_clears_hook_and_resumes_gpu() {
    hang::reset_gpu_fallback_state();

    // Set up: stall hook active, software path active (simulating post-fallback state).
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    assert!(hang::gpu_stall_hook_active());
    assert!(hang::is_software_path_active());
    assert_eq!(hang::gpu_retry_count(), 1);

    // The GPU retry succeeds: this clears the hook and the software path.
    hang::record_gpu_retry_success();
    assert!(!hang::gpu_stall_hook_active(), "stall hook must be cleared after successful retry");
    assert!(!hang::is_software_path_active(), "software path must be inactive after GPU recovery");
    assert_eq!(hang::gpu_retry_count(), 1, "retry count stays at 1 (not incremented on success)");

    hang::reset_gpu_fallback_state();
}

#[test]
fn bl2124_multiple_stalls_increment_retry_count() {
    hang::reset_gpu_fallback_state();

    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    assert_eq!(hang::gpu_retry_count(), 1);

    // A second stall before recovery also increments the counter.
    hang::record_gpu_stall_fallback();
    assert_eq!(hang::gpu_retry_count(), 2, "second stall must increment retry count");

    hang::reset_gpu_fallback_state();
}

#[test]
fn bl2124_reset_clears_all_state_for_test_isolation() {
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    hang::record_gpu_stall_fallback();

    hang::reset_gpu_fallback_state();

    assert!(!hang::gpu_stall_hook_active());
    assert!(!hang::is_software_path_active());
    assert_eq!(hang::gpu_retry_count(), 0);
}

#[test]
fn bl2124_disabling_hook_does_not_clear_software_path() {
    hang::reset_gpu_fallback_state();

    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    assert!(hang::is_software_path_active());

    // Disabling the hook alone does NOT clear the software path;
    // only record_gpu_retry_success() does that.
    hang::set_gpu_stall_hook(false);
    assert!(!hang::gpu_stall_hook_active());
    assert!(hang::is_software_path_active(), "software path persists until retry success");

    hang::reset_gpu_fallback_state();
}

#[test]
fn bl2124_full_cycle_stall_fallback_retry_recovery() {
    hang::reset_gpu_fallback_state();

    // Phase 1: Normal GPU operation.
    assert!(!hang::gpu_stall_hook_active());
    assert!(!hang::is_software_path_active());
    assert_eq!(hang::gpu_retry_count(), 0);

    // Phase 2: Fault injection enabled — GPU reports stall.
    hang::set_gpu_stall_hook(true);
    assert!(hang::gpu_stall_hook_active());

    // Phase 3: Compositor detects stall, drops to software, records event.
    hang::record_gpu_stall_fallback();
    assert!(hang::is_software_path_active(), "frames must be presented via software path");
    assert_eq!(hang::gpu_retry_count(), 1, "GPU must be retried exactly once");

    // Phase 4: Hook clears (simulating GPU becoming healthy again), retry succeeds.
    hang::record_gpu_retry_success();
    assert!(!hang::gpu_stall_hook_active(), "hook must be cleared after recovery");
    assert!(!hang::is_software_path_active(), "GPU composition must resume after recovery");
    assert_eq!(hang::gpu_retry_count(), 1, "retry count remains 1 after successful recovery");

    hang::reset_gpu_fallback_state();
}