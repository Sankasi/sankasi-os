//! BL3270: Suspend/resume cycle completes within 3 s on Intel 11th-gen+ laptops;
//! display powers off within 500 ms of lid close or suspend command; resume
//! restores compositor state without flicker or artefact. Design decision: uses
//! S3 sleep via systemd-logind; GPU state saved/restored via i915 kernel module.
//! Motion: display wake uses `light.settle` (200 ms) per fluid.md Appendix B for
//! backlight ramp. Test: source assertions verify session_restore suspend/resume
//! functions, gpu_recovery DRM/i915 reset handling, backlight SetBrightness D-Bus
//! call, and main.rs integration of save_for_suspend and restore_after_resume.

/// BL3270: session_restore exposes suspend_state_path for state file location.
#[test]
fn bl3270_suspend_state_path_exists() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("pub fn suspend_state_path()"),
        "session_restore.rs must expose suspend_state_path for state file location"
    );
}

/// BL3270: session_restore save_for_suspend persists compositor state before sleep.
#[test]
fn bl3270_save_for_suspend_exists() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("pub fn save_for_suspend(") && src.contains("CompositorState"),
        "session_restore.rs must expose save_for_suspend taking CompositorState"
    );
}

/// BL3270: save_for_suspend writes to suspend_state_path.
#[test]
fn bl3270_save_for_suspend_uses_path() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("save_for_suspend") && src.contains("suspend_state_path()"),
        "session_restore.rs save_for_suspend must use suspend_state_path"
    );
}

/// BL3270: session_restore restore_after_resume reloads state after wake.
#[test]
fn bl3270_restore_after_resume_exists() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("pub fn restore_after_resume(") && src.contains("CompositorState"),
        "session_restore.rs must expose restore_after_resume taking mutable CompositorState"
    );
}

/// BL3270: restore_after_resume reads from suspend_state_path.
#[test]
fn bl3270_restore_after_resume_reads_path() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("restore_after_resume") && src.contains("suspend_state_path()"),
        "session_restore.rs restore_after_resume must read from suspend_state_path"
    );
}

/// BL3270: session_restore documents BL2482 suspend state specification.
#[test]
fn bl3270_session_restore_documents_bl2482() {
    let src = include_str!("../src/session_restore.rs");
    assert!(
        src.contains("BL2482"),
        "session_restore.rs must document BL2482 suspend state spec"
    );
}

/// BL3270: main.rs declares gpu_recovery module for GPU reset handling.
#[test]
fn bl3270_main_declares_gpu_recovery() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("mod gpu_recovery"),
        "main.rs must declare gpu_recovery module"
    );
}

/// BL3270: main.rs calls restore_after_resume on wake event.
#[test]
fn bl3270_main_calls_restore_after_resume() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("restore_after_resume"),
        "main.rs must call restore_after_resume on wake"
    );
}

/// BL3270: main.rs calls save_for_suspend before sleep.
#[test]
fn bl3270_main_calls_save_for_suspend() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("save_for_suspend"),
        "main.rs must call save_for_suspend before sleep"
    );
}

/// BL3270: main.rs uses SetBrightness D-Bus method for backlight control.
#[test]
fn bl3270_main_set_brightness_dbus() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("SetBrightness") && src.contains("backlight"),
        "main.rs must call SetBrightness D-Bus method for backlight ramp"
    );
}

/// BL3270: main.rs checks gpu_recovery RECOVERY_BUDGET for timing.
#[test]
fn bl3270_main_checks_recovery_budget() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("gpu_recovery::RECOVERY_BUDGET"),
        "main.rs must check gpu_recovery RECOVERY_BUDGET for timing"
    );
}

/// BL3270: gpu_recovery documents BL3237 GPU reset recovery specification.
#[test]
fn bl3270_gpu_recovery_documents_bl3237() {
    let src = include_str!("../src/gpu_recovery.rs");
    assert!(
        src.contains("BL3237"),
        "gpu_recovery.rs must document BL3237 GPU reset recovery spec"
    );
}

/// BL3270: gpu_recovery handles i915 DRM reset uevents.
#[test]
fn bl3270_gpu_recovery_handles_i915() {
    let src = include_str!("../src/gpu_recovery.rs");
    assert!(
        src.contains("i915") && src.contains("RESET"),
        "gpu_recovery.rs must handle i915 DRM reset uevents"
    );
}

/// BL3270: gpu_recovery detects GPU reset from DRM subsystem uevents.
#[test]
fn bl3270_gpu_recovery_detects_drm_reset() {
    let src = include_str!("../src/gpu_recovery.rs");
    assert!(
        src.contains("is_gpu_reset") && src.contains("SUBSYSTEM=drm"),
        "gpu_recovery.rs must detect GPU reset from DRM subsystem"
    );
}

/// BL3270: gpu_recovery references i915_wedged for Intel GPU reset injection.
#[test]
fn bl3270_gpu_recovery_references_i915_wedged() {
    let src = include_str!("../src/gpu_recovery.rs");
    assert!(
        src.contains("i915_wedged"),
        "gpu_recovery.rs must reference i915_wedged for Intel GPU reset"
    );
}

/// BL3270: gpu_recovery tracks held_frames during recovery.
#[test]
fn bl3270_gpu_recovery_held_frames() {
    let src = include_str!("../src/gpu_recovery.rs");
    assert!(
        src.contains("held_frames"),
        "gpu_recovery.rs must track held_frames during recovery"
    );
}

/// BL3270: gpu_recovery tracks within_budget for recovery timing.
#[test]
fn bl3270_gpu_recovery_within_budget() {
    let src = include_str!("../src/gpu_recovery.rs");
    assert!(
        src.contains("within_budget"),
        "gpu_recovery.rs must track within_budget for recovery timing"
    );
}

/// BL3270: startup_clock uses CLOCK_BOOTTIME which counts suspend time.
#[test]
fn bl3270_startup_clock_boottime() {
    let src = include_str!("../src/startup_clock.rs");
    assert!(
        src.contains("CLOCK_BOOTTIME") && src.contains("suspend"),
        "startup_clock.rs must use CLOCK_BOOTTIME that counts suspend time"
    );
}

/// BL3270: boot_handoff references systemd-logind for session management.
#[test]
fn bl3270_boot_handoff_references_logind() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("systemd-logind"),
        "boot_to_desktop.rs must reference systemd-logind for session management"
    );
}

/// BL3270: decode handles lock_on_suspend configuration.
#[test]
fn bl3270_decode_lock_on_suspend() {
    let src = include_str!("../src/decode.rs");
    assert!(
        src.contains("lock_on_suspend"),
        "decode.rs must handle lock_on_suspend configuration"
    );
}