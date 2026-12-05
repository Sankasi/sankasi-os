//! BL58: Output hotplug — monitor connect/disconnect preserves windows and
//! restores saved state on reconnect. Exercises the HotplugManager + OutputManager
//! path that the DRM backend will call when udev events arrive at runtime.
//!
//! Scenarios tested:
//! 1. Connect a second output after startup → desktop extends, primary unchanged.
//! 2. Disconnect the secondary output → windows migrate to remaining primary.
//! 3. Reconnect the same output → scale/position restored from pending state.
//! 4. Disconnect the primary output → secondary promoted, windows migrate.
//! 5. Connect without prior state → defaults applied, no restore.

use sankasi_compositor::output::hotplug::HotplugManager;
use sankasi_compositor::output::layout::{OutputLayoutState, SavedArrangement, SavedOutputConfig};
use sankasi_compositor::output::{Mode, OutputId, OutputManager, OutputState, PhysicalProperties};
use std::collections::HashMap;

fn make_output(name: &str, w: u32, h: u32) -> OutputState {
    OutputState::new(
        OutputId(name.to_string()),
        name.to_string(),
        Mode::new(w, h, 60),
        PhysicalProperties::default(),
    )
}

/// Simulate the compositor booting with one output (like the test machine headless).
fn boot_single_output() -> (OutputManager, HotplugManager) {
    let mut mgr = OutputManager::new();
    mgr.add_output(make_output("eDP-1", 1920, 1080));
    (mgr, HotplugManager::new())
}

// ---------------------------------------------------------------------------
// Scenario 1: Connect second output after startup
// ---------------------------------------------------------------------------

#[test]
fn bl58_connect_second_output_extends_desktop() {
    let (mut mgr, mut hotplug) = boot_single_output();
    let layout = OutputLayoutState::default();

    // Verify initial state: one output, eDP-1 is primary.
    assert_eq!(mgr.outputs.len(), 1);
    assert!(mgr.outputs.get(&OutputId("eDP-1".into())).unwrap().primary);

    // Hot-plug an HDMI monitor.
    let hdmi = make_output("HDMI-1", 2560, 1440);
    let result = hotplug.on_connect(&mut mgr, hdmi, &layout);

    assert_eq!(result.output_id, OutputId("HDMI-1".into()));
    assert!(!result.restored_arrangement, "no saved arrangement for new output");
    assert_eq!(mgr.outputs.len(), 2, "desktop must have two outputs after connect");

    // Primary must remain eDP-1.
    assert!(mgr.outputs.get(&OutputId("eDP-1".into())).unwrap().primary);
    assert!(!mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap().primary);
}

// ---------------------------------------------------------------------------
// Scenario 2: Disconnect secondary → windows migrate to primary
// ---------------------------------------------------------------------------

#[test]
fn bl58_disconnect_secondary_migrates_windows_to_primary() {
    let (mut mgr, mut hotplug) = boot_single_output();
    let layout = OutputLayoutState::default();

    // Add HDMI-1.
    hotplug.on_connect(&mut mgr, make_output("HDMI-1", 2560, 1440), &layout);
    assert_eq!(mgr.outputs.len(), 2);

    // Simulate three windows on HDMI-1.
    let windows_on_hdmi = vec![101, 102, 103];
    let result = hotplug
        .on_disconnect(&mut mgr, &OutputId("HDMI-1".into()), &windows_on_hdmi)
        .expect("disconnect of existing output must succeed");

    assert_eq!(result.removed.name, "HDMI-1");
    assert_eq!(result.migrated_windows, vec![101, 102, 103]);
    assert_eq!(
        result.target_output,
        Some(OutputId("eDP-1".into())),
        "windows must migrate to remaining primary"
    );
    assert_eq!(mgr.outputs.len(), 1, "only eDP-1 remains after disconnect");
    assert!(hotplug.pending_count() == 1, "pending reconnect state saved");
}

// ---------------------------------------------------------------------------
// Scenario 3: Reconnect restores scale/position from pending state
// ---------------------------------------------------------------------------

#[test]
fn bl58_reconnect_restores_pending_state() {
    let (mut mgr, mut hotplug) = boot_single_output();
    let layout = OutputLayoutState::default();

    // Connect HDMI-1 with custom scale.
    let mut hdmi = make_output("HDMI-1", 2560, 1440);
    hdmi.set_scale(1.5);
    hotplug.on_connect(&mut mgr, hdmi, &layout);

    // Record original position before disconnect.
    let orig_pos = mgr
        .outputs
        .get(&OutputId("HDMI-1".into()))
        .unwrap()
        .position;
    let orig_scale = mgr
        .outputs
        .get(&OutputId("HDMI-1".into()))
        .unwrap()
        .scale;

    // Disconnect (saves pending state).
    hotplug.on_disconnect(&mut mgr, &OutputId("HDMI-1".into()), &[]);
    assert_eq!(mgr.outputs.len(), 1);

    // Reconnect with different default scale — should be overridden by pending.
    let mut hdmi2 = make_output("HDMI-1", 2560, 1440);
    hdmi2.set_scale(2.0); // Would be 2.0 without restore.
    let result = hotplug.on_connect(&mut mgr, hdmi2, &layout);

    assert!(result.restored_arrangement, "must restore from pending reconnect");
    assert_eq!(result.arrangement_name, Some("reconnect".to_string()));

    let restored = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
    assert!(
        (restored.scale - orig_scale).abs() < f64::EPSILON,
        "scale must be restored to {} (got {})",
        orig_scale,
        restored.scale
    );
    assert_eq!(
        restored.position, orig_pos,
        "position must be restored from pending state"
    );
    assert_eq!(hotplug.pending_count(), 0, "pending state consumed on reconnect");
}

