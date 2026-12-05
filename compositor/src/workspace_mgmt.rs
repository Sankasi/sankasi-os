//! Window audit item 7: the `sankasi_workspace_v1` protocol (protocols/sankasi-workspace-v1.xml), server side. The
//! dock shows the workspace strip and switches between workspaces; the workspaces stay the pane model's
//! (state.pane, platform/pane), this only tells a trusted client how many there are, which one is shown and how many
//! windows each holds, and keeps its requests (show one, add one) until the main loop applies them through the same
//! windows::switch_workspace and windows::add_workspace a swipe or a key uses.
//!
//! The same trust rule as layer shell and the toplevel management protocol (CG11): only a client the shell broker
//! connected sees the global, since how the user arranged their windows is theirs.
#![allow(
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports,
    missing_docs,
    clippy::all
)]

pub mod proto {
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/sankasi-workspace-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-workspace-v1.xml");
}

use crate::state::CompositorState;
use crate::wayland_socket::WaylandServerState as S;
use proto::sankasi_workspace_manager_v1::{self as manager, SankasiWorkspaceManagerV1};
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A request from the dock, applied by the main loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Switch(usize),
    Add,
    /// Put this window on that workspace (`move_window`, protocol version 2)
    MoveWindow(crate::state::WindowId, usize),
}

/// The managers bound (each with what it was last told) and the requests waiting for the main loop.
#[derive(Default)]
pub struct State {
    managers: Vec<(SankasiWorkspaceManagerV1, Option<(u32, Vec<u32>)>)>,
    pub requests: Vec<Request>,
}

/// The global, seen only by trusted clients while the filter is on (as layer shell).
pub fn create_global(dh: &DisplayHandle, filter_on: Arc<AtomicBool>) {
    dh.create_global::<S, SankasiWorkspaceManagerV1, _>(2, filter_on);
}

impl GlobalDispatch<SankasiWorkspaceManagerV1, Arc<AtomicBool>> for S {
    fn bind(
        state: &mut S,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<SankasiWorkspaceManagerV1>,
        _filter: &Arc<AtomicBool>,
        data_init: &mut DataInit<'_, S>,
    ) {
        let m = data_init.init(resource, ());
        state.workspace_mgmt.managers.push((m, None));
        // the next sync tells it the strip
        state.wayland_dirty = true;
    }

    fn can_view(client: Client, filter: &Arc<AtomicBool>) -> bool {
        crate::wayland_socket::layer_shell_allowed(filter.load(Ordering::SeqCst), &client)
    }
}

impl Dispatch<SankasiWorkspaceManagerV1, ()> for S {
    fn request(
        state: &mut S,
        client: &Client,
        _m: &SankasiWorkspaceManagerV1,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        match request {
            manager::Request::Switch { index } => state
                .workspace_mgmt
                .requests
                .push(Request::Switch(index as usize)),
            manager::Request::Add => state.workspace_mgmt.requests.push(Request::Add),
            manager::Request::MoveWindow { toplevel, index } => {
                // the window is named by the handle this client holds: only a window it can see is one it can move
                match state.toplevel_mgmt.window_of(&client.id(), toplevel) {
                    Some(wid) => state
                        .workspace_mgmt
                        .requests
                        .push(Request::MoveWindow(wid, index as usize)),
                    None => tracing::warn!(toplevel, "move_window: no such window for this client"),
                }
            }
            _ => return,
        }
        state.wayland_dirty = true;
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        m: &SankasiWorkspaceManagerV1,
        _data: &(),
    ) {
        state.workspace_mgmt.forget(&m.id());
    }
}

/// How many windows each workspace holds, in strip order.
pub fn counts(state: &CompositorState) -> Vec<u32> {
    let n = state.pane.workspaces().len();
    let mut c = vec![0u32; n];
    for id in state.windows.keys() {
        // BL1639: an allWorkspaces window is present in every workspace
        if crate::windows::collection::in_every_workspace(state, *id) {
            c.iter_mut().for_each(|slot| *slot += 1);
            continue;
        }
        let w = crate::windows::window_workspace(state, *id);
        if let Some(slot) = c.get_mut(w) {
            *slot += 1;
        }
    }
    c
}

impl State {
    fn forget(&mut self, id: &ObjectId) {
        self.managers.retain(|(m, _)| &m.id() != id);
    }

    /// Every manager is told the strip when it changed (or when it first asks).
    pub fn sync(&mut self, state: &CompositorState) {
        self.managers.retain(|(m, _)| m.is_alive());
        if self.managers.is_empty() {
            return;
        }
        let want = (state.pane.active_workspace() as u32, counts(state));
        for (m, sent) in &mut self.managers {
            if sent.as_ref() != Some(&want) {
                let bytes: Vec<u8> = want.1.iter().flat_map(|v| v.to_ne_bytes()).collect();
                m.state(want.0, bytes);
                *sent = Some(want.clone());
            }
        }
    }

    /// The requests made since the last call, applied as a swipe or a key would apply them.
    pub fn apply(&mut self, state: &mut CompositorState) {
        for r in std::mem::take(&mut self.requests) {
            tracing::info!(request = ?r, "window audit 7: a desktop surface's workspace request");
            match r {
                Request::Switch(i) => crate::windows::switch_workspace(state, i),
                Request::Add => {
                    let i = crate::windows::add_workspace(state);
                    crate::windows::switch_workspace(state, i);
                }
                Request::MoveWindow(wid, i) => {
                    use crate::tessera_integration::validate_move_to_workspace;
                    if !state.windows.contains_key(&wid) {
                        continue;
                    }
                    let n = state.pane.workspaces().len();
                    match validate_move_to_workspace(wid.0, i, n) {
                        sankasi_tessera::MoveToWorkspaceResult::Moved { .. } => {
                            // Use the same output handoff and visibility/focus
                            // repair as keyboard and overview workspace moves.
                            crate::windows::move_window_to_workspace(state, wid, i);
                        }
                        sankasi_tessera::MoveToWorkspaceResult::Refused(r) => {
                            tracing::warn!("move_window refused: {r:?}")
                        }
                    }
                }
            }
        }
    }
}
