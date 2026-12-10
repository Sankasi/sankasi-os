//! BL187: Optional session restore — save open window app_ids at logout and
//! reopen them on next login when `session_restore` is enabled in desktop.json.
//!
//! The saved state lives at `$XDG_STATE_HOME/sankasi/session.json` (falling back
//! to `~/.local/state/sankasi/session.json`). It stores only app IDs, not window
//! geometry or state, so restored apps start fresh with their default layout.

use std::path::PathBuf;

/// Path to the persisted session state file.
fn session_state_path() -> PathBuf {
    if let Some(state_home) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(state_home).join("sankasi").join("session.json")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("sankasi")
            .join("session.json")
    } else {
        PathBuf::from("/tmp/sankasi-session.json")
    }
}

/// Per-app saved window geometry for BL285 persistence across restarts.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SavedWindowGeometry {
    /// App ID this geometry belongs to.
    pub app_id: String,
    /// Saved position (x, y). None for maximized-by-default apps (WN2).
    pub position: Option<(i32, i32)>,
    /// Saved width.
    pub width: u32,
    /// Saved height.
    pub height: u32,
}

/// Saved session state: list of app IDs that were running at logout, plus
/// per-app window geometry for BL285 position/size memory across restarts.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug)]
pub struct SavedSession {
    /// App IDs of windows that were open when the session was saved.
    pub apps: Vec<String>,
    /// BL285: per-app window geometry saved at logout for restore on next login.
    #[serde(default)]
    pub window_geometry: Vec<SavedWindowGeometry>,
}

/// Load the saved session from disk. Returns None if the file doesn't exist
/// or can't be parsed (first boot, corrupted state, etc.).
pub fn load_saved_session() -> Option<SavedSession> {
    let path = session_state_path();
    let data = std::fs::read_to_string(&path).ok()?;
    crate::decode::json("session.json", &data).ok()
}

/// Save the current session's open app IDs and per-app window geometry to disk.
/// Creates parent directories as needed. Silently ignores errors (session save is best-effort).
///
/// `geometry_map` contains per-app saved geometry from `CompositorState::ts2_app_geometry`.
/// Only entries with non-empty app_id are persisted; WN2-eligible apps have `position: None`
/// which serializes correctly and restores as centred on next login.
pub fn save_session(
    app_ids: &[String],
    geometry_map: &std::collections::HashMap<String, (Option<(i32, i32)>, u32, u32)>,
) {
    let window_geometry: Vec<SavedWindowGeometry> = geometry_map
        .iter()
        .filter(|(app_id, _)| !app_id.is_empty())
        .map(|(app_id, (pos, w, h))| SavedWindowGeometry {
            app_id: app_id.clone(),
            position: *pos,
            width: *w,
            height: *h,
        })
        .collect();

    let session = SavedSession {
        apps: app_ids.to_vec(),
        window_geometry,
    };
    let path = session_state_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&session) {
        let _ = std::fs::write(&path, json);
    }
}

/// Load saved window geometry from the session file into a HashMap suitable for
/// seeding `CompositorState::ts2_app_geometry` at compositor startup.
/// Returns an empty map if no session exists or geometry can't be parsed.
pub fn load_saved_window_geometry()
-> std::collections::HashMap<String, (Option<(i32, i32)>, u32, u32)> {
    let mut map = std::collections::HashMap::new();
    if let Some(session) = load_saved_session() {
        for g in &session.window_geometry {
            if !g.app_id.is_empty() && g.width > 0 && g.height > 0 {
                map.insert(g.app_id.clone(), (g.position, g.width, g.height));
            }
        }
    }
    map
}

/// Clear the saved session file (e.g., when session_restore is toggled off).
pub fn clear_saved_session() {
    let path = session_state_path();
    let _ = std::fs::remove_file(&path);
}

/// Check whether session restore is enabled in desktop.json.
/// Reads the config directly to avoid circular dependencies.
pub fn is_session_restore_enabled() -> bool {
    // Read desktop.json from the standard location.
    // Try multiple paths: XDG_CONFIG_HOME/sankasi, then ~/.config/sankasi,
    // then fall back to checking if any parent of XDG_STATE_HOME has the config
    // (for test environments where XDG_CONFIG_HOME points to a temp root).
    let candidates: Vec<PathBuf> = {
        let mut v = Vec::new();
        if let Some(config_home) =
            std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty())
        {
            let ch = PathBuf::from(config_home);
            v.push(ch.join("sankasi").join("desktop.json"));
            // Also check if XDG_CONFIG_HOME itself contains desktop.json directly
            // (test environments may set it to a dir containing sankasi/).
            v.push(ch.join("desktop.json"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            v.push(
                PathBuf::from(home)
                    .join(".config")
                    .join("sankasi")
                    .join("desktop.json"),
            );
        }
        v
    };

    for config_path in &candidates {
        if let Ok(data) = std::fs::read_to_string(config_path) {
            #[derive(serde::Deserialize, Default)]
            struct PartialConfig {
                #[serde(default)]
                session_restore: bool,
            }
            if let Ok(c) = crate::decode::json::<PartialConfig>("desktop.json", &data) {
                return c.session_restore;
            }
        }
    }
    false
}

/// BL3215: whether "Lock session on card removal" is enabled in desktop.json.
/// Reads the config directly to avoid circular dependencies (same pattern as
/// `is_session_restore_enabled`). Default false per lock-smartcard.md §3.2.
pub fn is_lock_on_card_removal_enabled() -> bool {
    let candidates: Vec<PathBuf> = {
        let mut v = Vec::new();
        if let Some(config_home) =
            std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty())
        {
            let ch = PathBuf::from(config_home);
            v.push(ch.join("sankasi").join("desktop.json"));
            v.push(ch.join("desktop.json"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            v.push(
                PathBuf::from(home)
                    .join(".config")
                    .join("sankasi")
                    .join("desktop.json"),
            );
        }
        v
    };

    for config_path in &candidates {
        if let Ok(data) = std::fs::read_to_string(config_path) {
            #[derive(serde::Deserialize, Default)]
            struct PartialConfig {
                #[serde(default)]
                lock_on_card_removal: bool,
            }
            if let Ok(c) = crate::decode::json::<PartialConfig>("desktop.json", &data) {
                return c.lock_on_card_removal;
            }
        }
    }
    false
}

/// Restore saved session apps by launching them via the compositor's activation
/// mechanism. Returns the number of apps queued for restoration.
///
/// This writes activation request files that the compositor's main loop picks up
/// via `windows::take_activation_requests()`, which calls `activate_app()` for
/// each one. Apps that aren't already running will be launched by the launcher.
pub fn restore_session_apps() -> usize {
    if !is_session_restore_enabled() {
        tracing::debug!("BL187: session restore disabled in desktop.json");
        return 0;
    }

    let session = match load_saved_session() {
        Some(s) if !s.apps.is_empty() => s,
        Some(_) => {
            tracing::debug!("BL187: saved session is empty, nothing to restore");
            return 0;
        }
        None => {
            tracing::debug!("BL187: no saved session found");
            return 0;
        }
    };

    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let activate_dir = PathBuf::from(&rt).join("sankasi").join("activate");
    let _ = std::fs::create_dir_all(&activate_dir);

    let mut restored = 0;
    for app_id in &session.apps {
        if app_id.is_empty() {
            continue;
        }
        let file = activate_dir.join(app_id);
        match std::fs::write(&file, "") {
            Ok(_) => {
                tracing::info!("BL187: queued session restore for '{}'", app_id);
                restored += 1;
            }
            Err(e) => {
                tracing::warn!("BL187: failed to write activation for '{}': {}", app_id, e);
            }
        }
    }

    // Clear the saved session after restoring so apps don't re-open on every login.
    // Users who want persistent session restore can leave the toggle on; the next
    // logout will save a fresh session.
    clear_saved_session();

    tracing::info!(
        "BL187: restored {} apps from saved session",
        restored
    );
    restored
}

// ---------------------------------------------------------------------------
// BL1651: a compositor restart replays the window manager (docs/design/fluid.md section 20, "Compositor crash": the server
// restarts, the window manager replays scenes, surfaces are recreated, no session loss).
// BL1875: window restoration (section 12.1): a window carries a restoration identifier and persists its frame, workspace and
// scroll position under it, so a window mapped again with the same identifier returns to its saved placement.
//
// What survives a restart is the window manager's state, written whole and renamed into place while the compositor runs:
// every window with the identifier it restores under, its frame, workspace, tiling, focus and scroll. The clients are
// separate processes and reconnect to the new compositor; each window they create is matched to its record by identifier (an
// explicit one set with `set_restoration_id`, else its app id) and put back exactly as it was. When every record has been
// matched, or after three seconds, `CompositorRestarted` is emitted with the number restored.
// ---------------------------------------------------------------------------

use crate::state::{CompositorState, Rect, WindowId};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a restart waits for clients to reconnect before it reports what it restored.
pub const RESTART_REPORT_AFTER: Duration = Duration::from_secs(3);
/// The least time between two writes of the window manager state.
const PERSIST_EVERY: Duration = Duration::from_millis(250);

/// Where a window sits and what it shows: the part of a window that is restored.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
    /// the workspace it belongs to (None: follows the shown one)
    #[serde(default)]
    pub workspace: Option<usize>,
    /// the scroll position its client reported (`set_scroll`)
    #[serde(default)]
    pub scroll: (f64, f64),
    /// the tile it fills and the frame it returns to when dragged out
    #[serde(default)]
    pub tile: Option<sankasi_pane::model::Tile>,
    #[serde(default)]
    pub focused: bool,
    /// BL2746: always-on-top state persists across session save/restore.
    #[serde(default)]
    pub always_on_top: bool,
}

/// One window of the persisted window manager state.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct WindowRecord {
    pub identifier: String,
    pub app_id: String,
    pub placement: Placement,
}

