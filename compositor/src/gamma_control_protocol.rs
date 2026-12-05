//! BL557: wlr-gamma-control-unstable-v1 protocol server implementation.
//!
//! This protocol allows privileged clients (e.g. Settings > Display) to set
//! per-output gamma/brightness ramps. The compositor advertises the
//! zwlr_gamma_control_manager_v1 global; clients call get_gamma_control for
//! a specific wl_output, receive the gamma_size event, then mmap a file
//! descriptor containing three contiguous R/G/B ramps of 16-bit entries
//! and pass it via set_gamma.
//!
//! Only one gamma control may be active per output at a time. When the
//! control object is destroyed (or the client disconnects), the compositor
//! restores the previous gamma state (night light + brightness from
//! DisplayAdjust). A second client requesting the same output receives a
//! failed event immediately.
//!
//! Security: this is a privileged protocol. The compositor should only
//! advertise the global to trusted clients (e.g. via a socket policy or
//! seat-based trust check). Untrusted binds are rejected silently.

#![cfg(feature = "wayland")]

use std::collections::HashMap;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use wayland_protocols_wlr::gamma_control::v1::server::{
    zwlr_gamma_control_manager_v1::{self, ZwlrGammaControlManagerV1},
    zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
};
use wayland_server::backend::{GlobalId, ObjectId};
use wayland_server::protocol::wl_output::WlOutput;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use crate::output::OutputId;

/// Per-output gamma ramp state submitted by a client.
#[derive(Debug, Clone)]
pub struct GammaRamp {
    /// Red channel ramp (one u16 entry per gamma_size step).
    pub red: Vec<u16>,
    /// Green channel ramp.
    pub green: Vec<u16>,
    /// Blue channel ramp.
    pub blue: Vec<u16>,
}

impl GammaRamp {
    /// Read three contiguous ramps of `size` u16 values from an fd.
    /// Returns None if the fd is too small or unreadable.
    pub fn from_fd(fd: &OwnedFd, size: usize) -> Option<Self> {
        let expected_bytes = size * 3 * std::mem::size_of::<u16>();
        // Safety: we only read; the fd lifetime is managed by OwnedFd.
        unsafe {
            let ptr = libc::mmap(
                std::ptr::null_mut(),
                expected_bytes,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                fd.as_raw_fd(),
                0,
            );
            if ptr == libc::MAP_FAILED {
                return None;
            }
            let slice = std::slice::from_raw_parts(ptr as *const u16, size * 3);
            let red = slice[..size].to_vec();
            let green = slice[size..size * 2].to_vec();
            let blue = slice[size * 2..size * 3].to_vec();
            libc::munmap(ptr, expected_bytes);
            Some(GammaRamp { red, green, blue })
        }
    }
}

/// State for a single active gamma control bound to an output.
#[derive(Debug)]
pub struct ActiveGammaControl {
    /// The output this control targets.
    pub output_id: OutputId,
    /// The gamma control resource ID (for sending failed events on conflict).
    pub resource_id: ObjectId,
    /// The most recently submitted ramp, if any.
    pub ramp: Option<GammaRamp>,
}

/// Server-side state for wlr-gamma-control-unstable-v1.
///
/// This is a standalone state container that the compositor owns. It tracks
/// which outputs have active gamma controls and stores the submitted ramps.
/// The compositor's backend layer reads `ramp_for_output()` each frame to
/// apply client-submitted ramps instead of the default DisplayAdjust ramps.
#[derive(Debug, Default)]
pub struct GammaControlState {
    /// Active gamma controls keyed by the gamma control resource ID.
    pub controls: HashMap<ObjectId, ActiveGammaControl>,
    /// Map from output ID to the gamma control resource that currently owns it.
    pub output_owners: HashMap<OutputId, ObjectId>,
    /// Global ID for the manager global, if advertised.
    pub global_id: Option<GlobalId>,
    /// Default gamma size reported to clients (typically 256 from DRM CRTC).
    pub default_gamma_size: u32,
}

impl GammaControlState {
    pub fn new() -> Self {
        Self {
            default_gamma_size: 256,
            ..Default::default()
        }
    }

    /// Set the gamma size reported to clients (from DRM CRTC gamma_size).
    pub fn set_gamma_size(&mut self, size: u32) {
        self.default_gamma_size = size.max(2);
    }

