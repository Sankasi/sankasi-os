//! BL572: workspace membership and output geometry change together.
use super::*;

/// Bind a workspace to a connected stable output identity, moving its existing
/// windows with it. Unbound workspaces keep the existing shared-desktop policy.
/// Rendering views are temporary coordinate projections, not mutation contexts.
pub fn set_workspace_output(
    state: &mut CompositorState,
    index: usize,
    output: Option<crate::state::OutputId>,
) -> bool {
    if state.view_output.is_some()
        || index >= state.pane.workspaces().len()
        || state.pane.is_workspace_staging(index)
        || state.workspace_transit.is_some()
        || output.is_some_and(|id| !state.outputs.iter().any(|out| out.active && out.id == id))
    {
        return false;
    }
    if !state
        .pane
        .set_workspace_output(index, output.map(|id| id.0))
    {
        return false;
    }
    let ids: Vec<_> = state
        .windows
        .keys()
        .copied()
        .filter(|id| state.pane.assigned_workspace(id.0) == Some(index))
        .collect();
    for id in ids {
        follow_workspace_output(state, id);
    }
    if state
        .focused_window
        .is_some_and(|id| !is_window_visible(state, id))
    {
        let visible = |id: &WindowId| {
            state
                .windows
                .get(id)
                .is_some_and(|window| !window.minimized)
                && is_window_visible(state, *id)
        };
        let next = state.focus_mru().find(visible).or_else(|| {
            state
                .windows
                .keys()
                .copied()
                .filter(visible)
                .min_by_key(|id| id.0)
        });
        set_focus(state, next);
    }
    state.wayland_dirty = true;
    true
}

/// A connected monitor for an explicitly assigned workspace, used by buffer
/// placement as well as initial admission. Unassigned windows remain shared.
pub fn bound_workspace_output(state: &CompositorState, id: WindowId) -> Option<usize> {
    let workspace=state.pane.assigned_workspace(id.0)?;
    let bound=state.pane.workspace_output(workspace)?;
    state.outputs.iter().position(|out| out.active && out.id.0==bound)
}

/// Follow a workspace's existing binding after an actual membership change or
/// initial placement. Disconnected bindings remain stored until reconnection;
/// they never teleport a window to an unrelated output with the same array slot.
pub fn follow_workspace_output(state: &mut CompositorState, id: WindowId) {
    let Some(workspace) = state.pane.assigned_workspace(id.0) else {
        return;
    };
    let Some(bound) = state.pane.workspace_output(workspace) else {
        return;
    };
    let Some(target) = state
        .outputs
        .iter()
        .position(|out| out.active && out.id.0 == bound)
    else {
        return;
    };
    super::move_window_to_output(state, id, target);
}
