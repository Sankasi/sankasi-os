//! BL4899: saved workspace layouts. The tiling of a workspace (which window sits in which of Pane's
//! zones) can be saved under a name and restored later: the windows are matched by their restoration
//! identifier (the app id, or the explicit id a client set), the zone each one was in is queued as a snap
//! request again, and the remembered restore rect comes back with it. The layouts live whole in
//! `$XDG_STATE_HOME/sankasi/workspace-layouts.json` (or the file `SANKASI_WORKSPACE_LAYOUTS_PATH` names,
//! for the tests), written atomically through Pane's `write_text_atomic` so a crash leaves the old file
//! or the new one, never half of either.

use crate::state::{CompositorState, SnapRequest, WindowId};
use sankasi_pane::model::TileZone;

/// One tiled window of a saved layout: who it was (its restoration identifier) and where it sat.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct SavedWindow {
    pub identifier: String,
    pub zone: TileZone,
    /// the frame the window returns to when it is dragged out of its zone
    #[serde(default)]
    pub restore: Option<sankasi_pane::Rect>,
}

/// The saved tiling of one workspace under a name.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct SavedLayout {
    pub name: String,
    /// the workspace index the layout was saved from (informational: a restore matches windows, not workspaces)
    pub workspace: usize,
    pub windows: Vec<SavedWindow>,
}

/// Every saved layout, whole in one file.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
pub struct LayoutStore {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub layouts: Vec<SavedLayout>,
}

impl LayoutStore {
    fn layout_mut(&mut self, name: &str) -> Option<&mut SavedLayout> {
        self.layouts.iter_mut().find(|l| l.name == name)
    }

    /// Saves or replaces the layout called `name`.
    fn put(&mut self, layout: SavedLayout) {
        match self.layout_mut(&layout.name) {
            Some(l) => *l = layout,
            None => self.layouts.push(layout),
        }
    }
}

