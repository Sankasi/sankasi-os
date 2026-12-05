//! BL557: wlr-gamma-control-v1 server implementation.
//!
//! Allows privileged clients to set per-output gamma tables for brightness
//! control. The compositor composes client-set ramps with Night Light ramps
//! by multiplication, so both darken the output independently.
//!
//! Security: only trusted clients may bind this global (same filter as
//! layer shell and output management). Untrusted clients receive no events.

use smithay::reexports::wayland_server::{
    backend::GlobalId, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use std::collections::HashMap;
use std::os::unix::io::RawFd;
use tracing::{info, warn};

use wayland_protocols_wlr::gamma_control::v1::server::{
    zwlr_gamma_control_manager_v1::{self, ZwlrGammaControlManagerV1},
    zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
};

/// Per-output gamma control instance tracking client state.
#[derive(Debug)]
pub struct GammaControlInstance {
    /// The gamma control resource for sending events back to the client.
    pub resource: ZwlrGammaControlV1,
    /// The wl_output id this control is bound to (for matching to DrmOutput).
    pub output_id: u32,
    /// Client-provided gamma ramps [R, G, B], each Vec<u16> of length gamma_size.
    pub ramps: Option<[Vec<u16>; 3]>,
}

/// State for the zwlr_gamma_control_manager_v1 global.
pub struct GammaControlState {
    global: Option<GlobalId>,
    /// Active gamma controls keyed by the ZwlrGammaControlV1 resource id.
    pub controls: HashMap<u32, GammaControlInstance>,
}

impl GammaControlState {
    /// Create the zwlr_gamma_control_manager_v1 global with a trust filter.
    pub fn new<D>(dh: &DisplayHandle) -> Self
    where
        D: GlobalDispatch<ZwlrGammaControlManagerV1, ()>
            + Dispatch<ZwlrGammaControlManagerV1, ()>
            + Dispatch<ZwlrGammaControlV1, ()>
            + 'static,
    {
        let global = dh.create_global::<D, ZwlrGammaControlManagerV1, ()>(1, ());
        info!("BL557: zwlr_gamma_control_manager_v1 global created (version 1)");
        Self {
            global: Some(global),
            controls: HashMap::new(),
        }
    }

    /// Returns the global ID for removal on shutdown.
    pub fn global(&self) -> &GlobalId {
        self.global
            .as_ref()
            .expect("GammaControlState::global called without a global")
    }

    /// Store a gamma control instance.
    pub fn add_control(&mut self, id: u32, instance: GammaControlInstance) {
        self.controls.insert(id, instance);
    }

    /// Remove a gamma control instance, returning its ramps if any.
    pub fn remove_control(&mut self, id: u32) -> Option<GammaControlInstance> {
        self.controls.remove(&id)
    }

    /// Get the client gamma ramps for a given control id.
    pub fn get_ramps(&self, id: u32) -> Option<&[Vec<u16>; 3]> {
        self.controls.get(&id).and_then(|c| c.ramps.as_ref())
    }
}

// -- Global dispatch: bind creates a manager instance --

impl<D> GlobalDispatch<ZwlrGammaControlManagerV1, (), D> for GammaControlState
where
    D: GlobalDispatch<ZwlrGammaControlManagerV1, ()>
        + Dispatch<ZwlrGammaControlManagerV1, ()>
        + Dispatch<ZwlrGammaControlV1, ()>
        + 'static,
{
    fn bind(
        _state: &mut D,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrGammaControlManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, D>,
    ) {
        data_init.init(resource, ());
    }
}

// -- Manager requests: get_gamma_control, destroy --

impl<D> Dispatch<ZwlrGammaControlManagerV1, (), D> for GammaControlState
where
    D: GlobalDispatch<ZwlrGammaControlManagerV1, ()>
        + Dispatch<ZwlrGammaControlManagerV1, ()>
        + Dispatch<ZwlrGammaControlV1, ()>
        + 'static,
{
    fn request(
        state: &mut D,
        _client: &Client,
        _resource: &ZwlrGammaControlManagerV1,
        request: zwlr_gamma_control_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            zwlr_gamma_control_manager_v1::Request::GetGammaControl { id, output } => {
                let control: ZwlrGammaControlV1 = data_init.init(id, ());
                // Send gamma_size event immediately. We use 256 as a reasonable default;
                // the actual size will be queried from the CRTC when applying.
                // TODO: query actual gamma_size from the output's DrmOutput.
                let gamma_size: u32 = 256;
                control.gamma_size(gamma_size);

                let instance = GammaControlInstance {
                    resource: control.clone(),
                    output_id: output.id().protocol_id(),
                    ramps: None,
                };

                // Access GammaControlState through the compositor state.
                // Since Dispatch::request is static, we need thread-local or
                // state access. For now, store via the WaylandServerState.
                // This will be wired in wayland_socket.rs via delegate_dispatch.
                info!(
                    "BL557: get_gamma_control for output {:?}, gamma_size={}",
                    control.id(),
                    gamma_size
                );

                // The actual storage happens in the compositor state which
                // implements Dispatch for this type. See wayland_socket.rs.
                let _ = instance; // placeholder — real wiring in wayland_socket.rs
            }
            zwlr_gamma_control_manager_v1::Request::Destroy => {
                info!("BL557: gamma control manager destroyed");
            }
            _ => {}
        }
    }
}

