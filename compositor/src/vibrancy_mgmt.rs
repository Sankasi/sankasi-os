//! Review 26 Nov (vibrancy): the `sankasi_vibrancy_v1` protocol (protocols/sankasi-vibrancy-v1.xml), server side. An app says which
//! regions of its window are frosted (the sidebar of Files, Settings, the Store); the compositor draws the vibrancy material under
//! the window's pixels there (shell/glass.rs `draw_vibrancy`, windows/motion.rs). The global is offered to every client: the regions are
//! its own window's, and `Region::sanitised` bounds what they can say.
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
        wayland_scanner::generate_interfaces!("protocols/sankasi-vibrancy-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocols/sankasi-vibrancy-v1.xml");
}

use crate::state::CompositorState;
use crate::wayland_socket::WaylandServerState as S;
use proto::sankasi_vibrancy_manager_v1::{self as manager, SankasiVibrancyManagerV1};
use proto::sankasi_vibrancy_v1::{self as vib, SankasiVibrancyV1};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::sync::Mutex;

pub use crate::state::VibrancyRegion as Region;
pub const MAX_REGIONS: usize = Region::MAX_REGIONS;

/// What one vibrancy object holds between `begin` and `commit`.
#[derive(Default)]
pub struct Pending(Mutex<Vec<Region>>);

/// The vibrancy objects bound (each with its surface) and what was committed since the main loop last looked.
#[derive(Default)]
pub struct State {
    pub objects: Vec<(SankasiVibrancyV1, WlSurface)>,
    pub commits: Vec<(WlSurface, Vec<Region>)>,
}

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<S, SankasiVibrancyManagerV1, _>(1, ());
}

impl GlobalDispatch<SankasiVibrancyManagerV1, ()> for S {
    fn bind(
        _state: &mut S,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<SankasiVibrancyManagerV1>,
        _: &(),
        data_init: &mut DataInit<'_, S>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<SankasiVibrancyManagerV1, ()> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        _m: &SankasiVibrancyManagerV1,
        request: manager::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, S>,
    ) {
        if let manager::Request::GetVibrancy { id, surface } = request {
            let v = data_init.init(id, Pending::default());
            state.vibrancy_mgmt.objects.push((v, surface));
        }
    }
}

