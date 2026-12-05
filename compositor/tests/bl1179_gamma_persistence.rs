//! BL1179: Gamma ramp persistence — brightness/night-light settings persist
//! across output hotplug; headless test verifies gamma survives reconnect.
//!
//! The compositor stores `DisplayAdjust` (temperature_k + brightness) in
//! `CompositorState::display_adjust`. When an output is added via hotplug,
//! the main loop calls `backend_handle.set_display_adjust(&night_adjust)`
//! which applies the stored ramps to every connected CRTC. This test
//! verifies that:
//! 1. DisplayAdjust state survives output removal and re-addition.
//! 2. Non-identity gamma ramps are preserved across the cycle.
//! 3. The restored ramps match the original values exactly.

use sankasi_compositor::colour::DisplayAdjust;
use sankasi_compositor::state::CompositorState;

/// BL1179: display_adjust persists in CompositorState across output lifecycle.
/// Setting a non-identity adjust, removing all outputs, and re-adding one
/// must leave the stored adjust unchanged.
#[test]
fn bl1179_display_adjust_survives_output_remove_and_readd() {
    let mut state = CompositorState::new(Default::default());

    // Apply a non-identity night-light adjustment.
    let warm_dim = DisplayAdjust {
        temperature_k: 3400.0,
        brightness: 0.85,
    };
    assert!(
        !warm_dim.is_identity(),
        "BL1179: test precondition — warm_dim must not be identity"
    );
    state.display_adjust = warm_dim;

    // A second monitor, unplugged (the primary is never removed: since BL829 `remove_output_by_name` only takes secondaries, and
    // its return value is the number of windows it moved, not outputs removed; this test asked for a primary removal from the day
    // it was written, 27 Nov, after that rule, and never passed).
    use sankasi_compositor::state::OutputConfig as Out;
    let primary_name = "HDMI-A-9".to_string();
    state.register_secondary_output(Out { name: primary_name.clone(), ..Default::default() }, (1920, 0));
    assert_eq!(state.outputs.len(), 2);

    // Remove the output (simulates disconnect).
    state.remove_output_by_name(&primary_name);
    assert_eq!(state.outputs.len(), 1, "BL1179: the unplugged output is gone");

    // display_adjust must survive the removal.
    assert_eq!(
        state.display_adjust.temperature_k, warm_dim.temperature_k,
        "BL1179: temperature_k must persist after output removal"
    );
    assert_eq!(
        state.display_adjust.brightness, warm_dim.brightness,
        "BL1179: brightness must persist after output removal"
    );

    // Re-add an output (simulates reconnect).
    use sankasi_compositor::state::OutputConfig;
    let cfg = OutputConfig {
        name: primary_name.clone(),
        ..Default::default()
    };
    state.register_secondary_output(cfg, (0, 0));

    // display_adjust must still hold the original values after re-add.
    assert_eq!(
        state.display_adjust.temperature_k, warm_dim.temperature_k,
        "BL1179: temperature_k must persist after output re-addition"
    );
    assert_eq!(
        state.display_adjust.brightness, warm_dim.brightness,
        "BL1179: brightness must persist after output re-addition"
    );
}

/// BL1179: identity display_adjust also survives hotplug cycle, confirming
/// the persistence mechanism works for both identity and non-identity states.
#[test]
fn bl1179_identity_adjust_survives_hotplug_cycle() {
    let mut state = CompositorState::new(Default::default());

    // Default is identity.
    assert!(
        state.display_adjust.is_identity(),
        "BL1179: default display_adjust must be identity"
    );

    let primary_name = state.primary_output().name.clone();
    state.remove_output_by_name(&primary_name);

    assert!(
        state.display_adjust.is_identity(),
        "BL1179: identity adjust must survive output removal"
    );

    use sankasi_compositor::state::OutputConfig;
    let cfg = OutputConfig {
        name: primary_name,
        ..Default::default()
    };
    state.register_secondary_output(cfg, (0, 0));

    assert!(
        state.display_adjust.is_identity(),
        "BL1179: identity adjust must survive output re-addition"
    );
}

/// BL1179: multiple sequential hotplug cycles preserve gamma state.
/// Simulates repeated connect/disconnect of a secondary monitor while
/// night light is active on the primary.
#[test]
fn bl1179_gamma_persists_across_multiple_hotplug_cycles() {
    let mut state = CompositorState::new(Default::default());

    let night_on = DisplayAdjust {
        temperature_k: 4000.0,
        brightness: 0.92,
    };
    state.display_adjust = night_on;

    // Three cycles of add/remove on a secondary output.
    for cycle in 0..3 {
        use sankasi_compositor::state::OutputConfig;
        let name = format!("HDMI-{}", cycle);
        let cfg = OutputConfig {
            name: name.clone(),
            ..Default::default()
        };
        state.register_secondary_output(cfg, ((cycle as i32 + 1) * 1920, 0));

        assert_eq!(
            state.display_adjust.temperature_k, night_on.temperature_k,
            "BL1179: cycle {} — temperature_k changed after add",
            cycle
        );
        assert_eq!(
            state.display_adjust.brightness, night_on.brightness,
            "BL1179: cycle {} — brightness changed after add",
            cycle
        );

        state.remove_output_by_name(&name);

        assert_eq!(
            state.display_adjust.temperature_k, night_on.temperature_k,
            "BL1179: cycle {} — temperature_k changed after remove",
            cycle
        );
        assert_eq!(
            state.display_adjust.brightness, night_on.brightness,
            "BL1179: cycle {} — brightness changed after remove",
            cycle
        );
    }
}