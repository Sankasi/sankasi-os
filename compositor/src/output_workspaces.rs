//! Monitor-local workspace selection for the top bar's workspace chooser.
use crate::state::{CompositorState, OutputId, WindowId};
use std::{collections::HashMap, sync::{Mutex, LazyLock}};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Snapshot { pub ids: Vec<usize>, pub active: Option<usize> }
// Publish workspace identities with the index-based public view, atomically.
// Commands keep the identity even if an earlier desktop is removed before tick.
type PublishedView = (OutputId, Snapshot, Vec<u32>);
static SNAPSHOTS: LazyLock<Mutex<HashMap<usize, PublishedView>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static BINDINGS: Mutex<Vec<(OutputId, u32)>> = Mutex::new(Vec::new());
static REQUESTS: Mutex<Vec<(OutputId, Option<u32>)>> = Mutex::new(Vec::new());

/// Retire requests for a removed desktop before a replacement can be admitted.
/// Surviving requests already carry stable IDs; never renumber those IDs.
/// Invalidate stale strip choices while preserving the monitor slot identity.
pub(crate) fn workspace_removed(removed_id: u32) {
    // command() locks the published view before its queue; keep that order.
    let mut snapshots = SNAPSHOTS.lock().unwrap();
    let mut bindings = BINDINGS.lock().unwrap();
    let mut requests = REQUESTS.lock().unwrap();
    bindings.retain(|(_, workspace)| *workspace != removed_id);
    requests.retain(|(_, workspace)| *workspace != Some(removed_id));
    for (_, view, identities) in snapshots.values_mut() {
        view.ids.clear();
        view.active = None;
        identities.clear();
    }
}

/// The stable monitor named by a published bar output slot.
pub fn output_id_for_slot(slot: usize) -> Option<OutputId> {
    SNAPSHOTS.lock().unwrap().get(&slot).map(|(id,_,_)| *id)
}
pub fn active(state: &CompositorState, output: usize) -> usize {
    state.outputs.get(output).and_then(|o| state.output_workspaces.get(&o.id)).copied()
        .filter(|i| *i < state.pane.workspaces().len()).unwrap_or_else(|| state.pane.active_workspace())
}
pub fn snapshot(state: &CompositorState, output: usize) -> Option<Snapshot> {
    let out = state.outputs.get(output).filter(|o| o.active)?;
    let ids: Vec<_> = (0..state.pane.workspaces().len()).filter(|i|
        !state.pane.is_workspace_staging(*i) && state.pane.workspace_output(*i).is_none_or(|bound| bound == out.id.0)).collect();
    let current = active(state, output);
    let shown = ids.iter().position(|i| *i == current);
    Some(Snapshot { ids, active: shown })
}
pub fn window_output(state: &CompositorState, id: WindowId) -> usize {
    if let Some(index) = state.window_output.get(&id).copied().filter(|i| *i < state.outputs.len()) { return index; }
    let Some(window) = state.windows.get(&id) else { return 0 };
    let origin = state.view_output.and_then(|i| state.outputs.get(i)).map(|o| o.position).unwrap_or((0, 0));
    let (x, y) = (window.geometry.x as i64 + origin.0 as i64 + window.geometry.width as i64 / 2,
        window.geometry.y as i64 + origin.1 as i64 + window.geometry.height as i64 / 2);
    state.outputs.iter().position(|out| { let (w, h) = out.config.logical_size();
        out.active && x >= out.position.0 as i64 && x < out.position.0 as i64 + w as i64
            && y >= out.position.1 as i64 && y < out.position.1 as i64 + h as i64
    }).unwrap_or(state.view_output.unwrap_or(0))
}
pub fn switch(state: &mut CompositorState, output: usize, index: usize) -> bool {
    let Some(view) = snapshot(state, output) else { return false };
    if !view.ids.contains(&index) || state.workspace_transit.is_some() { return false; }
    let before = state.pane.active_workspace();
    for out in state.outputs.iter().filter(|o| o.active) {
        state.output_workspaces.entry(out.id).or_insert(before);
    }
    if !state.pane.switch_workspace(index) { return false; }
    let id = state.outputs[output].id;
    state.output_workspaces.insert(id, index);
    let can_focus = |id: &WindowId| window_output(state, *id) == output
        && state.windows.get(id).is_some_and(|w| !w.minimized)
        && crate::windows::is_window_visible(state, *id);
    let focus = state.focus_mru().find(can_focus)
        .or_else(|| state.windows.keys().copied().filter(can_focus).min_by_key(|id| id.0));
    crate::windows::set_focus(state, focus);
    state.wayland_dirty = true;
    true
}
/// Bind a desktop to an active output and carry its windows with it.
pub fn assign(state: &mut CompositorState, workspace: usize, output: usize) -> bool {
    let Some(out) = state.outputs.get(output).filter(|o| o.active) else {
        return false;
    };
    if workspace >= state.pane.workspaces().len()
        || state.pane.is_workspace_staging(workspace)
        || state.workspace_transit.is_some()
        || state.view_output.is_some()
    {
        return false;
    }
    let target = out.id;
    let windows: Vec<_> = state
        .windows
        .keys()
        .copied()
        .filter(|id| crate::windows::window_workspace(state, *id) == workspace)
        .collect();
    let before = state.pane.active_workspace();
    for out in state.outputs.iter().filter(|o| o.active) {
        state.output_workspaces.entry(out.id).or_insert(before);
    }
    state.pane.set_workspace_output(workspace, Some(target.0));
    for id in windows {
        crate::windows::set_window_workspace(state, id, Some(workspace));
    }
    for out in state.outputs.iter().filter(|o| o.active && o.id != target) {
        if state.output_workspaces.get(&out.id) == Some(&workspace) {
            if let Some(fallback) = (0..state.pane.workspaces().len()).find(|i| {
                *i != workspace
                    && !state.pane.is_workspace_staging(*i)
                    && state
                        .pane
                        .workspace_output(*i)
                        .is_none_or(|bound| bound == out.id.0)
            }) {
                state.output_workspaces.insert(out.id, fallback);
            }
        }
    }
    switch(state, output, workspace)
}

