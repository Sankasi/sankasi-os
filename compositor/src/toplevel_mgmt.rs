//! DG9 (docs/design/desktop-checklist.md): zwlr_foreign_toplevel_manager_v1 for the desktop's own surfaces, so the
//! dock can show each minimised window as an item of its own and bring it back. ext_foreign_toplevel_list_v1 (DP9)
//! tells a surface a window's app id and title only; this protocol adds its state (minimised, activated, maximised,
//! fullscreen) and takes requests on it: activate, minimise, un-minimise, maximise, un-maximise and close.
//!
//! The same trust rule as layer shell and the window list (CG11): only a client the shell broker connected (the dock,
//! the top bar, the overview) sees the global; titles are the user's, and no app sees another's windows. A request
//! is kept until the main loop applies it to the compositor's windows (windows::activate, windows::minimize,
//! windows::close_window, the maximise toggle), so it goes the way a title bar button does.
use crate::state::{CompositorState, WindowId};
use crate::wayland_socket::WaylandServerState as S;
use smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1},
};
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A request on a window, applied by the main loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Activate,
    Minimize,
    Unminimize,
    Maximize,
    Unmaximize,
    /// TB7: the top bar's full-screen button
    Fullscreen,
    Unfullscreen,
    Close,
}

/// What a handle was last told.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sent {
    title: String,
    app_id: String,
    states: Vec<u32>,
    /// the window this one is a dialog of (xdg_toplevel.set_parent), told with the parent event (v3)
    parent: Option<WindowId>,
    outputs: Vec<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
}

/// The managers bound, each window's handle under each, and the requests waiting for the main loop.
#[derive(Default)]
pub struct State {
    managers: Vec<ZwlrForeignToplevelManagerV1>,
    handles: HashMap<(ObjectId, WindowId), (ZwlrForeignToplevelHandleV1, Sent)>,
    pub requests: Vec<(WindowId, Request)>,
}

/// The protocol version offered (3: fullscreen and the parent event).
const VERSION: u32 = 3;

/// The global, seen only by trusted clients while the filter is on (as layer shell).
pub fn create_global(dh: &DisplayHandle, filter_on: Arc<AtomicBool>) {
    dh.create_global::<S, ZwlrForeignToplevelManagerV1, _>(VERSION, filter_on);
}

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, Arc<AtomicBool>> for S {
    fn bind(
        state: &mut S,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrForeignToplevelManagerV1>,
        _filter: &Arc<AtomicBool>,
        data_init: &mut DataInit<'_, S>,
    ) {
        let m = data_init.init(resource, ());
        state.toplevel_mgmt.managers.push(m);
        // the next sync tells it every window
        state.wayland_dirty = true;
    }

    fn can_view(client: Client, filter: &Arc<AtomicBool>) -> bool {
        crate::wayland_socket::layer_shell_allowed(filter.load(Ordering::SeqCst), &client)
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        m: &ZwlrForeignToplevelManagerV1,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        if let manager::Request::Stop = request {
            m.finished();
            state.toplevel_mgmt.forget_manager(&m.id());
        }
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        m: &ZwlrForeignToplevelManagerV1,
        _data: &(),
    ) {
        state.toplevel_mgmt.forget_manager(&m.id());
    }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, WindowId> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        _h: &ZwlrForeignToplevelHandleV1,
        request: handle::Request,
        wid: &WindowId,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        let r = match request {
            handle::Request::Activate { .. } => Request::Activate,
            handle::Request::SetMinimized => Request::Minimize,
            handle::Request::UnsetMinimized => Request::Unminimize,
            handle::Request::SetMaximized => Request::Maximize,
            handle::Request::UnsetMaximized => Request::Unmaximize,
            handle::Request::SetFullscreen { .. } => Request::Fullscreen,
            handle::Request::UnsetFullscreen => Request::Unfullscreen,
            handle::Request::Close => Request::Close,
            // set_rectangle (a minimise target), destroy: nothing to do here
            _ => return,
        };
        state.toplevel_mgmt.requests.push((*wid, r));
        state.wayland_dirty = true;
    }
}