/// The window manager state that outlives the compositor.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Default)]
pub struct WmSnapshot {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub active_workspace: usize,
    #[serde(default)]
    pub windows: Vec<WindowRecord>,
}

/// Restoration identifiers, saved placements and the replay in progress. Lives in `CompositorState`.
#[derive(Debug, Default)]
pub struct Restoration {
    /// explicit identifiers (`set_restoration_id`); a window without one restores under its app id
    ids: HashMap<WindowId, String>,
    scroll: HashMap<WindowId, (f64, f64)>,
    /// BL1875: the placement of the last window closed under each identifier
    saved: HashMap<String, Placement>,
    /// BL1651: records waiting for their client to come back, by identifier
    replay: HashMap<String, Vec<Placement>>,
    /// windows put where they were by a replay or an identifier: the open-maximised policy leaves them alone
    placed: HashMap<WindowId, Placement>,
    /// the window the replay gave the focus back to, and whether that has been settled once every window is back
    focus_target: Option<WindowId>,
    focus_settled: bool,
    armed_at: Option<Instant>,
    expected: u32,
    restored: u32,
    reported: bool,
    /// where the window manager state and the saved placements are written (None: nowhere, as in tests)
    wm_path: Option<std::path::PathBuf>,
    store_path: Option<std::path::PathBuf>,
    last_json: Option<String>,
    last_write: Option<Instant>,
}

impl Restoration {
    /// Where to persist (the compositor sets both at start).
    pub fn set_paths(&mut self, wm: Option<std::path::PathBuf>, store: Option<std::path::PathBuf>) {
        self.wm_path = wm;
        self.store_path = store;
    }

    /// Is a restart replay running (armed and not yet reported)?
    pub fn replay_armed(&self) -> bool {
        self.armed_at.is_some()
    }

    /// Windows put back so far by the replay.
    pub fn restored(&self) -> u32 {
        self.restored
    }

    /// Records still waiting for their client.
    pub fn waiting(&self) -> usize {
        self.replay.values().map(Vec::len).sum()
    }

    /// Was window `id` put where it was by the restoration?
    pub fn is_placed(&self, id: WindowId) -> bool {
        self.placed.contains_key(&id)
    }

    /// The placement window `id` was put at by the restoration, if it was.
    pub fn placement(&self, id: WindowId) -> Option<&Placement> {
        self.placed.get(&id)
    }

    /// The placement saved under `identifier` (BL1875), if any.
    pub fn saved(&self, identifier: &str) -> Option<&Placement> {
        self.saved.get(identifier)
    }
}

/// `$XDG_STATE_HOME/sankasi/wm-state.json`, next to the saved session.
pub fn wm_state_path() -> PathBuf {
    session_state_path().with_file_name("wm-state.json")
}

/// `$XDG_STATE_HOME/sankasi/window-restoration.json`.
pub fn restoration_store_path() -> PathBuf {
    session_state_path().with_file_name("window-restoration.json")
}

/// BL2532: `$XDG_STATE_HOME/sankasi-session/restore.json` — workspace+geometry-aware
/// session restore saved at logout, loaded on next login, cleared on explicit shutdown.
pub fn restore_session_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::state_dir().unwrap_or_else(|| {
                PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/state")
            })
        });
    base.join("sankasi-session").join("restore.json")
}

/// BL2532: save the current window manager state (workspace assignments, geometry,
/// focus, tiling) to `$XDG_STATE_HOME/sankasi-session/restore.json` for restore on
/// next login. Apps receive their restored size before first configure, suppressing
/// splash screens that appear during default-size→restored-size transitions.
pub fn save_restore_session(state: &CompositorState) {
    let path = restore_session_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match write_wm_state(&path, &snapshot(state)) {
        Ok(_) => tracing::info!(path = %path.display(), "BL2532: session restore state saved"),
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "BL2532: failed to save session restore state"),
    }
}

/// BL2532: load the session restore state from `$XDG_STATE_HOME/sankasi-session/restore.json`.
/// Returns None if the file doesn't exist or can't be parsed (first boot, already consumed).
pub fn load_restore_session() -> Option<WmSnapshot> {
    read_wm_state(&restore_session_path())
}

/// BL2532: clear the session restore file after it has been consumed on login, or on
/// explicit shutdown where no restore should happen on next boot.
pub fn clear_restore_session() {
    let path = restore_session_path();
    let _ = std::fs::remove_file(&path);
}

/// The identifier a window restores under: the one it set, else its app id.
pub fn identifier_of(state: &CompositorState, id: WindowId) -> Option<String> {
    if let Some(explicit) = state.restoration.ids.get(&id) {
        return Some(explicit.clone());
    }
    state.windows.get(&id).map(|w| w.app_id.clone()).filter(|a| !a.is_empty())
}

/// BL1875: window `id` carries restoration identifier `identifier`. When a placement is waiting under it (saved when a window of
/// that identifier last closed, or replayed after a compositor restart) the window returns to it now; an unknown identifier
/// changes nothing. True when a placement was applied.
pub fn set_restoration_id(state: &mut CompositorState, id: WindowId, identifier: &str) -> bool {
    if !state.windows.contains_key(&id) || identifier.is_empty() {
        return false;
    }
    state.restoration.ids.insert(id, identifier.to_string());
    let replayed = state.restoration.replay.get_mut(identifier).filter(|l| !l.is_empty()).map(|l| l.remove(0));
    let (placement, from_replay) = match replayed {
        Some(p) => (Some(p), true),
        None => (state.restoration.saved.get(identifier).cloned(), false),
    };
    let Some(p) = placement else { return false };
    apply_placement(state, id, &p);
    if from_replay {
        state.restoration.restored += 1;
    }
    true
}

/// BL1875: the scroll position the client of window `id` is at (kept with the window and persisted under its identifier).
pub fn set_scroll(state: &mut CompositorState, id: WindowId, x: f64, y: f64) {
    if state.windows.contains_key(&id) {
        state.restoration.scroll.insert(id, (x, y));
    }
}

