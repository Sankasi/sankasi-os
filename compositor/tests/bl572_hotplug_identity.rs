//! A removed connector's workspace must never bind to an unrelated new monitor.
use sankasi_compositor::{
    output_workspaces,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows,
};

#[test]
fn bl572_unrelated_hotplug_never_inherits_a_disconnected_workspace_identity() {
    let mut state = CompositorState::new(OutputConfig {
        name: "eDP-1".into(),
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    state.cursor_position = (-100.0, -100.0);
    let monitor = |name: &str| OutputConfig {
        name: name.into(),
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    };
    let bound = state.register_secondary_output(monitor("DP-1"), (640, 0));
    assert!(windows::set_workspace_output(&mut state, 1, Some(bound)));
    let id = WindowId(170);
    windows::add_window(
        &mut state,
        id,
        "bound client".into(),
        Rect {
            x: 80,
            y: 100,
            width: 200,
            height: 160,
        },
        "bl572-identity".into(),
    );
    let window = state.windows.get_mut(&id).unwrap();
    window.chrome = false;
    window.ssd_radius = 0;
    window.focus_t = None;
    window.client_pixels = Some(ClientBufferPixels {
        width: 200,
        height: 160,
        scale: 1,
        pixels: [24, 170, 68, 255].repeat(200 * 160),
    });
    state.motion.active.clear();
    windows::set_window_workspace(&mut state, id, Some(1));
    assert_eq!(windows::output_for_window(&state, id), 1);
    assert_eq!(state.remove_output_by_name("DP-1"), 1);
    assert_eq!(state.pane.workspace_output(1), Some(bound.0));
    let fallback = state.windows[&id].geometry;
    let unrelated = state.register_secondary_output(monitor("HDMI-A-1"), (640, 0));
    assert_ne!(
        unrelated, bound,
        "a new connector must not reuse an unplugged workspace's identity"
    );
    assert!(
        !output_workspaces::snapshot(&state, 1)
            .unwrap()
            .ids
            .contains(&1),
        "the unrelated monitor must not advertise the disconnected monitor's desktop"
    );
    windows::set_window_workspace(&mut state, id, Some(1));
    assert_eq!(
        state.windows[&id].geometry, fallback,
        "an absent destination must not teleport the bound client"
    );
    assert_eq!(windows::output_for_window(&state, id), 0);
    state.remove_output_by_name("HDMI-A-1");
    let restored = state.register_secondary_output(monitor("DP-1"), (640, 0));
    assert_eq!(
        restored, bound,
        "reconnecting the original connector restores its stable identity"
    );
    windows::set_window_workspace(&mut state, id, Some(1));
    assert_eq!(windows::output_for_window(&state, id), 1);
    assert_eq!(state.windows[&id].geometry.x, fallback.x + 640);
    assert_eq!(windows::window_workspace(&state, id), 1);
    assert!(output_workspaces::switch(&mut state, 1, 1));
    let rect = state.windows[&id].geometry;
    let view = state.enter_output_view(1).unwrap();
    let frame = capture_screenshot(&state).unwrap();
    let pixel = (((rect.y + 10) as u32 * 640 + (rect.x - 640 + 10) as u32) * 4) as usize;
    assert_eq!(
        &frame[pixel..pixel + 4],
        &[24, 170, 68, 255],
        "the reconnected workspace paints its actual client buffer"
    );
    state.leave_output_view(view);
}

#[test]
fn bl572_connector_identities_survive_multiple_unplug_and_reconnect_cycles() {
    let mut state = CompositorState::new(OutputConfig {
        name: "eDP-1".into(),
        ..Default::default()
    });
    let mut known = Vec::new();
    for name in ["DP-1", "HDMI-A-1", "DP-2", "HDMI-A-2"] {
        let config = OutputConfig {
            name: name.into(),
            ..Default::default()
        };
        let id = state.register_secondary_output(config.clone(), (1920, 0));
        assert!(
            known.iter().all(|(_, previous)| *previous != id),
            "new connectors get distinct identities"
        );
        assert_eq!(
            state.register_secondary_output(config, (1920, 0)),
            id,
            "duplicate registration retains identity"
        );
        assert_eq!(state.outputs.len(), 2, "a connector appears once");
        known.push((name, id));
        state.remove_output_by_name(name);
    }
    for (name, id) in known.into_iter().rev() {
        assert_eq!(
            state.register_secondary_output(
                OutputConfig {
                    name: name.into(),
                    ..Default::default()
                },
                (1920, 0)
            ),
            id
        );
        state.remove_output_by_name(name);
    }
}
