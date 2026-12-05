//! Stacked outputs share x coordinates: unplugging one must not move the other.
use sankasi_compositor::{
    output_workspaces,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows,
};

const BLUE: [u8; 4] = [20, 60, 220, 255];
const GREEN: [u8; 4] = [24, 170, 68, 255];
fn monitor(name: &str, scale: f64) -> OutputConfig {
    OutputConfig {
        name: name.into(),
        physical_size: ((640.0 * scale) as u32, (480.0 * scale) as u32),
        scale,
        ..Default::default()
    }
}
fn add(s: &mut CompositorState, id: WindowId, workspace: usize, color: [u8; 4]) {
    let rect = Rect {
        x: 80,
        y: 80,
        width: 160,
        height: 120,
    };
    windows::add_window(
        s,
        id,
        "stacked hotplug".into(),
        rect,
        "bl572-stacked".into(),
    );
    let w = s.windows.get_mut(&id).unwrap();
    w.geometry = rect;
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels {
        width: 160,
        height: 120,
        scale: 1,
        pixels: color.repeat(160 * 120),
    });
    windows::set_window_workspace(s, id, Some(workspace));
    s.motion.active.clear();
    s.retained.entering.clear();
}
fn ink(s: &mut CompositorState, index: usize, color: [u8; 4]) -> usize {
    let view = s.enter_output_view(index).unwrap();
    let frame = capture_screenshot(s).unwrap();
    let count = frame.chunks_exact(4).filter(|p| *p == color).count();
    s.leave_output_view(view);
    count
}
#[test]
fn bl572_stacked_unplug_preserves_primary_and_minimized_client_returns_to_bound_connector() {
    for y in [-480, 480] {
        for scale in [1.0, 1.25] {
            let mut s = CompositorState::new(monitor("primary", 1.0));
            s.display_modes.reduced_motion = true;
            s.display_modes.reduced_transparency = true;
            s.cursor_position = (5.0, 5.0);
            let primary = s.outputs[0].id;
            let bound = s.register_secondary_output(monitor("stacked", scale), (0, y));
            assert!(windows::set_workspace_output(&mut s, 0, Some(primary)));
            assert!(windows::set_workspace_output(&mut s, 1, Some(bound)));
            assert!(output_workspaces::switch(&mut s, 1, 1));
            assert!(output_workspaces::switch(&mut s, 0, 0));
            add(&mut s, WindowId(1), 0, BLUE);
            add(&mut s, WindowId(2), 1, GREEN);
            windows::set_focus(&mut s, Some(WindowId(1)));
            let primary_rect = s.windows[&WindowId(1)].geometry;
            let primary_ink = ink(&mut s, 0, BLUE);
            assert!(primary_ink > 1000);
            assert!(ink(&mut s, 1, GREEN) > 1000);
            windows::minimize(&mut s, WindowId(2));
            assert_eq!(ink(&mut s, 1, GREEN), 0);
            s.pending_configure.clear();
            assert_eq!(
                s.remove_output_by_name("stacked"),
                1,
                "x overlap must not classify the primary's client as unplugged"
            );
            assert_eq!(s.windows[&WindowId(1)].geometry, primary_rect);
            assert_eq!(ink(&mut s, 0, BLUE), primary_ink);
            assert_eq!(ink(&mut s, 0, GREEN), 0);
            assert!(s.windows[&WindowId(2)].minimized);
            assert_eq!(s.focused_window, Some(WindowId(1)));
            assert_eq!(s.pane.workspace_output(1), Some(bound.0));
            let fallback = s.windows[&WindowId(2)].geometry;
            assert_eq!(
                (fallback.x, fallback.y),
                (80, 80),
                "fallback preserves local placement on stacked outputs"
            );
            assert!(
                s.pending_configure
                    .iter()
                    .any(|(id, ..)| *id == WindowId(2)),
                "migrated client must receive its fallback configure"
            );
            let unrelated = s.register_secondary_output(monitor("unrelated", 1.0), (640, 0));
            assert_ne!(unrelated, bound);
            assert_eq!(ink(&mut s, 1, GREEN), 0);
            let returned = s.register_secondary_output(monitor("stacked", 2.0), (0, y * 2));
            assert_eq!(returned, bound);
            assert!(
                s.windows[&WindowId(2)].minimized,
                "hotplug must not restore a minimized window"
            );
            assert_eq!(ink(&mut s, 2, GREEN), 0);
            windows::activate(&mut s, WindowId(2));
            // BL1640 (4a13e3e35, 28 Nov): under Reduce motion a window that is restored plays the cross-fade (opacity only), so at the
            // instant of activation it is not yet drawn: this test is about where the window returns to, so let the fade finish
            s.motion.active.clear();
            assert_eq!(s.focused_window, Some(WindowId(2)));
            assert_eq!(output_workspaces::active(&s, 0), 0);
            assert_eq!(ink(&mut s, 0, BLUE), primary_ink);
            assert!(
                ink(&mut s, 2, GREEN) > 1000,
                "activation restores actual client pixels on its returning connector"
            );
            assert_eq!(ink(&mut s, 0, GREEN), 0);
            assert_eq!(ink(&mut s, 1, GREEN), 0);
        }
    }
}

