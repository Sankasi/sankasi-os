//! BL572: actual two-output workspace moves, configuration and CPU pixels.
use sankasi_compositor::{
    output_workspaces,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    windows,
};

fn state() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "left".into(),
        physical_size: (1024, 768),
        scale: 1.0,
        ..Default::default()
    });
    state.outputs.push(OutputInfo {
        id: OutputId(42),
        config: OutputConfig {
            name: "right".into(),
            physical_size: (1600, 1200),
            scale: 2.0,
            ..Default::default()
        },
        position: (1024, -120),
        active: true,
        primary: false,
    });
    state.display_modes.reduced_motion = true;
    state.display_modes.reduced_transparency = true;
    state
}
fn add(state: &mut CompositorState, id: WindowId) {
    let geometry = Rect {
        x: 100,
        y: 120,
        width: 300,
        height: 200,
    };
    windows::add_window(
        state,
        id,
        "bound workspace".into(),
        geometry,
        "bl572".into(),
    );
    let window = state.windows.get_mut(&id).unwrap();
    window.geometry = geometry;
    window.maximized = false;
    window.chrome = false;
    window.ssd_radius = 0;
    window.client_pixels = Some(ClientBufferPixels {
        width: 300,
        height: 200,
        scale: 1,
        pixels: [36, 160, 72, 255].repeat(300 * 200),
    });
    window.client_seq = sankasi_compositor::state::next_commit();
    state.motion.active.clear();
    windows::set_window_workspace(state, id, Some(0));
}
fn pixel(state: &CompositorState, x: usize, y: usize) -> [u8; 4] {
    let frame = sankasi_compositor::shell::capture_screenshot(state).unwrap();
    let i = (y * state.output.physical_size.0 as usize + x) * 4;
    frame[i..i + 4].try_into().unwrap()
}

#[test]
fn bl572_move_follows_bound_workspace_and_renders_on_scaled_offset_output() {
    let mut state = state();
    assert!(windows::set_workspace_output(
        &mut state,
        2,
        Some(OutputId(42))
    ));
    assert!(output_workspaces::switch(&mut state, 1, 2));
    assert!(output_workspaces::switch(&mut state, 0, 0));
    let id = WindowId(1);
    add(&mut state, id);
    windows::set_focus(&mut state, Some(id));
    state.pending_configure.clear();
    assert_eq!(pixel(&state, 150, 160), [36, 160, 72, 255]);
    assert!(windows::move_window_to_workspace(&mut state, id, 2));
    assert_eq!(state.window_output[&id], 1);
    assert_eq!(
        state.windows[&id].geometry,
        Rect {
            x: 1124,
            y: 0,
            width: 300,
            height: 200
        }
    );
    assert_eq!(
        state.focused_window,
        Some(id),
        "moving to the right monitor's shown workspace preserves visible focus"
    );
    assert!(windows::is_window_visible(&state, id));
    assert_eq!(output_workspaces::active(&state, 0), 0);
    assert_eq!(output_workspaces::active(&state, 1), 2);
    assert!(state.pending_configure.contains(&(id, 300, 200, false)));
    assert_ne!(
        pixel(&state, 150, 160),
        [36, 160, 72, 255],
        "old output no longer paints the moved client"
    );
    let view = state.enter_output_view(1).unwrap();
    assert_eq!(
        pixel(&state, 500, 440),
        [36, 160, 72, 255],
        "logical position and client pixels use the target's 2x scale"
    );
    state.leave_output_view(view);
    assert!(windows::move_window_to_workspace(&mut state, id, 0));
    assert_eq!(
        state.windows[&id].geometry,
        Rect {
            x: 1124,
            y: 0,
            width: 300,
            height: 200
        },
        "unbound desktops preserve the window's current output"
    );
}

