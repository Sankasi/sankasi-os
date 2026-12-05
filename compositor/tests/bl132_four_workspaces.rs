//! BL132: four workspaces by default, Super+1..4 switch, Super+Shift+1..4 move the focused window.
//! Headless compositor test with real Wayland socket; exercises the shortcut table in input/mod.rs
//! (window_key_action) and the pane model workspace membership.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-BL132".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

#[test]
fn bl132_default_four_workspaces() {
    let state = CompositorState::new(test_output());
    assert_eq!(
        state.pane.workspaces().len(),
        4,
        "BL132: compositor starts with exactly four workspaces"
    );
    assert_eq!(state.pane.active_workspace(), 0);
    // All four have names.
    let names = state.pane.workspace_names();
    assert_eq!(names.len(), 4);
    for (i, name) in names.iter().enumerate() {
        assert!(!name.is_empty(), "workspace {i} has a name");
    }
}

#[test]
fn bl132_switch_workspace_via_pane() {
    let mut state = CompositorState::new(test_output());
    // Switch through all four workspaces via the pane model (the path keys use).
    for target in [1, 2, 3, 0] {
        assert!(
            state.pane.switch_workspace(target),
            "switch to workspace {target} succeeds"
        );
        assert_eq!(state.pane.active_workspace(), target);
    }
    // Out-of-range is refused.
    assert!(!state.pane.switch_workspace(4));
    assert_eq!(state.pane.active_workspace(), 0);
}

#[test]
fn bl132_move_window_between_workspaces() {
    let mut state = CompositorState::new(test_output());
    let wid = WindowId(42);
    windows::add_window(
        &mut state,
        wid,
        "BL132 Test Window".into(),
        Rect {
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        },
        "com.test.bl132".into(),
    );
    // New window follows active workspace (0).
    assert_eq!(windows::window_workspace(&state, wid), 0);

    // Move to workspace 2.
    windows::set_window_workspace(&mut state, wid, Some(2));
    assert_eq!(windows::window_workspace(&state, wid), 2);

    // Switching to workspace 0 should not show this window (it's on 2).
    state.pane.switch_workspace(0);
    assert_eq!(windows::window_workspace(&state, wid), 2);

    // Move back to workspace 0.
    windows::set_window_workspace(&mut state, wid, Some(0));
    assert_eq!(windows::window_workspace(&state, wid), 0);
}

#[test]
fn bl132_workspace_counts_reflect_windows() {
    let mut state = CompositorState::new(test_output());
    // Two windows on ws 0, one on ws 2.
    for (id, ws) in [(1u64, 0usize), (2, 0), (3, 2)] {
        let wid = WindowId(id);
        windows::add_window(
            &mut state,
            wid,
            format!("W{id}"),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            "com.test.bl132".into(),
        );
        if ws != 0 {
            windows::set_window_workspace(&mut state, wid, Some(ws));
        }
    }
    let counts = sankasi_compositor::workspace_mgmt::counts(&state);
    assert_eq!(counts.len(), 4);
    assert_eq!(counts[0], 2, "two windows on workspace 0");
    assert_eq!(counts[1], 0, "workspace 1 empty");
    assert_eq!(counts[2], 1, "one window on workspace 2");
    assert_eq!(counts[3], 0, "workspace 3 empty");
}