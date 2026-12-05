//! BL572: connector identity must survive a gap in the connected output list.
use sankasi_compositor::{
    output_workspaces,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows,
};

const INK: [u8; 4] = [24, 92, 216, 255];

fn config(name: &str, scale: f64) -> OutputConfig {
    OutputConfig {
        name: name.into(),
        physical_size: (800, 600),
        scale,
        ..Default::default()
    }
}

fn painted(s: &mut CompositorState, output: usize) -> usize {
    let view = s.enter_output_view(output).unwrap();
    let frame = capture_screenshot(s).unwrap();
    let count = frame.chunks_exact(4).filter(|pixel| *pixel == INK).count();
    s.leave_output_view(view);
    count
}

#[test]
fn bl572_bound_workspace_returns_to_its_connector_after_an_unrelated_hotplug() {
    let mut s = CompositorState::new(config("primary", 1.0));
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (5.0, 5.0);
    let primary = s.outputs[0].id;
    let home = s.register_secondary_output(config("DP-drawing", 1.0), (800, 0));
    assert!(windows::set_workspace_output(&mut s, 0, Some(primary)));
    assert!(windows::set_workspace_output(&mut s, 1, Some(home)));
    assert!(output_workspaces::switch(&mut s, 1, 1));
    assert!(output_workspaces::switch(&mut s, 0, 0));
    let id = WindowId(91);
    windows::add_window(
        &mut s,
        id,
        "Hotplug drawing".into(),
        Rect {
            x: 80,
            y: 80,
            width: 160,
            height: 120,
        },
        "bl572-hotplug".into(),
    );
    let w = s.windows.get_mut(&id).unwrap();
    w.geometry = Rect {
        x: 80,
        y: 80,
        width: 160,
        height: 120,
    };
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels {
        width: 160,
        height: 120,
        scale: 1,
        pixels: INK.repeat(160 * 120),
    });
    windows::set_window_workspace(&mut s, id, Some(1));
    s.motion.active.clear();
    s.retained.entering.clear();
    assert!(
        painted(&mut s, 1) > 1000,
        "client paints on its bound connector"
    );
    assert_eq!(painted(&mut s, 0), 0);

    assert_eq!(s.remove_output_by_name("DP-drawing"), 1);
    let unrelated = s.register_secondary_output(config("HDMI-projector", 1.0), (800, 0));
    assert_ne!(
        unrelated, home,
        "a removed binding must never attach to a new connector"
    );
    assert_eq!(s.pane.workspace_output(1), Some(home.0));
    assert_eq!(windows::bound_workspace_output(&s, id), None);
    assert_eq!(
        painted(&mut s, 1),
        0,
        "projector cannot paint the disconnected desktop"
    );

    s.pending_configure.clear();
    let returned = s.register_secondary_output(config("DP-drawing", 2.0), (1600, -100));
    assert_eq!(
        returned, home,
        "the same connector regains its workspace identity"
    );
    assert_eq!(windows::bound_workspace_output(&s, id), Some(2));
    assert_eq!(s.window_output[&id], 2);
    assert_eq!(output_workspaces::active(&s, 0), 0);
    assert_eq!(output_workspaces::active(&s, 2), 1);
    assert!(s.pending_configure.iter().any(|(wid, ..)| *wid == id));
    s.motion.active.clear();
    s.motion.ghosts.clear();
    assert!(
        painted(&mut s, 2) > 1000,
        "reconnected 2x output paints the existing client"
    );
    assert_eq!(
        painted(&mut s, 0),
        0,
        "no client pixels remain on the fallback monitor"
    );
    assert_eq!(
        painted(&mut s, 1),
        0,
        "no client pixels leak to the intervening connector"
    );

    // Removing the lower-index projector must not change the returning desktop's identity.
    s.remove_output_by_name("HDMI-projector");
    assert_eq!(windows::bound_workspace_output(&s, id), Some(1));
    assert!(painted(&mut s, 1) > 1000);
}