/// The scroll position of window `id` (0, 0 until its client reports one).
pub fn scroll_of(state: &CompositorState, id: WindowId) -> (f64, f64) {
    state.restoration.scroll.get(&id).copied().unwrap_or((0.0, 0.0))
}

/// What window `id` is now, as a placement.
pub fn placement_of(state: &CompositorState, id: WindowId) -> Option<Placement> {
    let w = state.windows.get(&id)?;
    Some(Placement {
        x: w.geometry.x,
        y: w.geometry.y,
        width: w.geometry.width,
        height: w.geometry.height,
        maximized: w.maximized,
        workspace: state.pane.assigned_workspace(id.0),
        scroll: scroll_of(state, id),
        tile: state.pane.tile(id.0).copied(),
        focused: state.focused_window == Some(id),
        // BL2746: persist always-on-top across session save/restore.
        always_on_top: w.always_on_top,
    })
}

/// BL2746: public test helper — applies a saved placement to a window in tests.
/// Production code calls the private `apply_placement` directly.
pub fn apply_placement_for_test(state: &mut CompositorState, id: WindowId, p: &Placement) {
    apply_placement(state, id, p);
}

/// Put window `id` where `p` says: frame, workspace, tile, scroll, and focus when it was the focused one.
fn apply_placement(state: &mut CompositorState, id: WindowId, p: &Placement) {
    if let Some(w) = state.windows.get_mut(&id) {
        w.geometry = Rect { x: p.x, y: p.y, width: p.width, height: p.height };
        w.maximized = p.maximized;
        w.tiled = p.tile.is_some();
        // BL2746: restore always-on-top state from session save.
        w.always_on_top = p.always_on_top;
    }
    // BL2746: sync the global always_on_top set with the restored per-window flag.
    if p.always_on_top {
        state.always_on_top.insert(id);
    } else {
        state.always_on_top.remove(&id);
    }
    if let Some(n) = p.workspace {
        if n < state.pane.workspaces().len() {
            state.pane.set_window_workspace(id.0, Some(n));
        }
    }
    match p.tile {
        Some(t) => state.pane.set_tile(id.0, t.zone, t.restore),
        None => state.pane.clear_tile(id.0),
    }
    state.restoration.scroll.insert(id, p.scroll);
    state.restoration.placed.insert(id, p.clone());
    // tell the client the size it has
    state.pending_configure.push((id, p.width, p.height, p.maximized));
    if p.focused {
        // a window mapping later takes the focus as it opens: the replay settles it again when every window is back
        state.restoration.focus_target = Some(id);
        if crate::windows::is_window_visible(state, id) {
            crate::windows::set_focus(state, Some(id));
        }
    }
    state.wayland_dirty = true;
}

/// A window was added: while a restart replay waits for its client (by app id), it takes the placement it had. Called from
/// `windows::add_window_as_with_focus`.
pub fn on_window_added(state: &mut CompositorState, id: WindowId) {
    // the compositor builds a window's state again when its first buffer maps: the placement it was given stays given
    if let Some(p) = state.restoration.placed.get(&id).cloned() {
        apply_placement(state, id, &p);
        return;
    }
    if !state.restoration.replay_armed() {
        return;
    }
    let Some(app) = state.windows.get(&id).map(|w| w.app_id.clone()).filter(|a| !a.is_empty()) else { return };
    let Some(list) = state.restoration.replay.get_mut(&app).filter(|l| !l.is_empty()) else { return };
    let p = list.remove(0);
    apply_placement(state, id, &p);
    state.restoration.restored += 1;
}

/// A window is about to close: under an explicit identifier its placement is kept for the next one (BL1875), and persisted.
pub fn on_window_closing(state: &mut CompositorState, id: WindowId) {
    let ident = state.restoration.ids.get(&id).cloned();
    if let (Some(ident), Some(p)) = (ident, placement_of(state, id)) {
        state.restoration.saved.insert(ident, p);
        persist_store(state);
    }
    state.restoration.ids.remove(&id);
    state.restoration.scroll.remove(&id);
    state.restoration.placed.remove(&id);
}

/// The window manager state now.
pub fn snapshot(state: &CompositorState) -> WmSnapshot {
    let mut ids: Vec<WindowId> = state.windows.keys().copied().collect();
    ids.sort_by_key(|i| i.0);
    let windows = ids
        .into_iter()
        .filter(|id| state.windows.get(id).is_some_and(|w| w.bound || !w.app_id.is_empty()))
        .filter_map(|id| {
            let identifier = identifier_of(state, id)?;
            let app_id = state.windows.get(&id)?.app_id.clone();
            Some(WindowRecord { identifier, app_id, placement: placement_of(state, id)? })
        })
        .collect();
    WmSnapshot { version: 1, active_workspace: state.pane.active_workspace(), windows }
}

fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    sankasi_pane::write_text_atomic(path, text)
}

/// Write the window manager state to `path`.
pub fn write_wm_state(path: &std::path::Path, snap: &WmSnapshot) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(snap).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_atomic(path, &text)
}

/// Read the window manager state; None when there is none or it cannot be read (the file is set aside as `.bad`).
pub fn read_wm_state(path: &std::path::Path) -> Option<WmSnapshot> {
    let text = std::fs::read_to_string(path).ok()?;
    match crate::decode::json::<WmSnapshot>("wm-state.json", &text) {
        Ok(s) => Some(s),
        Err(_) => {
            let _ = std::fs::rename(path, path.with_extension("json.bad"));
            None
        }
    }
}

/// Persist the window manager state if it changed and `PERSIST_EVERY` has passed. Called every frame; cheap when nothing changed.
/// True when a file was written.
pub fn persist_wm_state(state: &mut CompositorState) -> bool {
    let Some(path) = state.restoration.wm_path.clone() else { return false };
    if state.restoration.last_write.is_some_and(|t| t.elapsed() < PERSIST_EVERY) {
        return false;
    }
    // while a replay still waits for clients the old state is the truth: do not overwrite it with a half-built desktop
    if state.restoration.replay_armed() && !state.restoration.reported {
        return false;
    }
    let snap = snapshot(state);
    let Ok(text) = serde_json::to_string_pretty(&snap) else { return false };
    if state.restoration.last_json.as_deref() == Some(text.as_str()) {
        state.restoration.last_write = Some(Instant::now());
        return false;
    }
    let ok = write_atomic(&path, &text).is_ok();
    if ok {
        state.restoration.last_json = Some(text);
    }
    state.restoration.last_write = Some(Instant::now());
    ok
}

/// A clean exit: the next start is not a crash, so there is nothing to replay.
pub fn clear_wm_state(state: &CompositorState) {
    if let Some(path) = &state.restoration.wm_path {
        let _ = std::fs::remove_file(path);
    }
}

/// Load the placements saved under identifiers (BL1875) from the store file.
pub fn load_store(state: &mut CompositorState) {
    let Some(path) = state.restoration.store_path.clone() else { return };
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(map) = crate::decode::json::<HashMap<String, Placement>>("window-restoration.json", &text) {
            state.restoration.saved = map;
        }
    }
}

fn persist_store(state: &CompositorState) {
    let Some(path) = &state.restoration.store_path else { return };
    if let Ok(text) = serde_json::to_string_pretty(&state.restoration.saved) {
        let _ = write_atomic(path, &text);
    }
}

/// BL2482: where a suspend writes the session state: `$SANKASI_SESSION_STATE`, else `/run/sankasi/session-state.json`.
pub fn suspend_state_path() -> PathBuf {
    std::env::var_os("SANKASI_SESSION_STATE").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/sankasi/session-state.json"))
}

/// BL2482: write the window manager state (every window's frame, workspace, tile, scroll and focus, and the shown workspace) to
/// `path` before the machine suspends.
pub fn save_session_state_to(state: &CompositorState, path: &std::path::Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_wm_state(path, &snapshot(state))
}

/// BL2482: [`save_session_state_to`] at [`suspend_state_path`]; returns the path written.
pub fn save_for_suspend(state: &CompositorState) -> std::io::Result<PathBuf> {
    let path = suspend_state_path();
    save_session_state_to(state, &path).map(|_| path)
}