#[test]
fn bl572_rebinding_existing_windows_validates_identity_and_preserves_restore() {
    let mut state = state();
    let id = WindowId(2);
    add(&mut state, id);
    windows::set_window_workspace(&mut state, id, Some(1));
    let original = state.windows[&id].geometry;
    state.windows.get_mut(&id).unwrap().saved_geometry = Some(original);
    // The binding uses connector identity, even if the backend's array order changed.
    state.outputs.swap(0, 1);
    assert!(windows::set_workspace_output(
        &mut state,
        1,
        Some(OutputId(42))
    ));
    let expected = Rect {
        x: 1124,
        y: 0,
        ..original
    };
    assert_eq!(state.windows[&id].geometry, expected);
    assert_eq!(state.windows[&id].saved_geometry, Some(expected));
    assert_eq!(state.window_output[&id], 0);
    assert!(!windows::set_workspace_output(
        &mut state,
        1,
        Some(OutputId(999))
    ));
    assert!(!windows::set_workspace_output(
        &mut state,
        99,
        Some(OutputId(42))
    ));
    assert_eq!(state.pane.workspace_output(1), Some(42));
    assert_eq!(state.windows[&id].geometry, expected);
    let view = state.enter_output_view(0).unwrap();
    assert!(!windows::set_workspace_output(
        &mut state,
        1,
        Some(OutputId(0))
    ));
    state.leave_output_view(view);
    assert_eq!(state.pane.workspace_output(1), Some(42));
    assert_eq!(state.windows[&id].geometry, expected);
    state.outputs[0].active = false;
    assert!(!windows::set_workspace_output(
        &mut state,
        1,
        Some(OutputId(42))
    ));
    assert!(windows::set_workspace_output(&mut state, 1, None));
    assert_eq!(
        state.windows[&id].geometry, expected,
        "unbinding does not teleport clients"
    );
}

#[test]
fn bl572_fullscreen_maximized_and_tiled_clients_fit_the_target_logical_bounds() {
    for chrome in [false, true] {
        for primary in [false, true] {
            for mode in ["fullscreen", "maximized", "tile"] {
                let mut state = state();
                if primary {
                    state.desktop_primary = Some("right".into());
                }
                let id = WindowId(3);
                add(&mut state, id);
                state.windows.get_mut(&id).unwrap().chrome = chrome;
                let old = state.windows[&id].geometry;
                if mode == "fullscreen" {
                    state.windows.get_mut(&id).unwrap().fullscreen = true;
                } else if mode == "maximized" {
                    state.windows.get_mut(&id).unwrap().maximized = true;
                } else {
                    let zone = sankasi_pane::TileZone::LeftHalf;
                    let geometry = windows::zone_client_rect(&state, chrome, zone);
                    state.windows.get_mut(&id).unwrap().geometry = geometry;
                    state.windows.get_mut(&id).unwrap().tiled = true;
                    state.tile_zone.insert(id, zone);
                    state.pane.set_tile(
                        id.0,
                        zone,
                        Some(sankasi_pane::Rect {
                            x: old.x,
                            y: old.y,
                            width: old.width,
                            height: old.height,
                        }),
                    );
                }
                assert!(windows::set_workspace_output(
                    &mut state,
                    1,
                    Some(OutputId(42))
                ));
                assert!(windows::move_window_to_workspace(&mut state, id, 1));
                let got = state.windows[&id].geometry;
                let top = if mode == "fullscreen" {
                    0
                } else {
                    windows::TOP_BAR_HEIGHT
                };
                let title = if chrome && mode != "fullscreen" {
                    sankasi_compositor::ssd::TITLEBAR_HEIGHT
                } else {
                    0
                };
                // the target area: x 1024, y -120 + the top bar, 800 wide, the rest of the 600 px
                let (ex, ey, ew, eh) = if mode == "tile" {
                    // BL3160 insets every snap zone by the 8 px SNAP_MARGIN, so the left half is the zone of the pane crate in that area
                    let a = sankasi_pane::Rect {
                        x: 1024,
                        y: -120 + top as i32,
                        width: 800,
                        height: 600 - top,
                    };
                    let r = sankasi_pane::tile_rect(sankasi_pane::TileZone::LeftHalf, a);
                    (r.x, r.y + title as i32, r.width, r.height.saturating_sub(title).max(1))
                } else {
                    (1024, -120 + (top + title) as i32, 800, 600 - top - title)
                };
                assert_eq!(got.x, ex, "{mode}, chrome {chrome}");
                assert_eq!(got.width, ew, "{mode}, chrome {chrome}");
                assert_eq!(got.y, ey, "{mode}, chrome {chrome}");
                assert_eq!(got.height, eh, "{mode}, chrome {chrome}");
                assert_eq!(
                    state.output.physical_size,
                    (1024, 768),
                    "target sizing restores the compositor's base output config"
                );
                assert!(state.pending_configure.contains(&(
                    id,
                    got.width,
                    got.height,
                    mode == "maximized"
                )));
                if mode == "tile" {
                    let restore = state.pane.tile(id.0).unwrap().restore.unwrap();
                    assert_eq!(
                        (restore.x, restore.y, restore.width, restore.height),
                        (1124, 0, 300, 200)
                    );
                    assert_eq!(
                        windows::tiled_zone(&state, id),
                        Some(sankasi_pane::TileZone::LeftHalf)
                    );
                }
                assert!(state.wayland_dirty);
            }
        }
    }
}

