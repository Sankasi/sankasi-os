//! BL1758 (docs/design/fluid.md 7.4, hybrid composition): the `sankasi_composition_v1` protocol (protocols/sankasi-composition-v1.xml),
//! server side. A client whose window is static says so and stops drawing; the compositor keeps compositing the window's last
//! buffer for moves, resize animations and workspace transitions, and sends it no frame callbacks. A suspended or idle client's
//! surface is composited from its last buffer the same way (every window is: the server never needs a commit to show one).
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-composition-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-composition-v1.xml");
}

use crate::state::{CompositorState, WindowId};
use crate::wayland_socket::WaylandServerState as S;
use proto::sankasi_composition_manager_v1::{self as manager, SankasiCompositionManagerV1};
use proto::sankasi_composition_v1::{self as comp, SankasiCompositionV1};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

/// Who composites a window's scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Composition {
    /// the client draws and answers frame callbacks (the default)
    #[default]
    Client,
    /// the window is static: the server composites its last scene and sends it no frame callbacks
    Server,
}

/// The composition objects bound (each with its surface) and the declarations made since the main loop last looked.
#[derive(Default)]
pub struct State {
    pub objects: Vec<(SankasiCompositionV1, WlSurface)>,
    pub declared: Vec<(WlSurface, Composition)>,
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, SankasiCompositionManagerV1, _>(1, ());
}

impl GlobalDispatch<SankasiCompositionManagerV1, ()> for S {
    fn bind(_s: &mut S, _dh: &DisplayHandle, _c: &Client, resource: New<SankasiCompositionManagerV1>, _: &(), data_init: &mut DataInit<'_, S>) {
        data_init.init(resource, ());
    }
}

impl Dispatch<SankasiCompositionManagerV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        _m: &SankasiCompositionManagerV1,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, S>,
    ) {
        if let manager::Request::GetComposition { id, surface } = request {
            let c = data_init.init(id, ());
            state.composition_mgmt.objects.push((c, surface));
        }
    }
}

impl Dispatch<SankasiCompositionV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        c: &SankasiCompositionV1,
        request: comp::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        if let comp::Request::SetMode { mode } = request {
            let mode = match mode {
                smithay::reexports::wayland_server::WEnum::Value(comp::Mode::Server) => Composition::Server,
                _ => Composition::Client,
            };
            if let Some((_, s)) = state.composition_mgmt.objects.iter().find(|(x, _)| x == c) {
                let s = s.clone();
                state.composition_mgmt.declared.push((s, mode));
            }
        }
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        c: &SankasiCompositionV1,
        _data: &(),
    ) {
        // the window returns to client composition
        if let Some((_, s)) = state.composition_mgmt.objects.iter().find(|(x, _)| x == c) {
            let s = s.clone();
            state.composition_mgmt.declared.push((s, Composition::Client));
        }
        state.composition_mgmt.objects.retain(|(x, _)| x != c);
    }
}

impl State {
    /// Applies what the apps declared to their windows. Called from the main loop with the window ids' surfaces.
    pub fn apply(
        &mut self,
        state: &mut CompositorState,
        surfaces: &std::collections::HashMap<WindowId, WlSurface>,
    ) {
        self.objects.retain(|(v, _)| v.is_alive());
        let id_of = |s: &WlSurface| surfaces.iter().find(|(_, x)| *x == s).map(|(w, _)| *w);
        for (s, mode) in std::mem::take(&mut self.declared) {
            match id_of(&s) {
                Some(w) if state.windows.contains_key(&w) => {
                    match mode {
                        Composition::Server => {
                            if state.server_composed.insert(w) {
                                tracing::info!(window = w.0, "composition: the window is static, composited by the server");
                            }
                        }
                        Composition::Client => {
                            state.server_composed.remove(&w);
                        }
                    }
                }
                _ if s.is_alive() => self.declared.push((s, mode)), // the window is not there yet
                _ => {}
            }
        }
        state.server_composed.retain(|w| state.windows.contains_key(w));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_client_composition() {
        assert_eq!(Composition::default(), Composition::Client);
    }
}
