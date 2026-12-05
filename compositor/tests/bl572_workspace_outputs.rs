//! BL572: actual placement and composed pixels across two logical output spaces.
use sankasi_compositor::{
    output_workspaces,
    shell::capture_screenshot,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    windows,
};
fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    s.outputs.push(OutputInfo {
        id: OutputId(9),
        config: OutputConfig {
            physical_size: (800, 600),
            scale: 1.25,
            ..Default::default()
        },
        position: (640, 100),
        active: true,
        primary: false,
    });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (5.0, 5.0);
    s.pane.set_workspace_output(0, Some(s.outputs[0].id.0));
    s.pane.set_workspace_output(1, Some(9));
    for (id, color, x) in [
        (1, [20u8, 60, 220, 255], 80),
        (2, [180u8, 30, 20, 255], 320),
    ] {
        windows::add_window(
            &mut s,
            WindowId(id),
            format!("BL572 {id}"),
            Rect {
                x,
                y: 80,
                width: 160,
                height: 120,
            },
            "bl572".into(),
        );
        let w = s.windows.get_mut(&WindowId(id)).unwrap();
        w.geometry = Rect {
            x,
            y: 80,
            width: 160,
            height: 120,
        };
        w.chrome = false;
        w.ssd_radius = 0;
        w.focus_t = None;
        w.client_pixels = Some(ClientBufferPixels {
            width: 160,
            height: 120,
            scale: 1,
            pixels: color.repeat(160 * 120),
        });
        windows::set_window_workspace(&mut s, WindowId(id), Some(0));
    }
    s.motion.active.clear();
    s.retained.entering.clear();
    assert!(output_workspaces::switch(&mut s, 1, 1));
    windows::set_focus(&mut s, Some(WindowId(1)));
    s
}
fn pixel(s: &mut CompositorState, output: usize, at: (u32, u32)) -> [u8; 4] {
    let view = s.enter_output_view(output).unwrap();
    let (width, _) = s.output.physical_size;
    let scale = s.output.scale;
    let frame = capture_screenshot(s).unwrap();
    let i = (((at.1 as f64 * scale).round() as u32) * width + (at.0 as f64 * scale).round() as u32)
        as usize
        * 4;
    let p = frame[i..i + 4].try_into().unwrap();
    s.leave_output_view(view);
    p
}
#[test]
fn bl572_window_follows_bound_workspace_and_is_drawn_only_on_its_destination() {
    let mut s = state();
    assert_eq!(pixel(&mut s, 0, (120, 120)), [20, 60, 220, 255]);
    let before = pixel(&mut s, 1, (120, 120));
    assert_ne!(before, [20, 60, 220, 255]);
    assert!(windows::move_window_to_workspace(&mut s, WindowId(1), 1));
    assert_eq!(
        s.windows[&WindowId(1)].geometry,
        Rect {
            x: 720,
            y: 180,
            width: 160,
            height: 120
        }
    );
    assert_eq!(output_workspaces::window_output(&s, WindowId(1)), 1);
    assert_eq!(windows::window_workspace(&s, WindowId(1)), 1);
    assert!(windows::is_window_visible(&s, WindowId(1)));
    assert_eq!(
        s.focused_window,
        Some(WindowId(1)),
        "visible destination keeps focus"
    );
    assert_eq!(pixel(&mut s, 1, (120, 120)), [20, 60, 220, 255]);
    assert_ne!(pixel(&mut s, 0, (120, 120)), [20, 60, 220, 255]);
    assert_eq!(pixel(&mut s, 0, (360, 120)), [180, 30, 20, 255]);
    assert!(s
        .pending_configure
        .iter()
        .any(|(id, w, h, _)| *id == WindowId(1) && (*w, *h) == (160, 120)));
    assert!(windows::move_window_to_workspace(&mut s, WindowId(1), 0));
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 80);
    assert_eq!(pixel(&mut s, 0, (120, 120)), [20, 60, 220, 255]);
}
#[test]
fn bl572_binding_request_uses_output_slots_and_carries_all_workspace_members() {
    let mut s = state();
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 7 0"),
        "ok"
    );
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(s.pane.workspace_output(0), Some(9));
    assert_eq!(output_workspaces::active(&s, 1), 0);
    assert_ne!(output_workspaces::active(&s, 0), 0);
    for id in [WindowId(1), WindowId(2)] {
        assert_eq!(output_workspaces::window_output(&s, id), 1);
        assert!(windows::is_window_visible(&s, id));
    }
    assert_eq!(pixel(&mut s, 1, (120, 120)), [20, 60, 220, 255]);
    assert_eq!(pixel(&mut s, 1, (360, 120)), [180, 30, 20, 255]);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 99 0"),
        "error unknown output"
    );
    assert_eq!(
        output_workspaces::command("assign-workspace-output 7 999"),
        "error unknown workspace"
    );
}
#[test]
fn bl572_fullscreen_restores_locally_and_invalid_destinations_do_not_mutate() {
    let mut s = state();
    let id = WindowId(1);
    let original = s.windows[&id].geometry;
    s.windows.get_mut(&id).unwrap().fullscreen = true;
    s.windows.get_mut(&id).unwrap().saved_geometry = Some(original);
    assert!(windows::move_window_to_workspace(&mut s, id, 1));
    assert_eq!(
        s.windows[&id].geometry,
        Rect {
            x: 640,
            y: 100,
            width: 640,
            height: 480
        }
    );
    assert_eq!(
        s.windows[&id].saved_geometry,
        Some(Rect {
            x: 720,
            y: 180,
            ..original
        })
    );
    let geometry = s.windows[&id].geometry;
    s.outputs[0].active = false;
    assert!(!output_workspaces::assign(&mut s, 1, 0));
    assert!(!output_workspaces::assign(&mut s, 999, 1));
    assert_eq!(s.windows[&id].geometry, geometry);
    assert_eq!(s.pane.workspace_output(1), Some(9));
    s.outputs[0].active = true;
    s.windows.get_mut(&id).unwrap().fullscreen = false;
    s.windows.get_mut(&id).unwrap().maximized = true;
    assert!(windows::move_window_to_workspace(&mut s, id, 0));
    assert_eq!(
        s.windows[&id].geometry,
        Rect {
            x: 0,
            y: windows::TOP_BAR_HEIGHT as i32,
            width: 640,
            height: 480 - windows::TOP_BAR_HEIGHT
        }
    );
    assert_eq!(s.windows[&id].saved_geometry, Some(original));
}

