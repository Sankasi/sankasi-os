//! Queued monitor commands must keep desktop identity across workspace deletion.
use sankasi_compositor::state::{
    ClientBufferPixels, CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId,
};
use sankasi_compositor::{output_workspaces, shell, windows};

fn desktop() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        scale: 1.0,
        ..Default::default()
    });
    state.outputs.push(OutputInfo {
        id: OutputId(5728),
        config: OutputConfig {
            physical_size: (800, 600),
            scale: 1.25,
            ..Default::default()
        },
        position: (640, 0),
        active: true,
        primary: false,
    });
    state.display_modes.reduced_motion = true;
    state.cursor_position = (-100.0, -100.0);
    state
        .pane
        .set_workspace_output(0, Some(state.outputs[0].id.0));
    state.pane.set_workspace_output(1, Some(5728));
    for (id, workspace, x, color) in [
        (WindowId(1), 2, 80, [20, 60, 220, 255]),
        (WindowId(2), 3, 320, [180, 30, 20, 255]),
    ] {
        let geometry = Rect {
            x,
            y: 80,
            width: 160,
            height: 120,
        };
        windows::add_window(
            &mut state,
            id,
            "Queued workspace".into(),
            geometry,
            "bl572-cx8".into(),
        );
        let window = state.windows.get_mut(&id).unwrap();
        window.geometry = geometry;
        window.chrome = false;
        window.ssd_radius = 0;
        window.focus_t = None;
        window.client_pixels = Some(ClientBufferPixels {
            width: 160,
            height: 120,
            scale: 1,
            pixels: color.repeat(160 * 120),
        });
        windows::set_window_workspace(&mut state, id, Some(workspace));
    }
    state.motion.active.clear();
    state.retained.entering.clear();
    assert!(output_workspaces::switch(&mut state, 1, 1));
    output_workspaces::tick_with_slots(&mut state, &[4, 7]);
    state
}

fn pixel(state: &mut CompositorState, output: usize, at: (u32, u32)) -> [u8; 4] {
    let view = state.enter_output_view(output).unwrap();
    let frame = shell::capture_screenshot(state).unwrap();
    let scale = state.output.scale;
    let offset = (((at.1 as f64 * scale).round() as u32 * state.output.physical_size.0
        + (at.0 as f64 * scale).round() as u32)
        * 4) as usize;
    let result = frame[offset..offset + 4].try_into().unwrap();
    state.leave_output_view(view);
    result
}

#[test]
#[serial_test::serial]
fn queued_binding_follows_the_same_desktop_after_an_earlier_desktop_is_deleted() {
    let mut state = desktop();
    let requested = state.pane.workspaces()[2];
    let decoy = state.pane.workspaces()[3];
    assert_eq!(
        output_workspaces::command("assign-workspace-output 7 2"),
        "ok"
    );
    // A temporary render view now defers accepted commands. The desktop's
    // identity must survive both that delay and the following index shift.
    let view = state.enter_output_view(0).unwrap();
    output_workspaces::tick_with_slots(&mut state, &[4, 7]);
    assert_eq!(state.pane.workspace_output(2), None);
    assert_eq!(state.windows[&WindowId(1)].geometry.x, 80);
    state.leave_output_view(view);
    assert!(windows::remove_workspace(&mut state, 0));
    assert_eq!(state.pane.workspaces()[1], requested);
    assert_eq!(state.pane.workspaces()[2], decoy);
    output_workspaces::tick_with_slots(&mut state, &[4, 7]);
    assert_eq!(
        state.pane.workspace_output(1),
        Some(5728),
        "bind the accepted desktop, whose index shifted"
    );
    assert_eq!(
        state.pane.workspace_output(2),
        None,
        "never bind the desktop that inherited its index"
    );
    assert_eq!(output_workspaces::window_output(&state, WindowId(1)), 1);
    assert_eq!(output_workspaces::window_output(&state, WindowId(2)), 0);
    assert_eq!(state.windows[&WindowId(1)].geometry.x, 720);
    assert_eq!(state.windows[&WindowId(2)].geometry.x, 320);
    assert_eq!(pixel(&mut state, 1, (120, 120)), [20, 60, 220, 255]);
    assert_ne!(pixel(&mut state, 0, (120, 120)), [20, 60, 220, 255]);
}

#[test]
#[serial_test::serial]
fn queued_switch_selects_the_same_desktop_after_an_earlier_desktop_is_deleted() {
    let mut state = desktop();
    let requested = state.pane.workspaces()[2];
    assert_eq!(
        output_workspaces::command("switch-workspace-output 4 2"),
        "ok"
    );
    assert!(windows::remove_workspace(&mut state, 0));
    output_workspaces::tick_with_slots(&mut state, &[4, 7]);
    let active = output_workspaces::active(&state, 0);
    assert_eq!(
        state.pane.workspaces()[active],
        requested,
        "select identity captured when the request was accepted"
    );
    assert_eq!(
        output_workspaces::active(&state, 1),
        0,
        "the other monitor keeps its selected desktop"
    );
    assert_eq!(state.focused_window, Some(WindowId(1)));
    assert_eq!(pixel(&mut state, 0, (120, 120)), [20, 60, 220, 255]);
    assert_ne!(pixel(&mut state, 0, (360, 120)), [180, 30, 20, 255]);
}

#[test]
#[serial_test::serial]
fn deleting_the_requested_desktop_drops_queued_binding_and_switch_commands() {
    for command in ["assign-workspace-output 7 2", "switch-workspace-output 4 2"] {
        let mut state = desktop();
        assert_eq!(output_workspaces::command(command), "ok");
        assert!(windows::remove_workspace(&mut state, 2));
        let before = state.output_workspaces.clone();
        let focus = state.focused_window;
        let geometries: Vec<_> = state
            .windows
            .iter()
            .map(|(id, w)| (*id, w.geometry))
            .collect();
        output_workspaces::tick_with_slots(&mut state, &[4, 7]);
        assert_eq!(
            state.output_workspaces, before,
            "a deleted desktop cannot redirect a queued request: {command}"
        );
        assert_eq!(state.focused_window, focus);
        assert_eq!(
            state.pane.workspace_output(2),
            None,
            "the remaining desktop never inherits the deleted desktop's command"
        );
        for (id, geometry) in geometries {
            assert_eq!(state.windows[&id].geometry, geometry);
        }
    }
}

#[test]
#[serial_test::serial]
fn a_new_desktop_at_the_same_index_never_inherits_a_deleted_desktops_command() {
    for command in ["assign-workspace-output 7 3", "switch-workspace-output 4 3"] {
        let mut state = desktop();
        let deleted = state.pane.workspaces()[3];
        assert_eq!(output_workspaces::command(command), "ok");
        assert!(windows::remove_workspace(&mut state, 3));
        let replacement = windows::add_workspace(&mut state);
        assert_eq!(replacement, 3);
        assert_ne!(state.pane.workspaces()[replacement], deleted);
        let before = state.output_workspaces.clone();
        output_workspaces::tick_with_slots(&mut state, &[4, 7]);
        assert_eq!(
            state.output_workspaces, before,
            "never replay a deleted desktop's command onto its replacement: {command}"
        );
        assert_eq!(state.pane.workspace_output(replacement), None);
    }
}