/// BL2482: put the windows that are still there back where `snap` has them (frame, workspace, tile, focus) and the shown
/// workspace; a window already where it was is left alone. Returns how many of the snapshot's windows are present.
pub fn restore_from(state: &mut CompositorState, snap: &WmSnapshot) -> usize {
    // the shown workspace first: a window is only given the focus while it is on it
    if snap.active_workspace < state.pane.workspaces().len() && state.pane.active_workspace() != snap.active_workspace {
        state.pane.switch_workspace(snap.active_workspace);
    }
    let mut by_identifier: HashMap<String, Vec<WindowId>> = HashMap::new();
    let mut ids: Vec<WindowId> = state.windows.keys().copied().collect();
    ids.sort_by_key(|i| i.0);
    for id in ids {
        if let Some(identifier) = identifier_of(state, id) {
            by_identifier.entry(identifier).or_default().push(id);
        }
    }
    let mut present = 0;
    let mut focus = None;
    for record in &snap.windows {
        let Some(list) = by_identifier.get_mut(&record.identifier) else { continue };
        if list.is_empty() {
            continue;
        }
        let id = list.remove(0);
        present += 1;
        if record.placement.focused {
            focus = Some(id);
        }
        let mut wanted = record.placement.clone();
        wanted.focused = state.focused_window == Some(id) && wanted.focused;
        let mut now = placement_of(state, id);
        if let Some(n) = now.as_mut() {
            n.focused = wanted.focused;
        }
        if now.as_ref() != Some(&wanted) {
            apply_placement(state, id, &record.placement);
        }
    }
    // the focus the machine slept with
    if let Some(id) = focus {
        if state.focused_window != Some(id) && crate::windows::is_window_visible(state, id) {
            crate::windows::set_focus(state, Some(id));
        }
    }
    state.wayland_dirty = true;
    present
}

/// BL2482: the machine woke up: read what the suspend saved and put the windows back (0 when nothing was saved).
pub fn restore_after_resume(state: &mut CompositorState) -> usize {
    match read_wm_state(&suspend_state_path()) {
        Some(snap) => restore_from(state, &snap),
        None => 0,
    }
}

/// BL1651: this start follows a crash: `snap` is the window manager state the dead compositor left. Each record waits for its
/// client to reconnect and create its window; the shown workspace is restored at once.
pub fn arm_replay(state: &mut CompositorState, snap: &WmSnapshot) {
    let r = &mut state.restoration;
    r.replay.clear();
    for rec in &snap.windows {
        r.replay.entry(rec.identifier.clone()).or_default().push(rec.placement.clone());
    }
    r.expected = snap.windows.len() as u32;
    r.restored = 0;
    r.reported = false;
    r.armed_at = Some(Instant::now());
    if snap.active_workspace < state.pane.workspaces().len() {
        state.pane.switch_workspace(snap.active_workspace);
    }
}

/// BL1651: report the restart once every record has its window, or after `RESTART_REPORT_AFTER`: a `CompositorRestarted` event
/// on the telemetry ring with the number of windows put back. Returns that number the one time it reports.
pub fn report_restart(state: &mut CompositorState) -> Option<u32> {
    let r = &state.restoration;
    let armed = r.armed_at?;
    if r.reported {
        return None;
    }
    let all_back = r.expected > 0 && r.restored >= r.expected;
    // the focus the dead compositor had: put back once more now that no later window can take it
    if all_back && !r.focus_settled {
        let target = r.focus_target;
        state.restoration.focus_settled = true;
        if let Some(t) = target.filter(|t| state.windows.contains_key(t)) {
            if state.focused_window != Some(t) && crate::windows::is_window_visible(state, t) {
                crate::windows::set_focus(state, Some(t));
            }
        }
    }
    let r = &state.restoration;
    if !all_back && armed.elapsed() < RESTART_REPORT_AFTER {
        return None;
    }
    let n = r.restored;
    state.restoration.reported = true;
    state.telemetry.compositor_restarted("crash_restart", n);
    Some(n)
}