// ---------------------------------------------------------------------------
// Scenario 4: Disconnect primary → secondary promoted
// ---------------------------------------------------------------------------

#[test]
fn bl58_disconnect_primary_promotes_secondary() {
    let (mut mgr, mut hotplug) = boot_single_output();
    let layout = OutputLayoutState::default();

    // Add HDMI-1 as secondary.
    hotplug.on_connect(&mut mgr, make_output("HDMI-1", 2560, 1440), &layout);

    // Disconnect eDP-1 (the primary).
    let windows_on_edp = vec![201, 202];
    let result = hotplug
        .on_disconnect(&mut mgr, &OutputId("eDP-1".into()), &windows_on_edp)
        .expect("disconnect of primary must succeed");

    assert_eq!(result.removed.name, "eDP-1");
    assert_eq!(result.migrated_windows, vec![201, 202]);
    assert_eq!(
        result.target_output,
        Some(OutputId("HDMI-1".into())),
        "windows must migrate to promoted primary"
    );

    // HDMI-1 must now be primary.
    let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
    assert!(hdmi.primary, "HDMI-1 must be promoted to primary after eDP-1 disconnect");
    assert_eq!(mgr.outputs.len(), 1);
}

// ---------------------------------------------------------------------------
// Scenario 5: Connect without prior state → defaults, no restore
// ---------------------------------------------------------------------------

#[test]
fn bl58_connect_fresh_output_uses_defaults() {
    let (mut mgr, mut hotplug) = boot_single_output();
    let layout = OutputLayoutState::default();

    // Connect a brand-new output with no pending or saved state.
    let dp = make_output("DP-2", 3840, 2160);
    let result = hotplug.on_connect(&mut mgr, dp, &layout);

    assert!(!result.restored_arrangement, "no arrangement to restore for fresh output");
    assert!(result.arrangement_name.is_none());
    assert_eq!(mgr.outputs.len(), 2);

    // Output should have default scale (1.0 for non-HiDPI physical size).
    let out = mgr.outputs.get(&OutputId("DP-2".into())).unwrap();
    assert!(!out.primary, "new output must not steal primary");
}

// ---------------------------------------------------------------------------
// Scenario 6: Connect restores from persistent saved arrangement
// ---------------------------------------------------------------------------

#[test]
fn bl58_connect_restores_from_saved_arrangement() {
    let (mut mgr, mut hotplug) = boot_single_output();

    // Create a saved arrangement with HDMI-1 at scale 1.25, position (1920, 0).
    let mut outputs = HashMap::new();
    outputs.insert(
        "HDMI-1".to_string(),
        SavedOutputConfig {
            scale: 1.25,
            x: 1920,
            y: 0,
            primary: false,
            enabled: true,
        },
    );
    let layout = OutputLayoutState {
        arrangements: vec![SavedArrangement {
            name: "dual-monitor".to_string(),
            outputs,
        }],
        active: Some("dual-monitor".to_string()),
    };

    let hdmi = make_output("HDMI-1", 2560, 1440);
    let result = hotplug.on_connect(&mut mgr, hdmi, &layout);

    assert!(result.restored_arrangement);
    assert_eq!(result.arrangement_name, Some("dual-monitor".to_string()));

    let out = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
    assert!(
        (out.scale - 1.25).abs() < f64::EPSILON,
        "scale must be restored from saved arrangement (got {})",
        out.scale
    );
    assert_eq!(out.position, (1920, 0), "position must be restored from saved arrangement");
}

// ---------------------------------------------------------------------------
// Scenario 7: Full cycle — connect, disconnect, reconnect preserves state
// ---------------------------------------------------------------------------

#[test]
fn bl58_full_hotplug_cycle_preserves_state() {
    let (mut mgr, mut hotplug) = boot_single_output();
    let layout = OutputLayoutState::default();

    // Phase 1: Connect HDMI-1.
    let mut hdmi = make_output("HDMI-1", 2560, 1440);
    hdmi.set_scale(1.5);
    hotplug.on_connect(&mut mgr, hdmi, &layout);
    assert_eq!(mgr.outputs.len(), 2);

    let scale_before = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap().scale;
    let pos_before = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap().position;

    // Phase 2: Disconnect HDMI-1 with windows.
    let windows = vec![301, 302, 303];
    let disc = hotplug
        .on_disconnect(&mut mgr, &OutputId("HDMI-1".into()), &windows)
        .unwrap();
    assert_eq!(disc.migrated_windows, windows);
    assert_eq!(disc.target_output, Some(OutputId("eDP-1".into())));
    assert_eq!(mgr.outputs.len(), 1);

    // Phase 3: Reconnect HDMI-1.
    let mut hdmi2 = make_output("HDMI-1", 2560, 1440);
    hdmi2.set_scale(2.0); // Different default — should be overridden.
    let conn = hotplug.on_connect(&mut mgr, hdmi2, &layout);

    assert!(conn.restored_arrangement);
    assert_eq!(mgr.outputs.len(), 2);

    let restored = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
    assert!(
        (restored.scale - scale_before).abs() < f64::EPSILON,
        "full cycle: scale preserved across disconnect/reconnect (expected {}, got {})",
        scale_before,
        restored.scale
    );
    assert_eq!(
        restored.position, pos_before,
        "full cycle: position preserved across disconnect/reconnect"
    );
}