impl State {
    /// The window whose handle `proto_id` (the object id in the client's own numbering) belongs to `client`: a client
    /// can name only the windows it was told about (sankasi_workspace_v1 `move_window`).
    pub fn window_of(
        &self,
        client: &smithay::reexports::wayland_server::backend::ClientId,
        proto_id: u32,
    ) -> Option<WindowId> {
        self.handles.iter().find_map(|((_, wid), (h, _))| {
            (h.id().protocol_id() == proto_id
                && h.client().map(|c| c.id()).as_ref() == Some(client))
            .then_some(*wid)
        })
    }

    fn forget_manager(&mut self, id: &ObjectId) {
        self.managers.retain(|m| &m.id() != id);
        self.handles.retain(|(mid, _), _| mid != id);
    }

    /// Every manager learns each window, a change to one, and that one closed.
    pub fn sync(
        &mut self,
        dh: &DisplayHandle,
        state: &CompositorState,
        parents: &HashMap<WindowId, WindowId>,
    ) {
        self.managers.retain(|m| m.is_alive());
        let live: Vec<ObjectId> = self.managers.iter().map(|m| m.id()).collect();
        // windows gone, or managers gone
        let gone: Vec<(ObjectId, WindowId)> = self
            .handles
            .keys()
            .filter(|(mid, wid)| !state.windows.contains_key(wid) || !live.contains(mid))
            .cloned()
            .collect();
        for k in gone {
            if let Some((h, _)) = self.handles.remove(&k) {
                if h.is_alive() {
                    h.closed();
                }
            }
        }
        for m in &self.managers {
            let Some(client) = m.client() else { continue };
            for (wid, ws) in &state.windows {
                let want = Sent {
                    title: crate::shell::title_lines(&ws.title).0.to_string(),
                    app_id: ws.app_id.clone(),
                    states: states_of(state, *wid),
                    outputs: self.handles.get(&(m.id(), *wid)).map(|(_, s)| s.outputs.clone()).unwrap_or_default(),
                    // told in the second pass below, once every handle exists
                    parent: self
                        .handles
                        .get(&(m.id(), *wid))
                        .and_then(|(_, s)| s.parent),
                };
                let key = (m.id(), *wid);
                match self.handles.get_mut(&key) {
                    None => {
                        let Ok(h) = client
                            .create_resource::<ZwlrForeignToplevelHandleV1, WindowId, S>(
                                dh,
                                m.version(),
                                *wid,
                            )
                        else {
                            continue;
                        };
                        m.toplevel(&h);
                        h.title(want.title.clone());
                        h.app_id(want.app_id.clone());
                        h.state(state_bytes(&want.states));
                        h.done();
                        self.handles.insert(key, (h, want));
                    }
                    Some((h, sent)) if *sent != want => {
                        if sent.title != want.title {
                            h.title(want.title.clone());
                        }
                        if sent.app_id != want.app_id {
                            h.app_id(want.app_id.clone());
                        }
                        if sent.states != want.states {
                            h.state(state_bytes(&want.states));
                        }
                        h.done();
                        *sent = want;
                    }
                    Some(_) => {}
                }
            }
        }
        // the parent event names another window's handle, so it follows once all of them exist
        let now: Vec<(ObjectId, WindowId, Option<WindowId>)> = self
            .handles
            .iter()
            .filter_map(|((mid, wid), (_, sent))| {
                let want = parents
                    .get(wid)
                    .copied()
                    .filter(|p| state.windows.contains_key(p));
                (sent.parent != want).then(|| (mid.clone(), *wid, want))
            })
            .collect();
        for (mid, wid, want) in now {
            let parent_handle =
                want.and_then(|p| self.handles.get(&(mid.clone(), p)).map(|(h, _)| h.clone()));
            if want.is_some() && parent_handle.is_none() {
                continue; // the parent is not known to this manager yet
            }
            if let Some((h, sent)) = self.handles.get_mut(&(mid, wid)) {
                if h.version() >= 3 {
                    h.parent(parent_handle.as_ref());
                    h.done();
                }
                sent.parent = want;
            }
        }
    }

