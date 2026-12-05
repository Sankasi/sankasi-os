//! BL523: output power is independent of whether a head participates in layout.
#![cfg(feature = "wayland")]
use crate::wayland_socket::server::WaylandServerState;
use smithay::{
    output::Output,
    reexports::wayland_server::{
        backend::GlobalId, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New,
        Resource, WEnum,
    },
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use wayland_protocols_wlr::output_power_management::v1::server::{
    zwlr_output_power_manager_v1::{self, ZwlrOutputPowerManagerV1},
    zwlr_output_power_v1::{self, Mode, ZwlrOutputPowerV1},
};
#[derive(Clone)]
pub struct PowerOutput(pub String);
pub struct PowerRequest {
    pub name: String,
    pub on: bool,
    pub resource: ZwlrOutputPowerV1,
}
pub struct OutputPowerState {
    _global: GlobalId,
    modes: HashMap<String, bool>,
    pub output_names: HashMap<String, String>,
    controls: Vec<(String, ZwlrOutputPowerV1)>,
    pub pending: Vec<PowerRequest>,
}
impl OutputPowerState {
    pub fn new(dh: &DisplayHandle, filter: Arc<AtomicBool>) -> Self {
        Self {
            _global: dh.create_global::<WaylandServerState, ZwlrOutputPowerManagerV1, _>(1, filter),
            modes: HashMap::new(),
            output_names: HashMap::new(),
            controls: Vec::new(),
            pending: Vec::new(),
        }
    }
    pub fn apply_requests(
        &mut self,
        state: &mut crate::state::CompositorState,
        mut write: impl FnMut(&str, bool) -> bool,
    ) {
        for request in std::mem::take(&mut self.pending) {
            if !self.controls.iter().any(|(_, r)| r == &request.resource) {
                continue;
            }
            if crate::session::power_mgr::set_output_power(
                state,
                Some(&request.name),
                request.on,
                &mut write,
            ) == 0
            {
                request.resource.failed();
                self.controls.retain(|(_, r)| r != &request.resource);
            }
        }
        self.sync(state);
    }
    pub fn sync(&mut self, state: &crate::state::CompositorState) {
        let next: HashMap<_, _> = state
            .outputs
            .iter()
            .filter(|o| o.active)
            .map(|o| {
                let name = if o.config.name.is_empty() {
                    "HEADLESS-1".into()
                } else {
                    o.config.name.clone()
                };
                let on = state.output_power.get(&name).copied().unwrap_or(true);
                (name, on)
            })
            .collect();
        self.controls.retain(|(name, resource)| {
            if !resource.is_alive() {
                return false;
            }
            let Some(&on) = next.get(name) else {
                resource.failed();
                return false;
            };
            if self.modes.get(name) != Some(&on) {
                resource.mode(if on { Mode::On } else { Mode::Off });
            }
            true
        });
        self.modes = next;
    }
}
impl GlobalDispatch<ZwlrOutputPowerManagerV1, Arc<AtomicBool>> for WaylandServerState {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        client: &Client,
        new: New<ZwlrOutputPowerManagerV1>,
        _: &Arc<AtomicBool>,
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(new, ());
        if !crate::wayland_socket::output_management_client_allowed(
            client,
            !state.shell_filter_on.load(Ordering::SeqCst),
        ) {
            manager.post_error(0u32, "output power management is not permitted");
        }
    }
    fn can_view(client: Client, filter: &Arc<AtomicBool>) -> bool {
        crate::wayland_socket::output_management_client_allowed(
            &client,
            !filter.load(Ordering::SeqCst),
        )
    }
}
impl Dispatch<ZwlrOutputPowerManagerV1, ()> for WaylandServerState {
    fn request(
        state: &mut Self,
        client: &Client,
        _: &ZwlrOutputPowerManagerV1,
        request: zwlr_output_power_manager_v1::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_output_power_manager_v1::Request::GetOutputPower { id, output } = request {
            let advertised = Output::from_resource(&output)
                .map(|o| o.name())
                .unwrap_or_default();
            let name = state
                .output_power_state
                .output_names
                .get(&advertised)
                .cloned()
                .unwrap_or_default();
            let power = init.init(id, PowerOutput(name.clone()));
            if !crate::wayland_socket::output_management_client_allowed(
                client,
                !state.shell_filter_on.load(Ordering::SeqCst),
            ) {
                power.failed();
                return;
            }
            let Some(&on) = state.output_power_state.modes.get(&name) else {
                power.failed();
                return;
            };
            power.mode(if on { Mode::On } else { Mode::Off });
            state.output_power_state.controls.push((name, power));
        }
    }
}
impl Dispatch<ZwlrOutputPowerV1, PowerOutput> for WaylandServerState {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &ZwlrOutputPowerV1,
        request: zwlr_output_power_v1::Request,
        data: &PowerOutput,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_output_power_v1::Request::SetMode { mode } = request {
            if !crate::wayland_socket::output_management_client_allowed(
                client,
                !state.shell_filter_on.load(Ordering::SeqCst),
            ) {
                resource.failed();
                return;
            }
            let on = match mode {
                WEnum::Value(Mode::On) => true,
                WEnum::Value(Mode::Off) => false,
                _ => {
                    resource.post_error(
                        zwlr_output_power_v1::Error::InvalidMode,
                        "invalid output power mode",
                    );
                    return;
                }
            };
            if !state
                .output_power_state
                .controls
                .iter()
                .any(|(name, r)| name == &data.0 && r == resource)
            {
                return;
            }
            state.output_power_state.pending.push(PowerRequest {
                name: data.0.clone(),
                on,
                resource: resource.clone(),
            });
        }
    }
}