/// One launch-socket request. Workspace numbers remain global workspace indices;
/// the chooser's displayed positions are mapped through Snapshot.ids.
pub fn command(line: &str) -> String {
    let words: Vec<_> = line.split_whitespace().collect();
    match words.as_slice() {
        ["workspace-view", out] => {
            let Ok(out) = out.parse::<usize>() else { return "error invalid output".into() };
            match SNAPSHOTS.lock().unwrap().get(&out) {
                Some((_, view, _)) => format!("ok {}", serde_json::to_string(view).unwrap()),
                None => "error unknown output".into(),
            }
        }
        ["assign-workspace-output", out, index] => {
            let (Ok(out), Ok(index)) = (out.parse::<usize>(), index.parse::<usize>()) else { return "error invalid workspace or output".into() };
            let snapshots = SNAPSHOTS.lock().unwrap();
            let Some((output_id, _, workspaces)) = snapshots.get(&out) else { return "error unknown output".into() };
            if !snapshots.values().any(|(_, view, _)| view.ids.contains(&index)) { return "error unknown workspace".into(); }
            let Some(workspace_id) = workspaces.get(index).copied() else { return "error unknown workspace".into() };
            BINDINGS.lock().unwrap().push((*output_id, workspace_id)); "ok".into()
        }
        ["switch-workspace-output", out, index] => {
            let (Ok(out), Ok(index)) = (out.parse::<usize>(), index.parse::<usize>()) else { return "error invalid workspace or output".into() };
            let request = SNAPSHOTS.lock().unwrap().get(&out).filter(|(_, v, _)| v.ids.contains(&index))
                .and_then(|(id, _, workspaces)| workspaces.get(index).map(|workspace| (*id, *workspace)));
            let Some((output_id, workspace_id)) = request else { return "error workspace is not on output".into() };
            REQUESTS.lock().unwrap().push((output_id, Some(workspace_id))); "ok".into()
        }
        ["new-workspace-output", out] => {
            let Ok(out) = out.parse::<usize>() else { return "error invalid output".into() };
            let output_id = SNAPSHOTS.lock().unwrap().get(&out).map(|(id, _, _)| *id);
            let Some(output_id) = output_id else { return "error unknown output".into() };
            REQUESTS.lock().unwrap().push((output_id, None)); "ok".into()
        }
        _ => "error malformed output workspace request".into(),
    }
}
pub fn tick(state: &mut CompositorState) {
    let slots: Vec<_> = (0..state.outputs.len()).collect();
    tick_with_slots(state, &slots);
}
pub fn tick_with_slots(state: &mut CompositorState, slots: &[usize]) {
    crate::ws_swipe::tick(state); // BL3274
    if state.view_output.is_none() {
        // Finish the normal transition lifecycle before retrying accepted
        // commands. A missed deadline keeps the existing rollback behavior;
        // an animation that has settled confirms the selected workspace.
        crate::windows::tick_workspace_transit(state);
        if state.workspace_transit.is_some() {
            // BL1554: commit the spring's frame; a settled (or, with Reduce motion, instant) switch is confirmed, and a
            // reversed one puts the pane back on the workspace it left
            let settled = crate::windows::motion::step_workspace_motion(state);
            if settled || crate::windows::motion::reduced(state) {
                crate::windows::settle_workspace_transit(state);
            }
        }
    }
    // Commands have already been accepted by the launch socket. Keep them
    // queued while a transition or a temporary monitor render view prevents
    // applying them; draining now would silently lose switches/assignments or
    // create a workspace without selecting it.
    if state.workspace_transit.is_none() && state.view_output.is_none() {
        for (output_id, workspace_id) in std::mem::take(&mut *BINDINGS.lock().unwrap()) {
            let Some(workspace) = state.pane.workspaces().iter().position(|id| *id == workspace_id) else { continue };
            if let Some(output) = state
                .outputs
                .iter()
                .position(|o| o.active && o.id == output_id)
            {
                assign(state, workspace, output);
            }
        }
        for (output_id, index) in std::mem::take(&mut *REQUESTS.lock().unwrap()) {
            let Some(output) = state
                .outputs
                .iter()
                .position(|o| o.active && o.id == output_id)
            else {
                continue;
            };
            let index = match index {
                Some(workspace_id) => {
                    let Some(index) = state.pane.workspaces().iter().position(|id| *id == workspace_id) else { continue };
                    index
                },
                None => {
                    let before = state.pane.workspaces().len();
                    let index = crate::windows::add_workspace(state);
                    if state.pane.workspaces().len() == before {
                        continue;
                    }
                    state
                        .pane
                        .set_workspace_output(index, Some(state.outputs[output].id.0));
                    index
                }
            };
            switch(state, output, index);
        }
    }
    *SNAPSHOTS.lock().unwrap() = state
        .outputs
        .iter()
        .enumerate()
        .filter_map(|(i, out)| {
            snapshot(state, i).map(|s| (slots.get(i).copied().unwrap_or(i), (out.id, s, state.pane.workspaces().to_vec())))
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn output_cfg(name: &str, size: (u32, u32), scale: f64) -> OutputConfig {
        OutputConfig {
            name: name.into(),
            physical_size: size,
            scale,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    fn two_output_state() -> CompositorState {
        // Two 1920x1080 outputs side by side at scale 1.0, following the sc5 pattern.
        let mut s = CompositorState::new(output_cfg("eDP-1", (1920, 1080), 1.0));
        s.register_secondary_output(
            output_cfg("HDMI-A-1", (1920, 1080), 1.0),
            (1920, 0),
        );
        // Two workspaces: 0 on output 0, 1 on output 1.
        while s.pane.workspaces().len() < 2 {
            crate::windows::add_workspace(&mut s);
        }
        s.pane.set_workspace_output(0, Some(0));
        s.pane.set_workspace_output(1, Some(1));
        s.output_workspaces.insert(OutputId(0), 0);
        s.output_workspaces.insert(OutputId(1), 1);
        s
    }

    /// BL572: each workspace is bound to a specific output and the active workspace
    /// per output matches the binding.
    #[test]
    fn bl572_each_workspace_is_bound_to_its_output() {
        let s = two_output_state();
        assert_eq!(active(&s, 0), 0, "BL572: output 0 shows workspace 0");
        assert_eq!(active(&s, 1), 1, "BL572: output 1 shows workspace 1");
        assert_eq!(s.pane.workspace_output(0), Some(0), "BL572: workspace 0 bound to output 0");
        assert_eq!(s.pane.workspace_output(1), Some(1), "BL572: workspace 1 bound to output 1");
    }

    /// BL572: a window placed on output 1's workspace reports output 1 as its home,
    /// and switching output 1 to a different workspace makes that window invisible.
    #[test]
    fn bl572_windows_follow_their_workspace_when_it_moves_between_outputs() {
        let mut s = two_output_state();
        // Add a third workspace bound to output 1 so we can switch away from workspace 1.
        let ws2 = crate::windows::add_workspace(&mut s);
        s.pane.set_workspace_output(ws2, Some(1));
        // Switch output 1 to workspace 1 so add_window places the new window there.
        assert!(switch(&mut s, 1, 1), "BL572: switch output 1 to workspace 1 succeeds");
        // Place a window centred on output 1 (x=2880 is within output 1's 1920..3840 range).
        let wid = WindowId(1);
        crate::windows::add_window(
            &mut s, wid, "Test".into(),
            Rect { x: 2880 - 400, y: 100, width: 800, height: 600 },
            String::new(),
        );
        // Explicitly assign the window to workspace 1 so is_window_visible finds it there.
        crate::windows::set_window_workspace(&mut s, wid, Some(1));
        assert_eq!(window_output(&s, wid), 1, "BL572: window on output 1 reports output 1");
        assert!(crate::windows::is_window_visible(&s, wid), "BL572: window visible on its bound workspace");
        // Switch output 1 from workspace 1 to workspace 2: the window stays on workspace 1
        // which is no longer shown on output 1, so it becomes invisible there.
        assert!(switch(&mut s, 1, ws2), "BL572: switch output 1 to workspace 2 succeeds");
        assert_eq!(active(&s, 1), ws2, "BL572: output 1 now shows workspace 2");
        assert!(!crate::windows::is_window_visible(&s, wid),
            "BL572: window on workspace 1 is invisible when output 1 shows workspace 2");
    }
}