#[test]
fn bl572_tiled_windows_keep_their_zone_and_floating_windows_fit_negative_outputs() {
    let mut s = state();
    let id = WindowId(1);
    windows::snap_to_tile(&mut s, id, windows::TileZone::LeftHalf).unwrap();
    assert!(windows::move_window_to_workspace(&mut s, id, 1));
    assert_eq!(
        windows::tiled_zone(&s, id),
        Some(windows::TileZone::LeftHalf)
    );
    assert_eq!(s.windows[&id].geometry.x, 640);
    assert_eq!(s.windows[&id].geometry.width, 320);
    let restore = s.pane.tile(id.0).unwrap().restore.unwrap();
    assert_eq!((restore.x, restore.y), (720, 180));
    let other = WindowId(2);
    s.outputs[1].position = (-300, -150);
    s.outputs[1].config.physical_size = (375, 250); // 300x200 logical
    s.windows.get_mut(&other).unwrap().chrome = true;
    s.windows.get_mut(&other).unwrap().geometry = Rect {
        x: 600,
        y: 400,
        width: 500,
        height: 350,
    };
    s.window_output.insert(other, 0);
    assert!(windows::move_window_to_workspace(&mut s, other, 1));
    let r = s.windows[&other].geometry;
    assert!(r.x >= -300 && r.x as i64 + r.width as i64 <= 0);
    assert!(
        r.y >= -150
            + windows::TOP_BAR_HEIGHT as i32
            + sankasi_compositor::ssd::TITLEBAR_HEIGHT as i32
    );
    assert!(r.y as i64 + r.height as i64 <= 50);
    assert_eq!(output_workspaces::window_output(&s, other), 1);
}

#[test]
fn bl572_hidden_destination_returns_focus_to_a_visible_window_on_the_other_monitor() {
    let mut s = state();
    assert!(output_workspaces::switch(&mut s, 1, 3));
    windows::set_focus(&mut s, Some(WindowId(1)));
    assert!(windows::move_window_to_workspace(&mut s, WindowId(1), 1));
    assert!(!windows::is_window_visible(&s, WindowId(1)));
    assert!(windows::is_window_visible(&s, WindowId(2)));
    assert_eq!(s.focused_window, Some(WindowId(2)));
}

#[test]
fn bl572_queued_bindings_keep_output_identity_when_bar_slots_change() {
    let mut s = state();
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 7 0"),
        "ok"
    );
    // Slot 7 names the left bar by the next frame. The accepted request still
    // belongs to the right output's stable id, captured when it was queued.
    output_workspaces::tick_with_slots(&mut s, &[7, 4]);
    assert_eq!(s.pane.workspace_output(0), Some(9));
    assert_eq!(output_workspaces::active(&s, 1), 0);
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 720);
    assert_eq!(s.windows[&WindowId(2)].geometry.x, 960);
    assert_eq!(pixel(&mut s, 1, (120, 120)), [20, 60, 220, 255]);
    assert_eq!(pixel(&mut s, 1, (360, 120)), [180, 30, 20, 255]);
}

#[test]
fn bl572_disconnected_binding_destination_drops_its_pending_request() {
    let mut s = state();
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 7 0"),
        "ok"
    );
    let geometry: Vec<_> = [WindowId(1), WindowId(2)]
        .into_iter()
        .map(|id| (id, s.windows[&id].geometry))
        .collect();
    let binding = s.pane.workspace_output(0);
    s.outputs[1].active = false;
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(s.pane.workspace_output(0), binding);
    for (id, before) in geometry {
        assert_eq!(s.windows[&id].geometry, before);
    }
    assert_eq!(output_workspaces::snapshot(&s, 1), None);
    assert_eq!(
        output_workspaces::command("assign-workspace-output 7 0"),
        "error unknown output"
    );
    // Reconnecting must not replay a request accepted before disconnection.
    s.outputs[1].active = true;
    output_workspaces::tick_with_slots(&mut s, &[4, 7]);
    assert_eq!(s.pane.workspace_output(0), binding);
    assert_eq!(s.windows[&WindowId(1)].geometry.x, 80);
    assert_eq!(pixel(&mut s, 0, (120, 120)), [20, 60, 220, 255]);
}
