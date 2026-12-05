//! BL1650: GPU hang recovery per docs/design/fluid.md §20.
//!
//! The server detects a stalled GPU submission, drops to software composition,
//! records the event, and attempts GPU recovery exactly once. After a second
//! hang it stays on software permanently and surfaces a notification-centre
//! diagnostic. Extends BL2124 (fault-injection infrastructure) with the
//! second-hang-permanent-software state machine.

use sankasi_compositor::hang;

/// BL1650: first GPU hang drops to software composition and records exactly
/// one recovery attempt; the compositor is not yet in permanent software mode.
#[test]
fn bl1650_first_hang_activates_software_with_one_recovery_attempt() {
    hang::reset_gpu_fallback_state();

    // Inject the first GPU stall.
    hang::set_gpu_stall_hook(true);
    assert!(hang::gpu_stall_hook_active(), "stall hook must be active");

    // Compositor detects stall and drops to software.
    hang::record_gpu_stall_fallback();
    assert!(
        hang::is_software_path_active(),
        "BL1650: software composition must be active after first hang"
    );
    assert_eq!(
        hang::gpu_retry_count(),
        1,
        "BL1650: exactly one recovery attempt after first hang"
    );
    assert!(
        !hang::is_permanent_software(),
        "BL1650: must NOT be in permanent software after only one hang"
    );
    assert!(
        hang::gpu_hang_diagnostic().is_none(),
        "BL1650: no diagnostic after first hang (recovery still possible)"
    );

    hang::reset_gpu_fallback_state();
}

/// BL1650: after a second GPU hang the compositor enters permanent software
/// mode and surfaces a notification-centre diagnostic message.
#[test]
fn bl1650_second_hang_enters_permanent_software_with_diagnostic() {
    hang::reset_gpu_fallback_state();

    // First hang: software fallback, one retry.
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    assert_eq!(hang::gpu_retry_count(), 1);
    assert!(!hang::is_permanent_software());

    // Second hang: permanent software mode activated.
    hang::record_gpu_stall_fallback();
    assert_eq!(
        hang::gpu_retry_count(),
        2,
        "BL1650: retry count must be 2 after second hang"
    );
    assert!(
        hang::is_permanent_software(),
        "BL1650: must be in permanent software mode after second hang"
    );
    assert!(
        hang::is_software_path_active(),
        "BL1650: software path must remain active"
    );

    // Diagnostic message must be surfaced for the notification centre.
    let diag = hang::gpu_hang_diagnostic();
    assert!(
        diag.is_some(),
        "BL1650: diagnostic must be available after second hang"
    );
    let msg = diag.unwrap();
    assert!(
        msg.contains("software"),
        "BL1650: diagnostic must mention software composition: {msg}"
    );

    hang::reset_gpu_fallback_state();
}

/// BL1650: after a second hang, GPU recovery attempts are suppressed — the
/// compositor stays on software permanently until session restart.
#[test]
fn bl1650_recovery_suppressed_after_second_hang() {
    hang::reset_gpu_fallback_state();

    // Two hangs → permanent software.
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    hang::record_gpu_stall_fallback();
    assert!(hang::is_permanent_software());
    assert!(hang::is_software_path_active());

    // Attempt recovery: must be suppressed.
    hang::record_gpu_retry_success();
    assert!(
        hang::is_software_path_active(),
        "BL1650: software path must remain active after suppressed recovery"
    );
    assert!(
        hang::is_permanent_software(),
        "BL1650: permanent software flag must persist after suppressed recovery"
    );
    assert!(
        hang::gpu_hang_diagnostic().is_some(),
        "BL1650: diagnostic must persist after suppressed recovery"
    );

    hang::reset_gpu_fallback_state();
}

/// BL1650: the full lifecycle — first hang recovers normally, second hang
/// locks into permanent software, third hang also stays locked.
#[test]
fn bl1650_full_lifecycle_first_recovers_second_locks_permanently() {
    hang::reset_gpu_fallback_state();

    // Phase 1: Normal operation.
    assert!(!hang::is_software_path_active());
    assert!(!hang::is_permanent_software());
    assert_eq!(hang::gpu_retry_count(), 0);
    assert!(hang::gpu_hang_diagnostic().is_none());

    // Phase 2: First hang → software fallback, recovery succeeds.
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    assert!(hang::is_software_path_active());
    assert_eq!(hang::gpu_retry_count(), 1);
    assert!(!hang::is_permanent_software());

    // Recovery succeeds: back to GPU.
    hang::record_gpu_retry_success();
    assert!(!hang::is_software_path_active(), "GPU must resume after first recovery");
    assert!(!hang::gpu_stall_hook_active(), "hook cleared after recovery");

    // Phase 3: Second hang → permanent software.
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    assert!(hang::is_software_path_active());
    assert_eq!(hang::gpu_retry_count(), 2);
    assert!(hang::is_permanent_software());
    assert!(hang::gpu_hang_diagnostic().is_some());

    // Recovery attempt suppressed.
    hang::record_gpu_retry_success();
    assert!(hang::is_software_path_active(), "must stay on software after second hang");
    assert!(hang::is_permanent_software());

    // Phase 4: Third hang also stays locked.
    hang::record_gpu_stall_fallback();
    assert_eq!(hang::gpu_retry_count(), 3);
    assert!(hang::is_permanent_software());
    hang::record_gpu_retry_success();
    assert!(hang::is_software_path_active(), "must still be on software after third hang");

    hang::reset_gpu_fallback_state();
}

/// BL1650: reset clears permanent software state for test isolation.
#[test]
fn bl1650_reset_clears_permanent_software_state() {
    hang::set_gpu_stall_hook(true);
    hang::record_gpu_stall_fallback();
    hang::record_gpu_stall_fallback();
    assert!(hang::is_permanent_software());

    hang::reset_gpu_fallback_state();

    assert!(!hang::is_permanent_software());
    assert!(!hang::is_software_path_active());
    assert!(!hang::gpu_stall_hook_active());
    assert_eq!(hang::gpu_retry_count(), 0);
    assert!(hang::gpu_hang_diagnostic().is_none());
}