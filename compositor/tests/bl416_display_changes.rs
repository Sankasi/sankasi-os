//! BL416: Display changes applied live from Settings > Display: resolution,
//! refresh rate and scale per output through wlr-output-management, with a
//! 15 s 'Keep these settings?' revert; headless tests.
//!
//! Headless tests verify the compositor's display change state contract per
//! docs/backlog.md BL416:
//! 1. OutputConfig holds resolution, refresh rate, scale and transform.
//! 2. PendingDisplayChange snapshots the previous config for revert.
//! 3. Revert restores the previous output configuration exactly.
//! 4. Timeout expiry is detected correctly (is_expired).
//! 5. Output name is preserved across revert.

use sankasi_compositor::config::platform_files::PendingDisplayChange;
use sankasi_compositor::state::OutputConfig;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "BL416-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

#[test]
fn bl416_output_config_holds_display_fields() {
    // OutputConfig must store resolution, refresh rate, scale and
    // transform so the compositor can apply live display changes.
    let cfg = test_output();
    assert_eq!(cfg.physical_size, (1920, 1080), "BL416: resolution must be stored");
    assert_eq!(cfg.refresh_hz, 60, "BL416: refresh rate must be stored");
    assert_eq!(cfg.scale, 1.0, "BL416: scale must be stored");
    assert_eq!(cfg.name, "BL416-TEST", "BL416: output name must be stored");
}

#[test]
fn bl416_pending_change_snapshots_previous_config() {
    // PendingDisplayChange::new must capture the current output config
    // as the previous state for later revert.
    let output = test_output();
    let pending = PendingDisplayChange::new(&output, 15);

    assert_eq!(
        pending.previous.physical_size,
        output.physical_size,
        "BL416: pending change must snapshot resolution"
    );
    assert_eq!(
        pending.previous.refresh_hz,
        output.refresh_hz,
        "BL416: pending change must snapshot refresh rate"
    );
    assert_eq!(
        pending.previous.scale,
        output.scale,
        "BL416: pending change must snapshot scale"
    );
    assert_eq!(
        pending.timeout_secs, 15,
        "BL416: pending change must store the 15s revert timeout"
    );
}

#[test]
fn bl416_revert_restores_previous_output_config() {
    // After a display change, revert must restore the output to its
    // exact previous configuration (resolution, refresh, scale).
    let original = test_output();
    let pending = PendingDisplayChange::new(&original, 15);

    // Simulate applying a new display mode.
    let mut output = OutputConfig {
        name: "BL416-TEST".into(),
        physical_size: (2560, 1440),
        scale: 1.5,
        refresh_hz: 144,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    // Revert back to the original.
    pending.revert(&mut output);

    assert_eq!(
        output.physical_size,
        original.physical_size,
        "BL416: revert must restore original resolution"
    );
    assert_eq!(
        output.refresh_hz,
        original.refresh_hz,
        "BL416: revert must restore original refresh rate"
    );
    assert_eq!(
        output.scale,
        original.scale,
        "BL416: revert must restore original scale"
    );
}

#[test]
fn bl416_timeout_expiry_detected_correctly() {
    // is_expired must return false immediately after creation and
    // true only after the timeout duration has elapsed.
    let output = test_output();
    let pending = PendingDisplayChange::new(&output, 15);

    assert!(
        !pending.is_expired(),
        "BL416: pending change must not be expired immediately after creation"
    );

    // A zero-timeout pending change should be expired immediately.
    let instant_expire = PendingDisplayChange::new(&output, 0);
    // Allow a tiny margin for execution time.
    std::thread::sleep(std::time::Duration::from_millis(5));
    assert!(
        instant_expire.is_expired(),
        "BL416: zero-timeout pending change must be expired"
    );
}

#[test]
fn bl416_revert_preserves_output_name() {
    // The output name must survive a revert cycle — it identifies the
    // physical output and must not be overwritten by the revert.
    let original = test_output();
    let pending = PendingDisplayChange::new(&original, 15);

    let mut output = OutputConfig {
        name: "CHANGED-NAME".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 120,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    pending.revert(&mut output);

    assert_eq!(
        output.name,
        original.name,
        "BL416: revert must restore the original output name"
    );
}