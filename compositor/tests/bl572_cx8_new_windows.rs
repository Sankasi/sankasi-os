//! Newly mapped clients must obey their workspace's monitor binding too.
use sankasi_compositor::{
    output_workspaces,
    shell::capture_screenshot,
    shell_clients::Bind,
    state::{
        ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
    },
    window_rules::WindowRule,
    windows,
};
const OLD: [u8; 4] = [30, 90, 210, 255];
const NEW: [u8; 4] = [40, 180, 110, 255];
fn pixels(s: &mut CompositorState, id: WindowId, color: [u8; 4]) {
    let w = s.windows.get_mut(&id).unwrap();
    w.client_pixels = Some(ClientBufferPixels {
        width: w.geometry.width,
        height: w.geometry.height,
        scale: 1,
        pixels: color.repeat(w.geometry.width as usize * w.geometry.height as usize),
    });
}
fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "primary".into(),
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    s.outputs.push(OutputInfo {
        id: OutputId(9),
        config: OutputConfig {
            name: "secondary".into(),
            physical_size: (900, 600),
            scale: 1.5,
            ..Default::default()
        },
        position: (-600, 80),
        active: true,
        primary: false,
    });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (10.0, 10.0);
    for (workspace, output) in [(0, s.outputs[0].id.0), (1, 9), (2, 9)] {
        s.pane.set_workspace_output(workspace, Some(output));
    }
    assert!(output_workspaces::switch(&mut s, 0, 0));
    assert!(output_workspaces::switch(&mut s, 1, 1));
    windows::add_window(
        &mut s,
        WindowId(1),
        "existing primary".into(),
        Rect {
            x: 80,
            y: 100,
            width: 200,
            height: 140,
        },
        "bl572-cx8-existing".into(),
    );
    windows::set_window_workspace(&mut s, WindowId(1), Some(0));
    s.windows.get_mut(&WindowId(1)).unwrap().chrome = false;
    pixels(&mut s, WindowId(1), OLD);
    windows::set_focus(&mut s, Some(WindowId(1)));
    s.motion.active.clear();
    s.retained.entering.clear();
    s
}
fn frame(s: &mut CompositorState, output: usize) -> (Vec<u8>, u32, f64) {
    let view = s.enter_output_view(output).unwrap();
    let result = (
        capture_screenshot(s).unwrap(),
        s.output.physical_size.0,
        s.output.scale,
    );
    s.leave_output_view(view);
    result
}
fn at(frame: &(Vec<u8>, u32, f64), x: f64, y: f64) -> [u8; 4] {
    let i =
        ((y * frame.2).round() as usize * frame.1 as usize + (x * frame.2).round() as usize) * 4;
    frame.0[i..i + 4].try_into().unwrap()
}
fn launch(s: &mut CompositorState, workspace: Option<usize>) {
    if let Some(workspace) = workspace {
        s.window_rules.rules.push(WindowRule {
            app_id: "bl572-cx8-new".into(),
            workspace: Some(workspace),
            maximized: Some(false),
            floating: Some(true),
            opacity: None,
            animation: None,
            title_regex: None,
            window_type: None,
            force_position: None,
            force_size: None,
            skip_taskbar: None,
            always_on_top: None,
        });
    }
    windows::add_bound_window(
        s,
        WindowId(2),
        "new bound client".into(),
        Rect {
            x: 80,
            y: 100,
            width: 320,
            height: 180,
        },
        "bl572-cx8-new".into(),
        &Bind {
            app: "bl572-cx8-new".into(),
            store: true,
            label: None,
        },
    );
    pixels(s, WindowId(2), NEW);
    s.motion.active.clear();
    s.retained.entering.clear();
}
#[test]
fn bl572_new_rule_and_pointer_workspace_clients_are_drawn_on_the_bound_monitor() {
    for rule in [Some(1), None] {
        let mut s = state();
        if rule.is_none() {
            s.cursor_position = (-500.0, 150.0);
        }
        launch(&mut s, rule);
        let id = WindowId(2);
        assert_eq!(windows::window_workspace(&s, id), 1);
        assert_eq!(
            output_workspaces::window_output(&s, id),
            1,
            "new client must follow its assigned desktop, rule={rule:?}"
        );
        assert!(windows::is_window_visible(&s, id));
        assert_eq!(s.focused_window, Some(id));
        let r = s.windows[&id].geometry;
        assert!(r.x >= -600 && r.x + r.width as i32 <= 0);
        assert!(
            r.y >= 80
                + windows::TOP_BAR_HEIGHT as i32
                + sankasi_compositor::ssd::TITLEBAR_HEIGHT as i32
        );
        assert!(r.y + r.height as i32 <= 480);
        let secondary = frame(&mut s, 1);
        assert_eq!(
            at(
                &secondary,
                (r.x + 600) as f64 + r.width as f64 / 2.0,
                (r.y - 80) as f64 + r.height as f64 / 2.0
            ),
            NEW
        );
        let primary = frame(&mut s, 0);
        assert_eq!(at(&primary, 120.0, 140.0), OLD);
        assert!(
            !primary.0.chunks_exact(4).any(|p| p == NEW),
            "new client cannot leak onto the primary"
        );
    }
}
#[test]
fn bl572_new_client_on_hidden_bound_desktop_preserves_visible_focus_and_pixels() {
    let mut s = state();
    let overlay = sankasi_compositor::state::ShellSurfaceId(77);
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut s,
        overlay,
        sankasi_compositor::state::ShellKind::Launcher,
        Rect {
            x: 400,
            y: 40,
            width: 100,
            height: 100,
        },
        3,
        0,
        None,
        "bl572-cx8-overlay".into(),
    );
    sankasi_compositor::layer_shell::set_layer_buffer(
        &mut s,
        overlay,
        ClientBufferPixels {
            width: 100,
            height: 100,
            scale: 1,
            pixels: [70u8, 80, 100, 255].repeat(100 * 100),
        },
    );
    assert!(s.shell_surfaces[&overlay].visible);
    let before = [frame(&mut s, 0), frame(&mut s, 1)];
    launch(&mut s, Some(2));
    assert_eq!(windows::window_workspace(&s, WindowId(2)), 2);
    assert_eq!(output_workspaces::window_output(&s, WindowId(2)), 1);
    assert!(!windows::is_window_visible(&s, WindowId(2)));
    assert!(
        s.shell_surfaces[&overlay].visible,
        "a hidden launch must not dismiss the visible desktop's overlay"
    );
    assert_eq!(
        s.focused_window,
        Some(WindowId(1)),
        "a hidden new client must not steal keyboard focus"
    );
    for (output, expected) in before.iter().enumerate() {
        assert!(
            frame(&mut s, output).0 == expected.0,
            "hidden launch changed output {output}"
        );
    }
    windows::activate(&mut s, WindowId(2));
    assert!(
        !s.shell_surfaces[&overlay].visible,
        "explicit activation should still dismiss the overlay"
    );
    assert_eq!(output_workspaces::active(&s, 0), 0);
    assert_eq!(output_workspaces::active(&s, 1), 2);
    assert!(windows::is_window_visible(&s, WindowId(2)));
    assert_eq!(s.focused_window, Some(WindowId(2)));
    let r = s.windows[&WindowId(2)].geometry;
    let secondary = frame(&mut s, 1);
    assert_eq!(
        at(
            &secondary,
            (r.x + 600) as f64 + r.width as f64 / 2.0,
            (r.y - 80) as f64 + r.height as f64 / 2.0
        ),
        NEW
    );
    assert_eq!(at(&frame(&mut s, 0), 120.0, 140.0), OLD);
}
