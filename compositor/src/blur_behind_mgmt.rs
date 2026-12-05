//! BL4413: server-side handler for org_kde_kwin_blur protocol.
//!
//! Third-party GTK/Qt apps use this standard KDE protocol to declare blur-behind
//! regions on their surfaces. The compositor maps these to material.sidebar (material 0)
//! vibrancy regions so third-party app bodies get the same acrylic treatment as Sankasi
//! sidebars. This extends window glass (BL4411) to non-Sankasi applications.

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
        wayland_scanner::generate_interfaces!("protocols/org_kde_kwin_blur.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/org_kde_kwin_blur.xml");
}

use crate::state::CompositorState;
use crate::wayland_socket::WaylandServerState as S;
use proto::org_kde_kwin_blur::{self as blur, OrgKdeKwinBlur};
use proto::org_kde_kwin_blur_manager::{self as manager, OrgKdeKwinBlurManager};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::sync::Mutex;

pub use crate::state::VibrancyRegion as Region;
pub const MAX_REGIONS: usize = Region::MAX_REGIONS;

/// Pending blur regions between set_region calls and commit.
#[derive(Default)]
pub struct Pending(Mutex<Vec<Region>>);

/// The blur objects bound (each with its surface) and what was committed since the main loop last looked.
#[derive(Default)]
pub struct State {
    pub objects: Vec<(OrgKdeKwinBlur, WlSurface)>,
    pub commits: Vec<(WlSurface, Vec<Region>)>,
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, OrgKdeKwinBlurManager, _>(1, ());
}

impl GlobalDispatch<OrgKdeKwinBlurManager, ()> for S {
    fn bind(
        _state: &mut S,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<OrgKdeKwinBlurManager>,
        _: &(),
        data_init: &mut DataInit<'_, S>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<OrgKdeKwinBlurManager, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        _m: &OrgKdeKwinBlurManager,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, S>,
    ) {
        if let manager::Request::Create { id, surface } = request {
            let b = data_init.init(id, Pending::default());
            state.blur_behind_mgmt.objects.push((b, surface));
        }
    }
}

impl Dispatch<OrgKdeKwinBlur, Pending> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        b: &OrgKdeKwinBlur,
        request: blur::Request,
        data: &Pending,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        match request {
            // BL4413: set_region accumulates regions; width/height 0 clears pending list.
            blur::Request::SetRegion { x, y, width, height } => {
                let mut p = data.0.lock().unwrap();
                if width <= 0 || height <= 0 {
                    p.clear();
                } else if p.len() < MAX_REGIONS {
                    // Map to material 0 (sidebar) — the acrylic body material for third-party apps.
                    if let Some(r) = Region::sanitised(x, y, width, height, 0) {
                        p.push(r);
                    }
                }
            }
            blur::Request::Commit => {
                let list = data.0.lock().unwrap().clone();
                if let Some((_, s)) = state.blur_behind_mgmt.objects.iter().find(|(x, _)| x == b) {
                    let s = s.clone();
                    state.blur_behind_mgmt.commits.push((s, list));
                    state.wayland_dirty = true;
                }
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        b: &OrgKdeKwinBlur,
        _data: &Pending,
    ) {
        state.blur_behind_mgmt.objects.retain(|(x, _)| x != b);
    }
}

impl State {
    /// Applies what the apps committed to their windows. Called from the main loop with the window ids' surfaces.
    /// BL4413: stores blur-behind regions in state.vibrancy alongside native vibrancy regions,
    /// using material 0 (sidebar) so the existing vibrancy rendering pipeline handles them.
    pub fn apply(
        &mut self,
        state: &mut CompositorState,
        surfaces: &std::collections::HashMap<crate::state::WindowId, WlSurface>,
    ) {
        self.objects.retain(|(v, _)| v.is_alive());
        let id_of = |s: &WlSurface| surfaces.iter().find(|(_, x)| *x == s).map(|(w, _)| *w);
        let commits = std::mem::take(&mut self.commits);
        for (s, list) in commits {
            match id_of(&s) {
                Some(w) if state.windows.contains_key(&w) => {
                    if list.is_empty() {
                        // Clear only blur-behind regions (material 0), preserving native vibrancy.
                        if let Some(existing) = state.vibrancy.get(&w) {
                            let kept: Vec<Region> = existing.iter().filter(|r| r.material != 0).cloned().collect();
                            if kept.is_empty() {
                                if state.vibrancy.remove(&w).is_some() {
                                    tracing::info!(window = w.0, "blur_behind: regions cleared");
                                }
                            } else if state.vibrancy.get(&w) != Some(&kept) {
                                state.vibrancy.insert(w, kept);
                            }
                        }
                    } else {
                        // Merge: keep non-material-0 regions, replace material-0 with new blur-behind.
                        let mut merged: Vec<Region> = state
                            .vibrancy
                            .get(&w)
                            .map(|v| v.iter().filter(|r| r.material != 0).cloned().collect())
                            .unwrap_or_default();
                        merged.extend(list.iter().cloned());
                        if merged.len() <= MAX_REGIONS && state.vibrancy.get(&w) != Some(&merged) {
                            tracing::info!(window = w.0, regions = merged.len(), "blur_behind: regions set");
                            state.vibrancy.insert(w, merged);
                        }
                    }
                    state.wayland_dirty = true;
                }
                _ => self.commits.push((s, list)), // the window is not there yet
            }
        }
        // a surface that is gone takes its commit with it
        self.commits.retain(|(s, _)| s.is_alive());
    }
}

#[cfg(test)]
mod bl4413_tests {
    use super::*;

    #[test]
    fn bl4413_blur_region_maps_to_material_zero() {
        // Blur-behind regions are mapped to material 0 (sidebar) for acrylic body rendering.
        let r = Region::sanitised(0, 0, 800, 600, 0).expect("BL4413: valid region must be accepted");
        assert_eq!(r.material, 0, "BL4413: blur-behind must map to material 0 (sidebar)");
        assert_eq!(r.width, 800);
        assert_eq!(r.height, 600);
    }

    #[test]
    fn bl4413_max_regions_matches_vibrancy() {
        assert_eq!(MAX_REGIONS, 8, "BL4413: blur-behind max regions must match vibrancy limit");
    }

    #[test]
    fn bl4413_invalid_regions_rejected() {
        assert!(Region::sanitised(0, 0, 0, 600, 0).is_none(), "BL4413: zero-width rejected");
        assert!(Region::sanitised(0, 0, 800, -1, 0).is_none(), "BL4413: negative height rejected");
        assert!(Region::sanitised(1_000_000, 0, 200, 600, 0).is_none(), "BL4413: absurd position rejected");
    }
}