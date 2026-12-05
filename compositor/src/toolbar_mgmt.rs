//! Design review 12 Nov (DG-TB): the `sankasi_toolbar_v1` protocol (protocols/sankasi-toolbar-v1.xml), server side. An app tells the compositor
//! the actions of its window (an id it chose, a label, an icon name); the title bar draws them in its one row (compositor/src/ssd.rs,
//! shell/ssd_paint.rs) with a "..." menu for the ones that do not fit, and the compositor says which one was pressed. The layout and the
//! cutting of what an app sends are Pane's (platform/pane/src/toolbar.rs); this keeps what each window said and routes the press.
//!
//! The global is offered to every client: the actions are its own window's, and `Action::sanitised` bounds what they can say.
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-toolbar-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-toolbar-v1.xml");
}

use crate::state::CompositorState;
use crate::wayland_socket::WaylandServerState as S;
use sankasi_pane::toolbar::{Action, MAX_ACTIONS};
use proto::sankasi_toolbar_manager_v1::{self as manager, SankasiToolbarManagerV1};
use proto::sankasi_toolbar_v1::{self as toolbar, SankasiToolbarV1};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::sync::Mutex;

/// What one toolbar object holds between `begin` and `commit`.
#[derive(Default)]
pub struct Pending(Mutex<Vec<Action>>);

/// The toolbars bound (each with its surface) and what was committed or pressed since the main loop last looked.
#[derive(Default)]
pub struct State {
    toolbars: Vec<(SankasiToolbarV1, WlSurface)>,
    commits: Vec<(WlSurface, Vec<Action>)>,
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, SankasiToolbarManagerV1, _>(1, ());
}

impl GlobalDispatch<SankasiToolbarManagerV1, ()> for S {
    fn bind(
        _state: &mut S,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<SankasiToolbarManagerV1>,
        _: &(),
        data_init: &mut DataInit<'_, S>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<SankasiToolbarManagerV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        _m: &SankasiToolbarManagerV1,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, S>,
    ) {
        if let manager::Request::GetToolbar { id, surface } = request {
            let t = data_init.init(id, Pending::default());
            state.toolbar_mgmt.toolbars.push((t, surface));
        }
    }
}

impl Dispatch<SankasiToolbarV1, Pending> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        t: &SankasiToolbarV1,
        request: toolbar::Request,
        data: &Pending,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        match request {
            toolbar::Request::Begin => data.0.lock().unwrap().clear(),
            toolbar::Request::Add {
                id,
                label,
                icon,
                flags,
            } => {
                let mut p = data.0.lock().unwrap();
                if p.len() < MAX_ACTIONS {
                    if let Some(a) = Action::sanitised(id, &label, &icon, flags) {
                        p.push(a);
                    }
                }
            }
            toolbar::Request::Commit => {
                let list = data.0.lock().unwrap().clone();
                if let Some((_, s)) = state.toolbar_mgmt.toolbars.iter().find(|(x, _)| x == t) {
                    let s = s.clone();
                    state.toolbar_mgmt.commits.push((s, list));
                    state.wayland_dirty = true;
                }
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        t: &SankasiToolbarV1,
        _data: &Pending,
    ) {
        state.toolbar_mgmt.toolbars.retain(|(x, _)| x != t);
    }
}

impl State {
    /// Applies what the apps committed to their windows, and tells the apps which actions were pressed. Called from the main loop with
    /// the window ids' surfaces (`surfaces`).
    pub fn apply(
        &mut self,
        state: &mut CompositorState,
        surfaces: &std::collections::HashMap<crate::state::WindowId, WlSurface>,
    ) {
        self.toolbars.retain(|(t, _)| t.is_alive());
        let id_of = |s: &WlSurface| surfaces.iter().find(|(_, x)| *x == s).map(|(w, _)| *w);
        let commits = std::mem::take(&mut self.commits);
        for (s, list) in commits {
            match id_of(&s) {
                Some(w) => {
                    if let Some(ws) = state.windows.get_mut(&w) {
                        if ws.toolbar != list {
                            ws.toolbar = list;
                            state.wayland_dirty = true;
                        }
                    } else {
                        self.commits.push((s, list)); // the window is not there yet
                    }
                }
                None => self.commits.push((s, list)),
            }
        }
        // a surface that is gone takes its commit with it
        self.commits.retain(|(s, _)| s.is_alive());
        for (w, id) in std::mem::take(&mut state.pending_toolbar_activations) {
            if let Some(s) = surfaces.get(&w) {
                for (t, ts) in &self.toolbars {
                    if ts == s {
                        t.activated(id);
                    }
                }
            }
        }
    }
}