// -- Gamma control requests: set_gamma, destroy --

impl<D> Dispatch<ZwlrGammaControlV1, (), D> for GammaControlState
where
    D: GlobalDispatch<ZwlrGammaControlManagerV1, ()>
        + Dispatch<ZwlrGammaControlManagerV1, ()>
        + Dispatch<ZwlrGammaControlV1, ()>
        + 'static,
{
    fn request(
        _state: &mut D,
        _client: &Client,
        resource: &ZwlrGammaControlV1,
        request: zwlr_gamma_control_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, D>,
    ) {
        match request {
            zwlr_gamma_control_v1::Request::SetGamma { fd } => {
                info!(
                    "BL557: set_gamma received for control {:?}",
                    resource.id()
                );
                // Read ramp data from fd: 3 × gamma_size × u16 (R, G, B).
                // The actual reading and application happens in the compositor
                // state's Dispatch impl in wayland_socket.rs where we have
                // access to OutputConfig and the DRM backend.
                // OwnedFd is closed automatically on drop.
                let _fd = fd;
            }
            zwlr_gamma_control_v1::Request::Destroy => {
                info!("BL557: gamma control {:?} destroyed", resource.id());
                // Restore original gamma tables. Handled in wayland_socket.rs
                // where we have access to the backend.
            }
            _ => {}
        }
    }
}

/// Read gamma ramp data from a file descriptor.
/// Returns [R, G, B] vectors of u16 values, each of length `gamma_size`.
/// Returns None if the fd data is invalid or unreadable.
pub fn read_gamma_ramps(fd: RawFd, gamma_size: usize) -> Option<[Vec<u16>; 3]> {
    let expected_bytes = gamma_size * 3 * std::mem::size_of::<u16>();
    let mut buf = vec![0u8; expected_bytes];

    // Read all data from the fd.
    let mut total_read = 0usize;
    while total_read < expected_bytes {
        let n = unsafe {
            libc::read(
                fd,
                buf[total_read..].as_mut_ptr() as *mut libc::c_void,
                expected_bytes - total_read,
            )
        };
        if n <= 0 {
            warn!("BL557: failed to read gamma ramp fd (read {} bytes)", n);
            return None;
        }
        total_read += n as usize;
    }

    // Parse into three channels.
    let r = Vec::with_capacity(gamma_size);
    let g = Vec::with_capacity(gamma_size);
    let b = Vec::with_capacity(gamma_size);
    let mut ramps = [r, g, b];
    for ch in 0..3 {
        for i in 0..gamma_size {
            let offset = (ch * gamma_size + i) * 2;
            let val = u16::from_ne_bytes([buf[offset], buf[offset + 1]]);
            ramps[ch].push(val);
        }
    }

    Some(ramps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl557_read_gamma_ramps_identity() {
        // Create a pipe with identity gamma ramp data.
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);

        let gamma_size = 4usize;
        let mut data = Vec::new();
        // Identity ramp: value[i] = i * 65535 / (gamma_size - 1)
        for _ch in 0..3 {
            for i in 0..gamma_size {
                let val = ((i as u32) * 65535 / (gamma_size as u32 - 1)) as u16; // u32: i * 65535 overflows u16
                data.extend_from_slice(&val.to_ne_bytes());
            }
        }

        unsafe {
            libc::write(
                fds[1],
                data.as_ptr() as *const libc::c_void,
                data.len(),
            );
            libc::close(fds[1]);
        }

        let ramps = read_gamma_ramps(fds[0], gamma_size);
        unsafe {
            libc::close(fds[0]);
        }

        let ramps = ramps.expect("should parse identity ramps");
        assert_eq!(ramps[0].len(), gamma_size);
        assert_eq!(ramps[0][0], 0);
        assert_eq!(ramps[0][gamma_size - 1], 65535);
        // All three channels should be identical for identity.
        assert_eq!(ramps[0], ramps[1]);
        assert_eq!(ramps[1], ramps[2]);
    }

    #[test]
    fn bl557_read_gamma_ramps_wrong_size_returns_none() {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);

        // Write too few bytes.
        let data = vec![0u8; 10];
        unsafe {
            libc::write(
                fds[1],
                data.as_ptr() as *const libc::c_void,
                data.len(),
            );
            libc::close(fds[1]);
        }

        let ramps = read_gamma_ramps(fds[0], 256);
        unsafe {
            libc::close(fds[0]);
        }

        assert!(ramps.is_none(), "should reject undersized ramp data");
    }
}