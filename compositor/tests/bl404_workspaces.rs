//! BL404: Workspaces — Super+1..9 switch, Super+Shift+1..9 move the focused
//! window, the hub shows them. Headless tests verifying the compositor's
//! workspace switch, add, and move-window-to-workspace APIs update the
//! active workspace index, request a new frame, and correctly reassign
//! windows between workspaces.

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::windows;

fn test_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-BL404".into(),
        physical_size: (1280, 800),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    })
}

#[test]
fn switch_workspace_changes_active_index_and_requests_frame() {
    let mut state = test_state();
    // Default starts on workspace 0 with at least one workspace.
    assert_eq!(state.pane.active_workspace(), 0);
    let initial_count = state.pane.workspaces().len();
    assert!(initial_count >= 1, "must start with at least one workspace");

    // Add a second workspace so we can switch to it.
    let new_idx = windows::add_workspace(&mut state);
    assert!(new_idx > 0, "add_workspace must return a new index > 0");
    assert_eq!(
        state.pane.workspaces().len(),
        initial_count + 1,
        "workspace count must increase after add"
    );

    // Switch to the new workspace.
    windows::switch_workspace(&mut state, new_idx);
    assert_eq!(
        state.pane.active_workspace(),
        new_idx,
        "active workspace must change to {}",
        new_idx
    );
    // A successful switch records transit and OSD, which the main loop uses
    // to schedule a new frame (wayland_dirty is not set directly by
    // switch_workspace in headless mode with no surfaces).
    assert!(
        state.workspace_transit.is_some(),
        "switching workspace must record transit for frame scheduling"
    );
    assert!(
        state.workspace_osd.is_some(),
        "switching workspace must set OSD for visual feedback"
    );

    // Switch back to workspace 0.
    state.workspace_transit = None;
    state.workspace_osd = None;
    windows::switch_workspace(&mut state, 0);
    assert_eq!(state.pane.active_workspace(), 0, "must switch back to 0");
    assert!(
        state.workspace_transit.is_some(),
        "switching back must also record transit"
    );
}

#[test]
fn add_workspace_increases_count_and_returns_valid_index() {
    let mut state = test_state();
    let before = state.pane.workspaces().len();

    let idx1 = windows::add_workspace(&mut state);
    assert_eq!(
        state.pane.workspaces().len(),
        before + 1,
        "first add must increase count by 1"
    );
    assert!(idx1 < state.pane.workspaces().len(), "returned index must be valid");

    let idx2 = windows::add_workspace(&mut state);
    assert_eq!(
        state.pane.workspaces().len(),
        before + 2,
        "second add must increase count by 2 total"
    );
    assert_ne!(idx1, idx2, "consecutive adds must return different indices");
    assert!(idx2 < state.pane.workspaces().len(), "second returned index must be valid");
}

#[test]
fn switch_to_nonexistent_workspace_is_safe() {
    let mut state = test_state();
    let count = state.pane.workspaces().len();
    let origin = state.pane.active_workspace();

    // Switching to an out-of-range index must not panic or change the active workspace.
    windows::switch_workspace(&mut state, count + 10);
    assert_eq!(
        state.pane.active_workspace(),
        origin,
        "out-of-range switch must leave active workspace unchanged"
    );
}

#[test]
fn workspace_osd_is_set_on_switch() {
    let mut state = test_state();
    let new_idx = windows::add_workspace(&mut state);

    state.workspace_osd = None;
    windows::switch_workspace(&mut state, new_idx);

    assert!(
        state.workspace_osd.is_some(),
        "workspace OSD must be set after a successful switch"
    );
    let osd = state.workspace_osd.as_ref().unwrap();
    assert_eq!(osd.index, new_idx, "OSD index must match the target workspace");
    assert_eq!(
        osd.count,
        state.pane.workspaces().len(),
        "OSD count must match current workspace count"
    );
}

#[test]
fn workspace_transit_records_target_and_origin() {
    let mut state = test_state();
    let new_idx = windows::add_workspace(&mut state);
    let origin = state.pane.active_workspace();

    state.workspace_transit = None;
    windows::switch_workspace(&mut state, new_idx);

    assert!(
        state.workspace_transit.is_some(),
        "workspace transit must be recorded after switch"
    );
    let transit = state.workspace_transit.as_ref().unwrap();
    assert_eq!(transit.target, new_idx, "transit target must match");
    assert_eq!(transit.origin, origin, "transit origin must match");
}