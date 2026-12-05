//! The chooser reports local desktops and changes one monitor without hiding another.
use sankasi_compositor::{output_workspaces as workspaces, state::{CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId}, windows};
fn state() -> CompositorState {
    let first = OutputConfig { name: "left".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, ..Default::default() };
    let mut state = CompositorState::new(first.clone());
    state.outputs.push(OutputInfo { id: OutputId(2), config: OutputConfig { name: "right".into(), ..first }, position: (1280, 0), active: true, primary: false });
    state.pane.set_workspace_output(1, Some(0));
    state.pane.set_workspace_output(2, Some(2));
    for (id, output, workspace) in [(1, 0, 0), (2, 1, 0), (3, 1, 2)] {
        windows::add_window(&mut state, WindowId(id), format!("window {id}"),
            Rect { x: 100 + output as i32 * 1280, y: 100, width: 200, height: 200 }, "bl508".into());
        state.window_output.insert(WindowId(id), output);
        windows::set_window_workspace(&mut state, WindowId(id), Some(workspace));
    }
    state
}
#[test]
fn bl508_chooser_uses_local_indices_and_only_changes_the_selected_monitor() {
    let mut state = state();
    state.pane.set_workspace_output(0, Some(0));
    assert_eq!(workspaces::snapshot(&state, 1).unwrap().active, None,
        "a monitor with no shown local desktop must not falsely highlight its first tile");
    state.pane.set_workspace_output(0, None);
    workspaces::tick(&mut state);
    let left = workspaces::snapshot(&state, 0).unwrap(); let right = workspaces::snapshot(&state, 1).unwrap();
    assert_eq!(left.ids, vec![0, 1, 3]); assert_eq!(right.ids, vec![0, 2, 3]);
    assert_eq!(workspaces::command("switch-workspace-output 0 2"), "error workspace is not on output");
    assert_eq!(workspaces::command("switch-workspace-output 1 2"), "ok");
    workspaces::tick(&mut state);
    assert_eq!(workspaces::active(&state, 0), 0); assert_eq!(workspaces::active(&state, 1), 2);
    assert!(windows::is_window_visible(&state, WindowId(1)), "left window stays visible");
    assert!(!windows::is_window_visible(&state, WindowId(2)), "old right workspace is hidden");
    assert!(windows::is_window_visible(&state, WindowId(3)), "new right workspace is shown");
    let right = workspaces::snapshot(&state, 1).unwrap(); assert_eq!(right.ids[right.active.unwrap()], 2);
    assert_eq!(state.focused_window, Some(WindowId(3)), "focus follows the selected local desktop");
    state.window_output.remove(&WindowId(3));
    let view = state.enter_output_view(1).unwrap();
    assert_eq!(workspaces::window_output(&state, WindowId(3)), 1, "view-local geometry must retain global monitor identity");
    assert!(windows::is_window_visible(&state, WindowId(3)));
    state.leave_output_view(view);
    state.window_output.insert(WindowId(3), 1);
    assert!(workspaces::switch(&mut state, 0, 2) == false, "other output's bound desktop cannot be selected");
    assert!(workspaces::switch(&mut state, 0, 3));
    assert_eq!(workspaces::active(&state, 1), 2);
    state.motion.active.clear(); state.motion.ghosts.clear();
    let before = sankasi_compositor::gpu::base_signature(&state, None).expect("static scene has a GPU signature");
    assert!(workspaces::switch(&mut state, 1, 3));
    assert_eq!(state.pane.active_workspace(), 3, "global pane selection remains the same");
    assert_ne!(Some(before), sankasi_compositor::gpu::base_signature(&state, None), "local selection invalidates GPU capture caches even with an unchanged global pane workspace");
    assert!(workspaces::switch(&mut state, 1, 2));
    state.cursor_position = (100.0, 100.0);
    windows::add_window(&mut state, WindowId(4), "new left".into(), Rect { x: 100, y: 100, width: 200, height: 200 }, "bl508-new".into());
    assert_eq!(windows::window_workspace(&state, WindowId(4)), 3, "new windows inherit their monitor's selected desktop");
    assert!(windows::is_window_visible(&state, WindowId(4)));
    assert_eq!(workspaces::command("new-workspace-output 1"), "ok"); workspaces::tick(&mut state);
    let new = state.pane.workspaces().len() - 1;
    assert_eq!(state.pane.workspace_output(new), Some(2));
    assert!(!workspaces::snapshot(&state, 0).unwrap().ids.contains(&new));
    assert_eq!(workspaces::active(&state, 0), 3); assert_eq!(workspaces::active(&state, 1), new);
    state.pane.set_workspace_staging(3, true);
    assert!(!workspaces::snapshot(&state, 0).unwrap().ids.contains(&3), "staging desktops stay out of the chooser");
    workspaces::tick_with_slots(&mut state, &[0, 4]);
    assert!(workspaces::command("workspace-view 4").starts_with("ok "));
    assert_eq!(workspaces::command("workspace-view 1"), "error unknown output");
    assert_eq!(workspaces::command("switch-workspace-output 4 2"), "ok");
    // A monitor can change its current array position between enqueue and apply.
    state.outputs.swap(0, 1);
    workspaces::tick_with_slots(&mut state, &[4, 0]);
    assert_eq!(workspaces::active(&state, 0), 2, "the request follows stable output identity");
    assert_eq!(workspaces::active(&state, 1), 3);
}