#[test]
fn bl572_unplug_keeps_surviving_monitor_pixels_and_visible_focus_when_the_gap_closes() {
    let mut s = CompositorState::new(monitor("primary", 1.0));
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (5.0, 5.0);
    let primary = s.outputs[0].id;
    let middle = s.register_secondary_output(monitor("middle", 1.25), (640, 0));
    let right = s.register_secondary_output(monitor("right", 2.0), (1280, 0));
    for (index, id) in [primary, middle, right].into_iter().enumerate() {
        assert!(windows::set_workspace_output(&mut s, index, Some(id)));
        assert!(output_workspaces::switch(&mut s, index, index));
    }
    add(&mut s, WindowId(1), 0, BLUE);
    add(&mut s, WindowId(2), 1, GREEN);
    const RED: [u8; 4] = [190, 40, 25, 255];
    add(&mut s, WindowId(3), 2, RED);
    let primary_rect = s.windows[&WindowId(1)].geometry;
    let right_rect = s.windows[&WindowId(3)].geometry;
    s.windows.get_mut(&WindowId(3)).unwrap().saved_geometry = Some(right_rect);
    windows::snap_to_tile(&mut s, WindowId(3), sankasi_pane::TileZone::LeftHalf).unwrap();
    let tiled_rect = s.windows[&WindowId(3)].geometry;
    let right_ink = ink(&mut s, 2, RED);
    assert!(right_ink > 1000);
    windows::set_focus(&mut s, Some(WindowId(2)));
    assert_eq!(s.remove_output_by_name("middle"), 1);
    assert_eq!(s.windows[&WindowId(1)].geometry, primary_rect);
    let shifted = Rect {
        x: right_rect.x - 640,
        ..right_rect
    };
    assert_eq!(
        s.windows[&WindowId(3)].geometry,
        Rect {
            x: tiled_rect.x - 640,
            ..tiled_rect
        }
    );
    assert_eq!(s.windows[&WindowId(3)].saved_geometry, Some(shifted));
    let tile = s.pane.tile(3).unwrap();
    assert_eq!(tile.zone, sankasi_pane::TileZone::LeftHalf);
    assert_eq!(
        tile.restore,
        Some(sankasi_pane::Rect {
            x: shifted.x,
            y: shifted.y,
            width: shifted.width,
            height: shifted.height
        })
    );
    assert_eq!(
        windows::tiled_zone(&s, WindowId(3)),
        Some(sankasi_pane::TileZone::LeftHalf)
    );
    assert_eq!(s.outputs[1].id, right);
    assert_eq!(s.outputs[1].position, (640, 0));
    assert_eq!(ink(&mut s, 1, RED), right_ink);
    assert_eq!(ink(&mut s, 0, RED), 0);
    assert_ne!(
        s.focused_window,
        Some(WindowId(2)),
        "keyboard focus cannot stay on a now-hidden disconnected desktop"
    );
    assert!(windows::is_window_visible(
        &s,
        s.focused_window.expect("a visible client remains")
    ));
    assert_eq!(s.pane.workspace_output(1), Some(middle.0));
}

#[test]
fn bl572_maximized_hotplug_preserves_restore_and_never_advertises_interactive_resize() {
    let mut s = CompositorState::new(monitor("primary", 1.0));
    s.display_modes.reduced_motion = true;
    let primary = s.outputs[0].id;
    let bound = s.register_secondary_output(monitor("stacked", 2.0), (0, 480));
    assert!(windows::set_workspace_output(&mut s, 0, Some(primary)));
    assert!(windows::set_workspace_output(&mut s, 1, Some(bound)));
    assert!(output_workspaces::switch(&mut s, 1, 1));
    assert!(output_workspaces::switch(&mut s, 0, 0));
    add(&mut s, WindowId(1), 0, BLUE);
    add(&mut s, WindowId(2), 1, GREEN);
    let original = s.windows[&WindowId(2)].geometry;
    let w = s.windows.get_mut(&WindowId(2)).unwrap();
    w.maximized = true;
    w.saved_geometry = Some(original);
    windows::minimize(&mut s, WindowId(2));
    s.pending_configure.clear();
    assert_eq!(s.remove_output_by_name("stacked"), 1);
    let w = &s.windows[&WindowId(2)];
    assert!(w.maximized && w.minimized);
    assert_eq!(
        w.saved_geometry,
        Some(Rect {
            x: 80,
            y: 80,
            ..original
        })
    );
    assert_eq!(w.geometry, windows::work_area(&s));
    let configures: Vec<_> = s
        .pending_configure
        .iter()
        .filter(|c| c.0 == WindowId(2))
        .collect();
    assert_eq!(configures.len(), 1, "one final-size hotplug configure");
    assert_eq!(
        *configures[0],
        (WindowId(2), w.geometry.width, w.geometry.height, false),
        "hotplug must not set xdg_toplevel::State::Resizing"
    );
}