impl Dispatch<SankasiVibrancyV1, Pending> for S {
    fn request(
        state: &mut S,
        _client: &Client,
        v: &SankasiVibrancyV1,
        request: vib::Request,
        data: &Pending,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, S>,
    ) {
        match request {
            vib::Request::Begin => data.0.lock().unwrap().clear(),
            vib::Request::Add { x, y, width, height, material } => {
                let mut p = data.0.lock().unwrap();
                if p.len() < MAX_REGIONS {
                    if let Some(r) = Region::sanitised(x, y, width, height, material) {
                        p.push(r);
                    }
                }
            }
            vib::Request::Commit => {
                let list = data.0.lock().unwrap().clone();
                if let Some((_, s)) = state.vibrancy_mgmt.objects.iter().find(|(x, _)| x == v) {
                    let s = s.clone();
                    state.vibrancy_mgmt.commits.push((s, list));
                    state.wayland_dirty = true;
                }
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut S,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        v: &SankasiVibrancyV1,
        _data: &Pending,
    ) {
        state.vibrancy_mgmt.objects.retain(|(x, _)| x != v);
    }
}

impl State {
    /// Applies what the apps committed to their windows. Called from the main loop with the window ids' surfaces.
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
                        if state.vibrancy.remove(&w).is_some() {
                            tracing::info!(window = w.0, "vibrancy: regions cleared");
                        }
                    } else if state.vibrancy.get(&w) != Some(&list) {
                        tracing::info!(window = w.0, regions = list.len(), "vibrancy: frosted regions set");
                        state.vibrancy.insert(w, list);
                    }
                    state.wayland_dirty = true;
                }
                _ => self.commits.push((s, list)), // the window is not there yet
            }
        }
        // a surface that is gone takes its commit with it
        self.commits.retain(|(s, _)| s.is_alive());
        state.vibrancy.retain(|w, _| state.windows.contains_key(w));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_app_says_is_bounded() {
        assert!(Region::sanitised(0, 0, 200, 600, 0).is_some());
        // BL3562: material 1 (popover/blur-behind) is accepted alongside material 0 (sidebar).
        assert!(Region::sanitised(0, 0, 200, 600, 1).is_some(), "BL3562: popover material must be accepted");
        assert!(Region::sanitised(0, 0, 0, 600, 0).is_none(), "no area");
        assert!(Region::sanitised(0, 0, -5, 600, 0).is_none(), "negative size");
        assert!(Region::sanitised(0, 0, 200, 600, 2).is_some(), "BL3909: chrome material accepted");
        assert!(Region::sanitised(0, 0, 200, 600, 3).is_none(), "unknown material 3");
        assert!(Region::sanitised(0, 0, 200, 600, 9).is_none(), "unknown material 9");
        assert!(Region::sanitised(1_000_000, 0, 200, 600, 0).is_none(), "absurd place");
        assert!(Region::sanitised(0, 0, 100_000, 600, 0).is_none(), "absurd size");
    }

    /// BL3562: a popover (blur-behind) region carries material 1 and is stored with its dimensions.
    #[test]
    fn bl3562_popover_region_carries_material_one() {
        let r = Region::sanitised(192, 108, 1536, 864, 1).expect("BL3562: popover region must be valid");
        assert_eq!(r.material, 1, "BL3562: material must be 1 (popover)");
        assert_eq!(r.x, 192);
        assert_eq!(r.y, 108);
        assert_eq!(r.width, 1536);
        assert_eq!(r.height, 864);
    }

    /// BL3909 / BL4141: material 2 is `material.chrome`: blur 38, saturation 1.05, tint alpha 0.62 dark / 0.70 light
    /// (design defect-hunt review), no highlight, and it is a different material from the sidebar and the popover.
    /// The CPU (windows::motion) and the GPU (gpu::mod) passes both take it from `SsdLook::vibrancy_material`.
    /// BL5033: re-anchored to the BL4916/BL5010 chrome material (blur 44, sat 1.7, tint 0.32 dark / 0.38 light; was the BL4201 0.52/0.70 row)
    #[test]
    fn bl3909_material_two_is_the_chrome_material_for_every_pass() {
        use crate::shell::SsdLook;
        let platform = crate::theme::Theme::default();
        for (dark, alpha, blur_want, sat_want) in [(true, 0.32f32, 44u32, 1.7f32), (false, 0.38, 48, 1.45f32)] {
            let look = SsdLook::for_windows(&platform, dark);
            let (blur, sat, tint, a, hi, _lift, _adapt) = look.vibrancy_material(2);
            assert_eq!(blur, blur_want, "blur (BL4916 token, dark 44 / light 48)");
            assert!((sat - sat_want).abs() < 1e-6, "saturation (BL4201 token, dark 1.18 / light 1.05)");
            assert!((a - alpha).abs() < 1e-6, "tint alpha {a} for dark={dark} (BL4141)");
            assert_eq!(hi, 0.0, "no highlight");
            assert_eq!(tint, look.chrome_tint, "the title_bar tint");
            assert_ne!(look.vibrancy_material(2).0, look.vibrancy_material(1).0, "not the popover's blur");
            assert_ne!(look.vibrancy_material(2).0, look.vibrancy_material(0).0, "not the sidebar's blur");
        }
    }

    /// The toolkit's copy of the protocol is the compositor's.
    #[test]
    fn the_toolkit_has_the_same_protocol_file() {
        let a = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/protocols/sankasi-vibrancy-v1.xml")).unwrap();
        let b = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/sankasi-toolkit/protocols/sankasi-vibrancy-v1.xml")).unwrap();
        assert_eq!(a, b);
    }
}