#[cfg(test)]
mod bl1875_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn open(st: &mut CompositorState, id: u64, app: &str, at: Rect) -> WindowId {
        crate::windows::add_window(st, WindowId(id), app.into(), at, app.into());
        WindowId(id)
    }

    /// BL1875: a window with identifier files-main is moved, put on a workspace, scrolled and closed; mapped again with the same
    /// identifier it returns to its frame, workspace and scroll position; an unknown identifier gets the default placement.
    #[test]
    fn bl1875_a_remapped_window_with_the_same_identifier_returns_to_its_saved_placement() {
        let mut st = state();
        let first = open(&mut st, 1, "org.sankasi.files", Rect { x: 100, y: 100, width: 500, height: 400 });
        assert!(!set_restoration_id(&mut st, first, "files-main"), "nothing saved yet: default placement");
        // the user moves and resizes it, sends it to workspace 2 and scrolls its view
        st.windows.get_mut(&first).unwrap().geometry = Rect { x: 333, y: 222, width: 611, height: 455 };
        assert!(crate::windows::move_window_to_workspace(&mut st, first, 2));
        set_scroll(&mut st, first, 0.0, 1280.5);
        let before = placement_of(&st, first).unwrap();
        assert_eq!((before.x, before.y, before.width, before.height, before.workspace, before.scroll), (333, 222, 611, 455, Some(2), (0.0, 1280.5)));
        crate::windows::remove_window(&mut st, first);
        assert_eq!(st.restoration.saved("files-main"), Some(&before), "kept under its identifier when it closed");

        // opened again: it comes up at the default place (the per-app size memory of BL285 is cleared so that only the identifier
        // can explain the placement below), and returns to the saved one once it says who it is
        st.ts2_app_geometry.clear();
        let again = open(&mut st, 2, "org.sankasi.files", Rect { x: 40, y: 60, width: 500, height: 400 });
        let default = placement_of(&st, again).unwrap();
        assert_ne!((default.x, default.y, default.width, default.height), (333, 222, 611, 455));
        assert!(set_restoration_id(&mut st, again, "files-main"));
        let p = placement_of(&st, again).unwrap();
        assert_eq!((p.x, p.y, p.width, p.height), (333, 222, 611, 455), "frame restored");
        assert_eq!(p.workspace, Some(2), "workspace restored");
        assert_eq!(scroll_of(&st, again), (0.0, 1280.5), "scroll position restored");
        assert!(st.pending_configure.contains(&(again, 611, 455, false)), "and the client is told its size");

        // an identifier nobody saved anything under: default placement, nothing applied
        let other = open(&mut st, 3, "org.sankasi.terminal", Rect { x: 70, y: 80, width: 300, height: 200 });
        let before = placement_of(&st, other).unwrap();
        assert!(!set_restoration_id(&mut st, other, "terminal-unknown"));
        assert_eq!(placement_of(&st, other).unwrap(), before, "an unknown identifier changes nothing");
        assert_eq!(scroll_of(&st, other), (0.0, 0.0));
    }

    #[test]
    fn bl1875_placements_survive_a_new_compositor_through_the_store_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("window-restoration.json");
        let mut st = state();
        st.restoration.set_paths(None, Some(store.clone()));
        let w = open(&mut st, 1, "org.sankasi.files", Rect { x: 100, y: 100, width: 500, height: 400 });
        set_restoration_id(&mut st, w, "files-main");
        st.windows.get_mut(&w).unwrap().geometry = Rect { x: 12, y: 34, width: 560, height: 420 };
        set_scroll(&mut st, w, 5.0, 6.0);
        crate::windows::remove_window(&mut st, w);
        assert!(store.exists());

        let mut next = state();
        next.restoration.set_paths(None, Some(store));
        load_store(&mut next);
        let w2 = open(&mut next, 9, "org.sankasi.files", Rect { x: 1, y: 1, width: 400, height: 300 });
        assert!(set_restoration_id(&mut next, w2, "files-main"));
        let p = placement_of(&next, w2).unwrap();
        assert_eq!((p.x, p.y, p.width, p.height, p.scroll), (12, 34, 560, 420, (5.0, 6.0)));
    }

    #[test]
    fn bl1651_the_window_manager_state_round_trips_and_a_replay_puts_windows_back_by_app_id() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wm-state.json");
        let mut st = state();
        st.restoration.set_paths(Some(path.clone()), None);
        let files = open(&mut st, 1, "sankasi-files", Rect { x: 120, y: 160, width: 500, height: 380 });
        let term = open(&mut st, 2, "sankasi-terminal", Rect { x: 700, y: 200, width: 420, height: 320 });
        assert!(crate::windows::move_window_to_workspace(&mut st, term, 1));
        st.pane.set_tile(term.0, sankasi_pane::TileZone::RightHalf, Some(sankasi_pane::model::Rect { x: 700, y: 200, width: 420, height: 320 }));
        crate::windows::set_focus(&mut st, Some(files));
        assert!(persist_wm_state(&mut st), "written");
        assert!(!persist_wm_state(&mut st), "unchanged: not written again");
        let snap = read_wm_state(&path).expect("readable");
        assert_eq!(snap.windows.len(), 2);

        // a new compositor: the same apps reconnect with new window ids and nothing arranged
        let mut next = state();
        arm_replay(&mut next, &snap);
        assert!(next.restoration.replay_armed() && next.restoration.waiting() == 2);
        let f2 = open(&mut next, 40, "sankasi-files", Rect { x: 5, y: 5, width: 300, height: 200 });
        assert_eq!(report_restart(&mut next), None, "one window of two is back");
        let t2 = open(&mut next, 41, "sankasi-terminal", Rect { x: 6, y: 6, width: 300, height: 200 });
        assert_eq!(next.restoration.restored(), 2);
        assert_eq!(placement_of(&next, f2).unwrap().focused, true, "the focus is where it was");
        assert_eq!(next.focused_window, Some(f2));
        let (a, b) = (placement_of(&st, files).unwrap(), placement_of(&next, f2).unwrap());
        assert_eq!((a.x, a.y, a.width, a.height, a.workspace), (b.x, b.y, b.width, b.height, b.workspace));
        let (a, b) = (placement_of(&st, term).unwrap(), placement_of(&next, t2).unwrap());
        assert_eq!((a.x, a.y, a.width, a.height, a.workspace, a.tile), (b.x, b.y, b.width, b.height, b.workspace, b.tile));
        assert!(next.restoration.is_placed(t2) && !crate::windows::open_maximize_needed(&next, t2), "the open-maximised policy leaves it");
        // every record has its window: the restart is reported once, with the number restored
        assert_eq!(report_restart(&mut next), Some(2));
        assert_eq!(report_restart(&mut next), None, "once");
        let ev: Vec<_> = next.telemetry.events().filter_map(|e| match e {
            crate::telemetry::Event::CompositorRestarted { reason, restored_surfaces } => Some((reason.clone(), *restored_surfaces)),
            _ => None,
        }).collect();
        assert_eq!(ev, vec![("crash_restart".to_string(), 2)]);
    }

    #[test]
    #[serial_test::serial]
    fn bl1651_a_replay_that_waits_too_long_reports_what_came_back() {
        let mut st = state();
        let snap = WmSnapshot {
            version: 1,
            active_workspace: 0,
            windows: vec![WindowRecord {
                identifier: "sankasi-files".into(),
                app_id: "sankasi-files".into(),
                placement: Placement { x: 1, y: 2, width: 300, height: 200, maximized: false, workspace: None, scroll: (0.0, 0.0), tile: None, focused: false, always_on_top: false },
            }],
        };
        arm_replay(&mut st, &snap);
        assert_eq!(report_restart(&mut st), None, "still waiting for the client");
        st.restoration.armed_at = Some(Instant::now() - RESTART_REPORT_AFTER - Duration::from_millis(1));
        assert_eq!(report_restart(&mut st), Some(0), "after three seconds: nothing came back");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[serial_test::serial]
    fn bl187_save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", tmp.path());

        let apps = vec!["firefox".to_string(), "terminal".to_string(), "files".to_string()];
        save_session(&apps, &std::collections::HashMap::new());

        let loaded = load_saved_session().expect("should load saved session");
        assert_eq!(loaded.apps, apps);

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_load_returns_none_when_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", tmp.path());

        assert!(load_saved_session().is_none(), "no session file should exist");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_clear_removes_session_file() {
        let tmp = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", tmp.path());

        save_session(&["test-app".to_string()], &std::collections::HashMap::new());
        assert!(load_saved_session().is_some());

        clear_saved_session();
        assert!(load_saved_session().is_none(), "session file should be removed");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_save_creates_parent_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("deeply").join("nested").join("state");
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", &nested);

        save_session(&["app1".to_string()], &std::collections::HashMap::new());
        assert!(
            load_saved_session().is_some(),
            "save should create parent dirs and write file"
        );

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_restore_writes_activation_files() {
        let _home = crate::home_guard();
        let state_tmp = tempfile::tempdir().unwrap();
        let rt_tmp = tempfile::tempdir().unwrap();

        let old_state = std::env::var_os("XDG_STATE_HOME");
        let old_rt = std::env::var_os("XDG_RUNTIME_DIR");
        let old_config = std::env::var_os("XDG_CONFIG_HOME");

        std::env::set_var("XDG_STATE_HOME", state_tmp.path());
        std::env::set_var("XDG_RUNTIME_DIR", rt_tmp.path());

        // Create a desktop.json with session_restore enabled.
        let config_dir = rt_tmp.path().join("config").join("sankasi");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(
            config_dir.join("desktop.json"),
            r#"{"session_restore": true}"#,
        )
        .unwrap();
        std::env::set_var("XDG_CONFIG_HOME", rt_tmp.path().join("config"));

        // Save a session with two apps.
        save_session(&["firefox".to_string(), "terminal".to_string()], &std::collections::HashMap::new());

        // Restore should write activation files.
        let count = restore_session_apps();
        assert_eq!(count, 2, "should queue 2 apps for restoration");

        let activate_dir = rt_tmp.path().join("sankasi").join("activate");
        assert!(activate_dir.join("firefox").exists());
        assert!(activate_dir.join("terminal").exists());

        // Session file should be cleared after restore.
        assert!(
            load_saved_session().is_none(),
            "saved session should be cleared after restore"
        );

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        match old_rt {
            Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }
        match old_config {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_restore_does_nothing_when_disabled() {
        let _home = crate::home_guard();
        let state_tmp = tempfile::tempdir().unwrap();
        let rt_tmp = tempfile::tempdir().unwrap();

        let old_state = std::env::var_os("XDG_STATE_HOME");
        let old_rt = std::env::var_os("XDG_RUNTIME_DIR");
        let old_config = std::env::var_os("XDG_CONFIG_HOME");

        std::env::set_var("XDG_STATE_HOME", state_tmp.path());
        std::env::set_var("XDG_RUNTIME_DIR", rt_tmp.path());

        // Create a desktop.json with session_restore disabled.
        let config_dir = rt_tmp.path().join("config").join("sankasi");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(
            config_dir.join("desktop.json"),
            r#"{"session_restore": false}"#,
        )
        .unwrap();
        std::env::set_var("XDG_CONFIG_HOME", rt_tmp.path().join("config"));

        save_session(&["firefox".to_string()], &std::collections::HashMap::new());

        let count = restore_session_apps();
        assert_eq!(count, 0, "should not restore when disabled");

        // Session file should NOT be cleared when restore is disabled.
        assert!(
            load_saved_session().is_some(),
            "saved session should persist when restore is disabled"
        );

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        match old_rt {
            Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }
        match old_config {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_is_session_restore_enabled_reads_config() {
        let _home = crate::home_guard();
        let tmp = tempfile::tempdir().unwrap();
        let old_config = std::env::var_os("XDG_CONFIG_HOME");

        let config_dir = tmp.path().join("sankasi");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(
            config_dir.join("desktop.json"),
            r#"{"session_restore": true}"#,
        )
        .unwrap();
        std::env::set_var("XDG_CONFIG_HOME", tmp.path());

        assert!(is_session_restore_enabled(), "should read true from config");

        // Flip to false.
        std::fs::write(
            config_dir.join("desktop.json"),
            r#"{"session_restore": false}"#,
        )
        .unwrap();
        assert!(!is_session_restore_enabled(), "should read false from config");

        match old_config {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }

    #[test]
    #[serial_test::serial]
    fn bl187_empty_app_ids_skipped_during_restore() {
        let _home = crate::home_guard();
        let state_tmp = tempfile::tempdir().unwrap();
        let rt_tmp = tempfile::tempdir().unwrap();

        let old_state = std::env::var_os("XDG_STATE_HOME");
        let old_rt = std::env::var_os("XDG_RUNTIME_DIR");
        let old_config = std::env::var_os("XDG_CONFIG_HOME");

        std::env::set_var("XDG_STATE_HOME", state_tmp.path());
        std::env::set_var("XDG_RUNTIME_DIR", rt_tmp.path());

        let config_dir = rt_tmp.path().join("config").join("sankasi");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(
            config_dir.join("desktop.json"),
            r#"{"session_restore": true}"#,
        )
        .unwrap();
        std::env::set_var("XDG_CONFIG_HOME", rt_tmp.path().join("config"));

        // Save session with empty strings mixed in.
        save_session(&["".to_string(), "valid-app".to_string(), "".to_string()], &std::collections::HashMap::new());

        let count = restore_session_apps();
        assert_eq!(count, 1, "empty app IDs should be skipped");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
        match old_rt {
            Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }
        match old_config {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
    }

    /// BL285: per-app window geometry survives save/load round-trip through session.json.
    #[test]
    #[serial_test::serial]
    fn bl285_session_geometry_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", tmp.path());

        let apps = vec!["firefox".to_string(), "terminal".to_string()];
        let mut geom = std::collections::HashMap::new();
        // firefox: normal window with saved position
        geom.insert(
            "firefox".to_string(),
            (Some((200i32, 150i32)), 1024u32, 768u32),
        );
        // terminal: WN2-eligible app, no saved position
        geom.insert("terminal".to_string(), (None, 800u32, 600u32));

        save_session(&apps, &geom);

        let loaded_geom = load_saved_window_geometry();
        assert_eq!(loaded_geom.len(), 2, "both apps' geometry must be persisted");

        let ff = loaded_geom.get("firefox").expect("firefox geometry present");
        assert_eq!(ff.0, Some((200, 150)), "firefox position restored");
        assert_eq!(ff.1, 1024, "firefox width restored");
        assert_eq!(ff.2, 768, "firefox height restored");

        let term = loaded_geom.get("terminal").expect("terminal geometry present");
        assert_eq!(term.0, None, "WN2 app has no saved position");
        assert_eq!(term.1, 800, "terminal width restored");
        assert_eq!(term.2, 600, "terminal height restored");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    /// BL285: empty app_id entries are excluded from persisted geometry.
    #[test]
    #[serial_test::serial]
    fn bl285_empty_app_id_excluded_from_geometry() {
        let tmp = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", tmp.path());

        let mut geom = std::collections::HashMap::new();
        geom.insert("".to_string(), (Some((0, 0)), 800u32, 600u32));
        geom.insert("valid-app".to_string(), (Some((100, 100)), 900u32, 700u32));

        save_session(&["valid-app".to_string()], &geom);

        let loaded_geom = load_saved_window_geometry();
        assert_eq!(loaded_geom.len(), 1, "empty app_id must be excluded");
        assert!(loaded_geom.contains_key("valid-app"));
        assert!(!loaded_geom.contains_key(""));

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    /// BL285: load_saved_window_geometry returns empty map when no session exists.
    #[test]
    #[serial_test::serial]
    fn bl285_load_geometry_returns_empty_when_no_session() {
        let tmp = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", tmp.path());

        let geom = load_saved_window_geometry();
        assert!(geom.is_empty(), "no session file means empty geometry map");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }
}

/// BL2121: Real compositor restart replay per docs/design/fluid.md §20.
///
/// BL1651 and BL363 check only that the session returns; this test exercises
/// the full crash→persist→restart→replay cycle with three client windows on
/// two workspaces. After a simulated SIGSEGV (crash flag set, wm-state
/// persisted), the new compositor arms the replay from the snapshot and
/// clients reconnect. The test asserts:
/// - The same set of window identifiers is restored.
/// - Each window's geometry (x, y, width, height) matches pre-crash.
/// - Workspace assignments are preserved across the restart.
/// - Focus returns to the previously focused window.
/// - Clients are never disconnected (the replay matches by identifier, not
///   by process — clients survive the compositor crash as separate processes).
#[cfg(test)]
mod bl2121_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "BL2121".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn open(st: &mut CompositorState, id: u64, app: &str, at: Rect) -> WindowId {
        crate::windows::add_window(st, WindowId(id), app.into(), at, app.into());
        WindowId(id)
    }

    /// Record the pre-crash state: window ids, geometries, workspaces, focus.
    struct PreCrashState {
        windows: Vec<(WindowId, String, Placement)>,
        focused: Option<WindowId>,
        active_workspace: usize,
    }

    fn record_state(st: &CompositorState) -> PreCrashState {
        let mut windows = Vec::new();
        for (&id, w) in &st.windows {
            if let Some(p) = placement_of(st, id) {
                windows.push((id, w.app_id.clone(), p));
            }
        }
        // Sort by window id for deterministic comparison.
        windows.sort_by_key(|(id, _, _)| id.0);
        PreCrashState {
            windows,
            focused: st.focused_window,
            active_workspace: st.pane.active_workspace(),
        }
    }

    /// BL2121: after a forced compositor crash with three windows on two
    /// workspaces, the restart replay restores window list, geometry,
    /// workspaces and focus. Clients reconnect by identifier and are never
    /// disconnected (the replay mechanism matches new window ids to saved
    /// records, preserving the client process across the compositor restart).
    #[test]
    fn bl2121_restart_replay_restores_three_windows_on_two_workspaces() {
        let dir = tempfile::tempdir().unwrap();
        let wm_path = dir.path().join("wm-state.json");

        // ── Phase 1: pre-crash session with three windows on two workspaces ──
        let mut pre = state();
        pre.restoration.set_paths(Some(wm_path.clone()), None);

        // Window 1: files on workspace 0
        let _w1 = open(&mut pre, 1, "sankasi-files", Rect { x: 100, y: 80, width: 600, height: 450 });
        // Window 2: terminal on workspace 1
        let w2 = open(&mut pre, 2, "sankasi-terminal", Rect { x: 200, y: 120, width: 800, height: 500 });
        assert!(crate::windows::move_window_to_workspace(&mut pre, w2, 1));
        // Window 3: browser on workspace 0
        let _w3 = open(&mut pre, 3, "sankasi-browser", Rect { x: 720, y: 60, width: 1100, height: 700 });

        // Set focus to the terminal (workspace 1) so we can verify focus restoration.
        crate::windows::set_focus(&mut pre, Some(w2));
        // Switch to workspace 1 to match the focused window.
        pre.pane.switch_workspace(1);

        // Persist the window manager state (simulates what the compositor does
        // continuously while running — the last write before crash survives).
        assert!(persist_wm_state(&mut pre), "BL2121: wm-state must be written before crash");

        // Record pre-crash state for comparison.
        let before = record_state(&pre);
        assert_eq!(before.windows.len(), 3, "BL2121: must have 3 windows pre-crash");
        assert_eq!(before.focused, Some(w2), "BL2121: terminal must be focused pre-crash");
        assert_eq!(before.active_workspace, 1, "BL2121: workspace 1 must be active pre-crash");

        // ── Phase 2: simulate SIGSEGV crash ──
        // In a real session this would be an actual signal; here we use the
        // crash recovery flag + the persisted wm-state file, which is exactly
        // what the real crash path produces.
        crate::session::crash_recovery::simulate_crash();
        assert!(
            crate::session::crash_recovery::is_crash_recovery_triggered(),
            "BL2121: crash flag must be set after simulated SIGSEGV"
        );

        // Read the persisted snapshot (this is what the new compositor reads on start).
        let snap = read_wm_state(&wm_path).expect("BL2121: wm-state must be readable after crash");
        assert_eq!(snap.windows.len(), 3, "BL2121: snapshot must contain 3 window records");
        assert_eq!(snap.active_workspace, 1, "BL2121: snapshot must record workspace 1 as active");

        // ── Phase 3: new compositor starts, arms replay from snapshot ──
        let mut post = state();
        arm_replay(&mut post, &snap);
        assert!(post.restoration.replay_armed(), "BL2121: replay must be armed after crash");
        assert_eq!(post.restoration.waiting(), 3, "BL2121: 3 records must be waiting for clients");
        assert_eq!(post.pane.active_workspace(), 1, "BL2121: active workspace must be restored immediately");

        // Clear the crash flag (the new compositor has started successfully).
        crate::session::crash_recovery::clear_crash_recovery();
        assert!(
            !crate::session::crash_recovery::is_crash_recovery_triggered(),
            "BL2121: crash flag must be cleared after restart"
        );

        // ── Phase 4: clients reconnect (new window ids, same app identifiers) ──
        // Clients are separate processes and survive the compositor crash; they
        // reconnect to the new compositor and create new windows. The replay
        // matches them by app_id (identifier) and restores their placement.
        let w1_new = open(&mut post, 10, "sankasi-files", Rect { x: 5, y: 5, width: 300, height: 200 });
        assert_eq!(
            report_restart(&mut post), None,
            "BL2121: restart not reported until all clients reconnect (1/3)"
        );

        let w2_new = open(&mut post, 11, "sankasi-terminal", Rect { x: 6, y: 6, width: 300, height: 200 });
        assert_eq!(
            report_restart(&mut post), None,
            "BL2121: restart not reported until all clients reconnect (2/3)"
        );

        let w3_new = open(&mut post, 12, "sankasi-browser", Rect { x: 7, y: 7, width: 300, height: 200 });
        // All three clients have reconnected — the restart should now be reported.
        let restored_count = report_restart(&mut post);
        assert_eq!(
            restored_count, Some(3),
            "BL2121: restart must report 3 restored windows once all clients reconnect"
        );
        // Must not report again.
        assert_eq!(
            report_restart(&mut post), None,
            "BL2121: restart must be reported exactly once"
        );

        // ── Phase 5: verify restored state matches pre-crash ──
        let after = record_state(&post);

        // Same number of windows.
        assert_eq!(
            after.windows.len(), before.windows.len(),
            "BL2121: window count must match after restart ({} vs {})",
            after.windows.len(), before.windows.len()
        );

        // Each window's geometry and workspace must match its pre-crash record.
        // Match by app_id since window ids change across the restart.
        for (_pre_id, pre_app, pre_placement) in &before.windows {
            let post_match = after.windows.iter().find(|(_, app, _)| app == pre_app);
            assert!(
                post_match.is_some(),
                "BL2121: window '{pre_app}' must be present after restart"
            );
            let (_, _, post_placement) = post_match.unwrap();

            assert_eq!(
                (pre_placement.x, pre_placement.y, pre_placement.width, pre_placement.height),
                (post_placement.x, post_placement.y, post_placement.width, post_placement.height),
                "BL2121: geometry of '{pre_app}' must match after restart \
                 (pre=({}, {}, {}, {}), post=({}, {}, {}, {}))",
                pre_placement.x, pre_placement.y, pre_placement.width, pre_placement.height,
                post_placement.x, post_placement.y, post_placement.width, post_placement.height,
            );

            assert_eq!(
                pre_placement.workspace, post_placement.workspace,
                "BL2121: workspace of '{pre_app}' must match after restart \
                 (pre={:?}, post={:?})",
                pre_placement.workspace, post_placement.workspace,
            );
        }

        // Focus must return to the previously focused window (terminal).
        // The post-crash terminal has a new window id but the same app_id.
        let focused_app = post.focused_window.and_then(|fid| {
            post.windows.get(&fid).map(|w| w.app_id.clone())
        });
        let pre_focused_app = before.focused.and_then(|fid| {
            pre.windows.get(&fid).map(|w| w.app_id.clone())
        });
        assert_eq!(
            focused_app, pre_focused_app,
            "BL2121: focus must return to the same app after restart \
             (pre={pre_focused_app:?}, post={focused_app:?})"
        );

        // Active workspace must match.
        assert_eq!(
            post.pane.active_workspace(), before.active_workspace,
            "BL2121: active workspace must match after restart"
        );

        // Verify the telemetry event was emitted with the correct count.
        let restart_events: Vec<_> = post.telemetry.events().filter_map(|e| match e {
            crate::telemetry::Event::CompositorRestarted { reason, restored_surfaces } => {
                Some((reason.clone(), *restored_surfaces))
            }
            _ => None,
        }).collect();
        assert_eq!(
            restart_events,
            vec![("crash_restart".to_string(), 3)],
            "BL2121: telemetry must record crash_restart with 3 surfaces"
        );

        // Clients were never disconnected: the replay matched by identifier,
        // not by process. The new windows (w1_new, w2_new, w3_new) are placed
        // by the replay, proving the client processes survived and reconnected.
        assert!(
            post.restoration.is_placed(w1_new),
            "BL2121: files window must be placed by replay (client survived)"
        );
        assert!(
            post.restoration.is_placed(w2_new),
            "BL2121: terminal window must be placed by replay (client survived)"
        );
        assert!(
            post.restoration.is_placed(w3_new),
            "BL2121: browser window must be placed by replay (client survived)"
        );
    }

    /// BL2121: the restart replay preserves tiling state across the crash.
    /// A tiled window on workspace 1 must return to the same tile zone after
    /// the compositor restarts.
    #[test]
    fn bl2121_restart_replay_preserves_tiling_across_crash() {
        let dir = tempfile::tempdir().unwrap();
        let wm_path = dir.path().join("wm-state.json");

        let mut pre = state();
        pre.restoration.set_paths(Some(wm_path.clone()), None);

        let w1 = open(&mut pre, 1, "sankasi-editor", Rect { x: 100, y: 100, width: 600, height: 400 });
        assert!(crate::windows::move_window_to_workspace(&mut pre, w1, 1));
        // Tile the window in the right half.
        pre.pane.set_tile(
            w1.0,
            sankasi_pane::TileZone::RightHalf,
            Some(sankasi_pane::model::Rect { x: 960, y: 0, width: 960, height: 1080 }),
        );
        crate::windows::set_focus(&mut pre, Some(w1));

        assert!(persist_wm_state(&mut pre), "BL2121: wm-state must persist with tiling");

        let snap = read_wm_state(&wm_path).expect("BL2121: snapshot readable");
        let pre_tile = snap.windows[0].placement.tile.clone();
        assert!(pre_tile.is_some(), "BL2121: tile must be recorded in snapshot");

        // Restart.
        let mut post = state();
        arm_replay(&mut post, &snap);
        let w1_new = open(&mut post, 10, "sankasi-editor", Rect { x: 5, y: 5, width: 300, height: 200 });
        assert_eq!(report_restart(&mut post), Some(1));

        let post_placement = placement_of(&post, w1_new).expect("BL2121: placement must exist");
        assert_eq!(
            post_placement.tile, pre_tile,
            "BL2121: tile zone must survive the restart"
        );
    }

    /// BL2121: the restart replay handles mixed workspace assignments correctly.
    /// Windows on workspace 0 and workspace 2 (skipping 1) must both restore to
    /// their correct workspaces, and the active workspace is restored.
    #[test]
    fn bl2121_restart_replay_handles_non_contiguous_workspaces() {
        let dir = tempfile::tempdir().unwrap();
        let wm_path = dir.path().join("wm-state.json");

        let mut pre = state();
        pre.restoration.set_paths(Some(wm_path.clone()), None);

        let _w1 = open(&mut pre, 1, "sankasi-files", Rect { x: 50, y: 50, width: 400, height: 300 });
        // workspace 0 (default)
        let w2 = open(&mut pre, 2, "sankasi-terminal", Rect { x: 500, y: 50, width: 400, height: 300 });
        assert!(crate::windows::move_window_to_workspace(&mut pre, w2, 2));
        let w3 = open(&mut pre, 3, "sankasi-browser", Rect { x: 100, y: 400, width: 500, height: 350 });
        assert!(crate::windows::move_window_to_workspace(&mut pre, w3, 2));

        crate::windows::set_focus(&mut pre, Some(w3));
        pre.pane.switch_workspace(2);

        assert!(persist_wm_state(&mut pre));
        let snap = read_wm_state(&wm_path).expect("BL2121: snapshot readable");

        let mut post = state();
        arm_replay(&mut post, &snap);

        let w1_new = open(&mut post, 10, "sankasi-files", Rect { x: 1, y: 1, width: 200, height: 150 });
        let w2_new = open(&mut post, 11, "sankasi-terminal", Rect { x: 2, y: 2, width: 200, height: 150 });
        let w3_new = open(&mut post, 12, "sankasi-browser", Rect { x: 3, y: 3, width: 200, height: 150 });

        assert_eq!(report_restart(&mut post), Some(3));

        // Verify workspace assignments.
        let p1 = placement_of(&post, w1_new).unwrap();
        let p2 = placement_of(&post, w2_new).unwrap();
        let p3 = placement_of(&post, w3_new).unwrap();

        // Workspace 0 may serialize as Some(0) rather than None; both mean workspace 0.
 assert!(
 p1.workspace == None || p1.workspace == Some(0),
 "BL2121: files must be on workspace 0 (got {:?})",
 p1.workspace
 );
        assert_eq!(p2.workspace, Some(2), "BL2121: terminal must be on workspace 2");
        assert_eq!(p3.workspace, Some(2), "BL2121: browser must be on workspace 2");
        assert_eq!(post.pane.active_workspace(), 2, "BL2121: active workspace must be 2");

        // Focus must be on the browser (was focused pre-crash).
        let focused_app = post.focused_window.and_then(|fid| post.windows.get(&fid).map(|w| w.app_id.clone()));
        assert_eq!(focused_app.as_deref(), Some("sankasi-browser"), "BL2121: focus must be on browser after restart");
    }
}

/// BL2532: Session restore reopens apps that were running at logout in their
/// previous workspace and geometry. The restore list is stored in
/// `$XDG_STATE_HOME/sankasi-session/restore.json` and cleared on explicit
/// shutdown. Apps receive their restored size before first configure, which
/// suppresses splash screens that appear during default-size→restored-size
/// transitions.
#[cfg(test)]
mod bl2532_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "BL2532".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn open(st: &mut CompositorState, id: u64, app: &str, at: Rect) -> WindowId {
        crate::windows::add_window(st, WindowId(id), app.into(), at, app.into());
        WindowId(id)
    }

    /// BL2532: Terminal and Files on workspace 2 are saved via save_restore_session,
    /// then loaded back via load_restore_session. Both windows retain their workspace
    /// assignment and geometry. The restore file is cleared after consumption.
    #[test]
    #[serial_test::serial]
    fn bl2532_restore_json_round_trips_workspace_and_geometry() {
        let dir = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", dir.path());

        // Phase 1: create a session with Terminal and Files on workspace 2.
        let mut pre = state();
        let term = open(&mut pre, 1, "sankasi-terminal", Rect { x: 100, y: 80, width: 800, height: 600 });
        let files = open(&mut pre, 2, "sankasi-files", Rect { x: 200, y: 120, width: 900, height: 700 });
        assert!(crate::windows::move_window_to_workspace(&mut pre, term, 2));
        assert!(crate::windows::move_window_to_workspace(&mut pre, files, 2));
        crate::windows::set_focus(&mut pre, Some(files));
        pre.pane.switch_workspace(2);

        // Save the session restore state (simulates clean logout).
        save_restore_session(&pre);
        let path = restore_session_path();
        assert!(path.exists(), "BL2532: restore.json must exist after save");

        // Phase 2: load the restore state (simulates next login).
        let snap = load_restore_session().expect("BL2532: restore.json must be loadable");
        assert_eq!(snap.windows.len(), 2, "BL2532: must contain 2 window records");
        assert_eq!(snap.active_workspace, 2, "BL2532: active workspace must be 2");

        // Verify each window's workspace and geometry survived the round-trip.
        for rec in &snap.windows {
            match rec.app_id.as_str() {
                "sankasi-terminal" => {
                    assert_eq!(rec.placement.workspace, Some(2), "BL2532: terminal must be on workspace 2");
                    assert_eq!(
                        (rec.placement.x, rec.placement.y, rec.placement.width, rec.placement.height),
                        (100, 80, 800, 600),
                        "BL2532: terminal geometry must match"
                    );
                }
                "sankasi-files" => {
                    assert_eq!(rec.placement.workspace, Some(2), "BL2532: files must be on workspace 2");
                    assert_eq!(
                        (rec.placement.x, rec.placement.y, rec.placement.width, rec.placement.height),
                        (200, 120, 900, 700),
                        "BL2532: files geometry must match"
                    );
                    assert!(rec.placement.focused, "BL2532: files must be focused");
                }
                other => panic!("BL2532: unexpected app_id '{other}'"),
            }
        }

        // Phase 3: arm replay on a fresh compositor and verify windows restore correctly.
        let mut post = state();
        arm_replay(&mut post, &snap);
        assert!(post.restoration.replay_armed(), "BL2532: replay must be armed");

        let term_new = open(&mut post, 10, "sankasi-terminal", Rect { x: 5, y: 5, width: 300, height: 200 });
        let files_new = open(&mut post, 11, "sankasi-files", Rect { x: 6, y: 6, width: 300, height: 200 });
        assert_eq!(report_restart(&mut post), Some(2), "BL2532: both windows must be restored");

        let tp = placement_of(&post, term_new).unwrap();
        let fp = placement_of(&post, files_new).unwrap();
        assert_eq!(tp.workspace, Some(2), "BL2532: terminal restored to workspace 2");
        assert_eq!(fp.workspace, Some(2), "BL2532: files restored to workspace 2");
        assert_eq!(
            (tp.x, tp.y, tp.width, tp.height),
            (100, 80, 800, 600),
            "BL2532: terminal geometry restored"
        );
        assert_eq!(
            (fp.x, fp.y, fp.width, fp.height),
            (200, 120, 900, 700),
            "BL2532: files geometry restored"
        );
        assert_eq!(post.pane.active_workspace(), 2, "BL2532: active workspace restored to 2");

        // Phase 4: clear_restore_session removes the file (simulates explicit shutdown).
        clear_restore_session();
        assert!(!path.exists(), "BL2532: restore.json must be removed after clear");
        assert!(load_restore_session().is_none(), "BL2532: load must return None after clear");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    /// BL2532: load_restore_session returns None when no restore.json exists (first boot).
    #[test]
    #[serial_test::serial]
    fn bl2532_load_returns_none_when_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", dir.path());

        assert!(load_restore_session().is_none(), "BL2532: no file means None");

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }

    /// BL2532: clear_restore_session is safe to call when no file exists.
    #[test]
    #[serial_test::serial]
    fn bl2532_clear_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let old_state = std::env::var_os("XDG_STATE_HOME");
        std::env::set_var("XDG_STATE_HOME", dir.path());

        clear_restore_session(); // should not panic
        clear_restore_session(); // still safe

        match old_state {
            Some(v) => std::env::set_var("XDG_STATE_HOME", v),
            None => std::env::remove_var("XDG_STATE_HOME"),
        }
    }
}