    /// BL508: publish each window's owning output using resources bound by this
    /// manager's client. Numeric output indices are not protocol object IDs.
    pub fn sync_outputs(&mut self, dh: &DisplayHandle, state: &CompositorState,
        bound: &HashMap<ObjectId, usize>) {
        use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
        for ((_, wid), (handle, sent)) in &mut self.handles {
            let Some(client) = handle.client() else { continue };
            let coverage = window_outputs(state, *wid);
            let outputs: Vec<WlOutput> = bound.iter().filter(|(_, i)| coverage.contains(i))
                .filter_map(|(id, _)| WlOutput::from_id(dh, id.clone()).ok())
                .filter(|output| output.client().is_some_and(|c| c.id() == client.id()))
                .collect();
            let mut changed = false;
            for old in &sent.outputs {
                if !outputs.contains(old) && old.is_alive() { handle.output_leave(old); changed = true; }
            }
            for output in &outputs {
                if !sent.outputs.contains(output) { handle.output_enter(output); changed = true; }
            }
            if changed { handle.done(); }
            sent.outputs = outputs;
        }
    }

    /// The requests made since the last call, applied to the windows as their title bar buttons would. The window
    /// the last activate brought forward, if any (it takes the keyboard back from an on-demand surface, as a click).
    pub fn apply(&mut self, state: &mut CompositorState) -> Option<WindowId> {
        let mut activated = None;
        for (wid, r) in std::mem::take(&mut self.requests) {
            let Some(ws) = state.windows.get(&wid) else {
                continue;
            };
            tracing::info!(window = wid.0, request = ?r, "DG9: a desktop surface's request on a window");
            match r {
                Request::Activate | Request::Unminimize => {
                    crate::windows::activate(state, wid);
                    activated = Some(wid);
                }
                Request::Minimize => crate::windows::minimize(state, wid),
                Request::Close => crate::windows::close_window(state, wid),
                Request::Maximize if !ws.maximized => state.pending_maximize_toggle.push(wid),
                Request::Unmaximize if ws.maximized => state.pending_maximize_toggle.push(wid),
                Request::Fullscreen if !ws.fullscreen => {
                    if let Err(e) = crate::windows::set_fullscreen(state, wid, true) {
                        tracing::warn!("TB7: full screen refused: {e}");
                    }
                }
                Request::Unfullscreen if ws.fullscreen => {
                    if let Err(e) = crate::windows::set_fullscreen(state, wid, false) {
                        tracing::warn!("TB7: leaving full screen refused: {e}");
                    }
                }
                _ => {}
            }
        }
        activated
    }
}

/// The protocol's states of a window: maximized 0, minimized 1, activated 2, fullscreen 3.
fn states_of(state: &CompositorState, wid: WindowId) -> Vec<u32> {
    let Some(ws) = state.windows.get(&wid) else {
        return vec![];
    };
    let mut s = vec![];
    if ws.maximized {
        s.push(0);
    }
    if ws.minimized {
        s.push(1);
    }
    if state.focused_window == Some(wid) && !ws.minimized {
        s.push(2);
    }
    if ws.fullscreen {
        s.push(3);
    }
    s
}

/// A wl_array of u32, native byte order.
fn state_bytes(s: &[u32]) -> Vec<u8> {
    s.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

/// Logical output coverage, including a window spanning a monitor boundary.
fn window_outputs(state: &CompositorState, wid: WindowId) -> Vec<usize> {
    let Some(window) = state.windows.get(&wid) else { return Vec::new() };
    let r = window.geometry;
    let mut indices: Vec<_> = state.outputs.iter().enumerate().filter(|(_, out)| {
        let (w, h) = out.config.logical_size();
        out.active && (r.x as i64) < out.position.0 as i64 + w as i64
            && (r.y as i64) < out.position.1 as i64 + h as i64
            && r.x as i64 + r.width as i64 > out.position.0 as i64
            && r.y as i64 + r.height as i64 > out.position.1 as i64
    }).map(|(index, _)| index).collect();
    if indices.is_empty() {
        let assigned = state.window_output.get(&wid).copied().unwrap_or(0);
        if state.outputs.get(assigned).is_some_and(|out| out.active) { indices.push(assigned); }
    }
    indices
}