#[test]
fn bl572_bound_global_switch_keeps_other_monitor_and_new_windows_follow() {
    let mut state = state();
    assert!(windows::set_workspace_output(
        &mut state,
        1,
        Some(OutputId(0))
    ));
    assert!(windows::set_workspace_output(
        &mut state,
        2,
        Some(OutputId(42))
    ));
    assert!(output_workspaces::switch(&mut state, 0, 1));
    windows::switch_workspace(&mut state, 2);
    assert_eq!(output_workspaces::active(&state, 0), 1);
    assert_eq!(output_workspaces::active(&state, 1), 2);
    assert!(
        state.workspace_transit.is_none(),
        "monitor-local switches never start a global slide"
    );
    // A rule/direct admission on the bound workspace is placed there even
    // before the client has committed any pixels.
    state.output_workspaces.clear();
    assert!(state.pane.switch_workspace(2));
    let id = WindowId(10);
    windows::add_window(
        &mut state,
        id,
        "new on bound workspace".into(),
        Rect {
            x: 100,
            y: 120,
            width: 300,
            height: 200,
        },
        "bl572-new".into(),
    );
    assert_eq!(state.pane.assigned_workspace(id.0), Some(2));
    assert_eq!(state.window_output[&id], 1);
    let geometry = state.windows[&id].geometry;
    assert!(geometry.x >= 1024 && geometry.x + geometry.width as i32 <= 1824);
    assert!(geometry.y >= -120 && geometry.y + geometry.height as i32 <= 480);
}

#[test]
fn bl572_rebinding_focus_never_leaves_keyboard_on_a_hidden_window() {
    let mut state = state();
    assert!(windows::set_workspace_output(
        &mut state,
        2,
        Some(OutputId(42))
    ));
    assert!(output_workspaces::switch(&mut state, 1, 2));
    assert!(output_workspaces::switch(&mut state, 0, 0));
    let (moved, peer) = (WindowId(20), WindowId(21));
    add(&mut state, moved);
    add(&mut state, peer);
    windows::set_window_workspace(&mut state, peer, Some(2));
    windows::set_focus(&mut state, Some(peer));
    windows::set_focus(&mut state, Some(moved));
    assert!(windows::set_workspace_output(
        &mut state,
        0,
        Some(OutputId(42))
    ));
    assert!(!windows::is_window_visible(&state, moved));
    assert!(windows::is_window_visible(&state, peer));
    assert_eq!(state.focused_window, Some(peer));
}

/// BL3704: a tiled client moved to a bound output keeps the 8 px snap margin of BL3160 on the target (the old test expected the bare half).
#[test]
fn bl3704_a_tiled_client_on_the_bound_output_keeps_the_snap_margin() {
    let mut state = state();
    let id = WindowId(3);
    add(&mut state, id);
    let zone = sankasi_pane::TileZone::LeftHalf;
    let geometry = windows::zone_client_rect(&state, false, zone);
    state.windows.get_mut(&id).unwrap().geometry = geometry;
    state.windows.get_mut(&id).unwrap().tiled = true;
    state.tile_zone.insert(id, zone);
    assert!(windows::set_workspace_output(&mut state, 1, Some(OutputId(42))));
    assert!(windows::move_window_to_workspace(&mut state, id, 1));
    let got = state.windows[&id].geometry;
    assert_eq!(got.x, 1024 + sankasi_pane::SNAP_MARGIN as i32);
}