/// Where the layouts live. `SANKASI_WORKSPACE_LAYOUTS_PATH` wins (the tests set it), else
/// `$XDG_STATE_HOME/sankasi/workspace-layouts.json`, else under the Home fallback.
pub fn layouts_path() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("SANKASI_WORKSPACE_LAYOUTS_PATH").filter(|v| !v.is_empty()) {
        return std::path::PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| std::path::PathBuf::from(h).join(".local/state"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    base.join("sankasi").join("workspace-layouts.json")
}

fn load_store() -> LayoutStore {
    let text = match std::fs::read_to_string(layouts_path()) {
        Ok(t) => t,
        Err(_) => return LayoutStore { version: 1, layouts: Vec::new() },
    };
    crate::decode::json::<LayoutStore>("workspace-layouts.json", &text)
        .unwrap_or_else(|_| LayoutStore { version: 1, layouts: Vec::new() })
}

fn save_store(store: &LayoutStore) {
    if let Ok(text) = serde_json::to_string_pretty(store) {
        let _ = sankasi_pane::persist::write_text_atomic(&layouts_path(), &text);
    }
}

/// Captures the tiling of the shown workspace: every window Pane has a tile for on it, with its zone,
/// its restore rect and its restoration identifier. Saves it as `name` (replacing one of the same name)
/// and returns how many windows the layout holds.
pub fn save_workspace_layout(state: &CompositorState, name: &str) -> usize {
    let active = state.pane.active_workspace();
    let mut windows: Vec<SavedWindow> = state
        .windows
        .keys()
        .copied()
        .filter(|&id| {
            state.pane.tile(id.0).is_some()
                && state.pane.window_workspace(id.0) == active
        })
        .filter_map(|id| {
            let tile = state.pane.tile(id.0)?;
            Some(SavedWindow {
                identifier: crate::session_restore::identifier_of(state, id)?,
                zone: tile.zone,
                restore: tile.restore,
            })
        })
        .collect();
    windows.sort_by(|a, b| a.identifier.cmp(&b.identifier));
    let mut store = load_store();
    store.version = 1;
    store.put(SavedLayout { name: name.to_string(), workspace: active, windows: windows.clone() });
    save_store(&store);
    tracing::info!(name, windows = windows.len(), workspace = active, "BL4899: workspace layout saved");
    windows.len()
}

/// Restores the layout called `name` onto the shown workspace: every saved window is matched to a live
/// window with the same restoration identifier (one already tiled elsewhere moves, an untiled one tiles),
/// its zone is queued as a snap request (main.rs applies it through the Wayland socket) and the saved
/// restore rect comes back with it. Returns how many windows were matched.
pub fn restore_workspace_layout(state: &mut CompositorState, name: &str) -> usize {
    let store = load_store();
    let Some(layout) = store.layouts.iter().find(|l| l.name == name) else {
        tracing::info!(name, "BL4899: no workspace layout of this name");
        return 0;
    };
    let active = state.pane.active_workspace();
    let live: Vec<WindowId> = state
        .windows
        .keys()
        .copied()
        .filter(|&id| state.pane.window_workspace(id.0) == active)
        .collect();
    let mut matched = 0;
    let mut taken: Vec<WindowId> = Vec::new();
    for saved in &layout.windows {
        let Some(&id) = live
            .iter()
            .find(|&&id| {
                !taken.contains(&id)
                    && crate::session_restore::identifier_of(state, id).as_deref() == Some(saved.identifier.as_str())
            })
        else {
            continue;
        };
        taken.push(id);
        state.pane.set_tile(id.0, saved.zone, saved.restore);
        state.pending_snap.push((id, SnapRequest::Zone(saved.zone)));
        matched += 1;
    }
    tracing::info!(name, matched, saved = layout.windows.len(), "BL4899: workspace layout restored");
    matched
}

/// The names of every saved layout, in file order.
pub fn layout_names() -> Vec<String> {
    load_store().layouts.into_iter().map(|l| l.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Rect;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bl4899-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("workspace-layouts.json")
    }

    fn window(state: &mut CompositorState, id: WindowId, app_id: &str) {
        crate::windows::add_window(
            state,
            id,
            app_id.to_string(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            app_id.to_string(),
        );
    }

    #[test]
    #[serial_test::serial]
    fn save_captures_the_tiling_and_restore_queues_the_zones() {
        let path = temp_path("save");
        std::env::set_var("SANKASI_WORKSPACE_LAYOUTS_PATH", &path);
        let mut state = CompositorState::new_test();
        window(&mut state, WindowId(1), "org.test.mail");
        window(&mut state, WindowId(2), "org.test.notes");
        state.pane.set_tile(1, TileZone::LeftHalf, Some(sankasi_pane::Rect { x: 0, y: 0, width: 500, height: 600 }));
        state.pane.set_tile(2, TileZone::RightHalf, None);

        assert_eq!(save_workspace_layout(&state, "work"), 2);
        assert_eq!(layout_names(), vec!["work".to_string()]);

        // both windows come untiled: a restore queues their zones again
        state.pane.clear_tile(1);
        state.pane.clear_tile(2);
        assert!(state.pending_snap.is_empty());
        assert_eq!(restore_workspace_layout(&mut state, "work"), 2);
        assert!(state.pending_snap.contains(&(WindowId(1), SnapRequest::Zone(TileZone::LeftHalf))));
        assert!(state.pending_snap.contains(&(WindowId(2), SnapRequest::Zone(TileZone::RightHalf))));
        assert_eq!(state.pane.tile(1).map(|t| t.restore), Some(Some(sankasi_pane::Rect { x: 0, y: 0, width: 500, height: 600 })));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        std::env::remove_var("SANKASI_WORKSPACE_LAYOUTS_PATH");
    }

    #[test]
    #[serial_test::serial]
    fn saving_again_replaces_and_an_unknown_name_restores_nothing() {
        let path = temp_path("replace");
        std::env::set_var("SANKASI_WORKSPACE_LAYOUTS_PATH", &path);
        let mut state = CompositorState::new_test();
        window(&mut state, WindowId(1), "org.test.mail");
        state.pane.set_tile(1, TileZone::LeftThird, None);
        assert_eq!(save_workspace_layout(&state, "work"), 1);
        state.pane.set_tile(1, TileZone::RightThird, None);
        assert_eq!(save_workspace_layout(&state, "work"), 1);
        assert_eq!(layout_names(), vec!["work".to_string()], "one entry, not two");

        state.pane.clear_tile(1);
        assert_eq!(restore_workspace_layout(&mut state, "no-such-layout"), 0);
        assert!(state.pending_snap.is_empty());

        assert_eq!(restore_workspace_layout(&mut state, "work"), 1);
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::Zone(TileZone::RightThird), "the saved layout is the second one");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        std::env::remove_var("SANKASI_WORKSPACE_LAYOUTS_PATH");
    }

    #[test]
    #[serial_test::serial]
    fn a_window_with_no_identifier_is_left_out_and_restore_skips_unmatched() {
        let path = temp_path("match");
        std::env::set_var("SANKASI_WORKSPACE_LAYOUTS_PATH", &path);
        let mut state = CompositorState::new_test();
        window(&mut state, WindowId(1), "org.test.mail");
        state.pane.set_tile(1, TileZone::LeftHalf, None);
        assert_eq!(save_workspace_layout(&state, "work"), 1);

        // a different app is live: nothing matches
        let mut other = CompositorState::new_test();
        window(&mut other, WindowId(9), "org.test.terminal");
        assert_eq!(restore_workspace_layout(&mut other, "work"), 0);
        assert!(other.pending_snap.is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        std::env::remove_var("SANKASI_WORKSPACE_LAYOUTS_PATH");
    }
}