    /// Register a new gamma control for the given output.
    /// Returns Err(reason) if another client already owns this output.
    pub fn register(
        &mut self,
        control_id: ObjectId,
        output_id: OutputId,
    ) -> Result<(), &'static str> {
        if let Some(existing) = self.output_owners.get(&output_id) {
            if *existing != control_id {
                return Err("another client already has exclusive gamma control");
            }
        }
        self.controls.insert(
            control_id.clone(),
            ActiveGammaControl {
                output_id: output_id.clone(),
                resource_id: control_id.clone(),
                ramp: None,
            },
        );
        self.output_owners.insert(output_id, control_id);
        Ok(())
    }

    /// Apply a gamma ramp from a file descriptor to an existing control.
    /// Returns the parsed ramp on success, or an error string.
    pub fn apply_ramp(
        &mut self,
        control_id: &ObjectId,
        fd: OwnedFd,
        gamma_size: usize,
    ) -> Result<GammaRamp, &'static str> {
        let ramp =
            GammaRamp::from_fd(&fd, gamma_size).ok_or("failed to mmap gamma ramp fd")?;
        if let Some(ctrl) = self.controls.get_mut(control_id) {
            ctrl.ramp = Some(ramp.clone());
            Ok(ramp)
        } else {
            Err("unknown gamma control")
        }
    }

    /// Remove a gamma control and release ownership of its output.
    /// Returns the output ID so the caller can restore default gamma.
    pub fn remove(&mut self, control_id: &ObjectId) -> Option<OutputId> {
        if let Some(ctrl) = self.controls.remove(control_id) {
            self.output_owners.remove(&ctrl.output_id);
            Some(ctrl.output_id)
        } else {
            None
        }
    }

    /// Get the current ramp for an output, if a client has set one.
    pub fn ramp_for_output(&self, output_id: &OutputId) -> Option<&GammaRamp> {
        self.output_owners
            .get(output_id)
            .and_then(|id| self.controls.get(id))
            .and_then(|ctrl| ctrl.ramp.as_ref())
    }

    /// Check whether an output has an active client gamma control.
    pub fn has_client_control(&self, output_id: &OutputId) -> bool {
        self.output_owners.contains_key(output_id)
    }
}

// ---------------------------------------------------------------------------
// Wayland Dispatch implementations
// ---------------------------------------------------------------------------

/// User data attached to each ZwlrGammaControlManagerV1 resource.
#[derive(Debug, Clone)]
pub struct GammaControlManagerUserData {
    pub state: std::sync::Arc<std::sync::Mutex<GammaControlState>>,
}

/// User data attached to each ZwlrGammaControlV1 resource.
#[derive(Debug, Clone)]
pub struct GammaControlUserData {
    pub output_id: OutputId,
    pub state: std::sync::Arc<std::sync::Mutex<GammaControlState>>,
}

// Note: Dispatch and GlobalDispatch impls for CompositorState are intentionally
// not provided here. The compositor's main event loop wires these up in
// state.rs where CompositorState is defined, using the public types above.
// This keeps the protocol module self-contained and testable without pulling
// in the full compositor state graph.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl557_register_and_remove_gamma_control() {
        let mut gs = GammaControlState::new();
        let oid = ObjectId::null();
        let out = OutputId("HDMI-A-1".into());

        assert!(gs.register(oid.clone(), out.clone()).is_ok());
        assert_eq!(gs.output_owners.get(&out), Some(&oid));

        let removed = gs.remove(&oid);
        assert_eq!(removed, Some(out.clone()));
        assert!(gs.output_owners.get(&out).is_none());
        assert!(gs.controls.get(&oid).is_none());
    }

    #[test]
    fn bl557_second_client_gets_conflict() {
        let mut gs = GammaControlState::new();
        let oid1 = ObjectId::null();
        let oid2 = ObjectId::null();
        let out = OutputId("DP-1".into());

        assert!(gs.register(oid1.clone(), out.clone()).is_ok());
        assert!(gs.register(oid2, out).is_err());
    }

    #[test]
    fn bl557_ramp_for_output_returns_set_ramp() {
        let mut gs = GammaControlState::new();
        let oid = ObjectId::null();
        let out = OutputId("eDP-1".into());
        gs.register(oid.clone(), out.clone()).unwrap();

        assert!(gs.ramp_for_output(&out).is_none());

        let ramp = GammaRamp {
            red: vec![0; 256],
            green: vec![32768; 256],
            blue: vec![65535; 256],
        };
        gs.controls.get_mut(&oid).unwrap().ramp = Some(ramp.clone());

        let stored = gs.ramp_for_output(&out).unwrap();
        assert_eq!(stored.red.len(), 256);
        assert_eq!(stored.blue[0], 65535);
    }

    #[test]
    fn bl557_has_client_control_tracks_ownership() {
        let mut gs = GammaControlState::new();
        let oid = ObjectId::null();
        let out = OutputId("DP-2".into());

        assert!(!gs.has_client_control(&out));
        gs.register(oid.clone(), out.clone()).unwrap();
        assert!(gs.has_client_control(&out));
        gs.remove(&oid);
        assert!(!gs.has_client_control(&out));
    }

    #[test]
    fn bl557_default_gamma_size_is_256() {
        let gs = GammaControlState::new();
        assert_eq!(gs.default_gamma_size, 256);
    }

    #[test]
    fn bl557_set_gamma_size_clamps_minimum() {
        let mut gs = GammaControlState::new();
        gs.set_gamma_size(0);
        assert_eq!(gs.default_gamma_size, 2);
        gs.set_gamma_size(512);
        assert_eq!(gs.default_gamma_size, 512);
    }
}