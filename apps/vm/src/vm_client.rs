//! BL5272: D-Bus client for the BL5271 `org.sankasi.VirtualMachines` API.
//!
//! Today this is a stub that returns an empty VM list; when BL5271 lands the
//! real D-Bus calls replace the stub bodies. The types and function signatures
//! define the contract the UI programs against.

use serde::{Deserialize, Serialize};

/// A virtual machine as reported by the BL5271 backend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmInfo {
    /// Unique VM identifier (UUID).
    pub id: String,
    /// User-visible name.
    pub name: String,
    /// Guest OS label (e.g. "Windows 11 Pro").
    pub os: String,
    /// Current runtime state.
    pub state: VmState,
    /// Allocated vCPUs.
    pub cpus: u32,
    /// Allocated RAM in MiB.
    pub ram_mib: u32,
    /// Whether Coherence mode is active.
    pub coherence: bool,
}

/// Runtime state of a VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VmState {
    Stopped,
    Running,
    Paused,
    Saving,
    Error,
}

impl VmState {
    /// Human-readable label for the status line.
    pub fn label(self) -> &'static str {
        match self {
            VmState::Stopped => "stopped",
            VmState::Running => "running",
            VmState::Paused => "paused",
            VmState::Saving => "saving…",
            VmState::Error => "error",
        }
    }
}

/// List all VMs known to the BL5271 backend.
///
/// Stub: returns an empty vec until the D-Bus service exists.
pub fn list_vms() -> Vec<VmInfo> {
    // BL5271 TODO: call org.sankasi.VirtualMachines.List over D-Bus.
    Vec::new()
}

/// Start the VM with the given `id`.
pub fn start_vm(_id: &str) -> Result<(), String> {
    // BL5271 TODO: call org.sankasi.VirtualMachines.Start.
    Err("BL5271 backend not yet available".into())
}

/// Stop the VM with the given `id`.
pub fn stop_vm(_id: &str) -> Result<(), String> {
    // BL5271 TODO: call org.sankasi.VirtualMachines.Stop.
    Err("BL5271 backend not yet available".into())
}

/// Pause the VM with the given `id`.
pub fn pause_vm(_id: &str) -> Result<(), String> {
    // BL5271 TODO: call org.sankasi.VirtualMachines.Pause.
    Err("BL5271 backend not yet available".into())
}

/// Create a new VM with the given configuration. Returns the new VM's id.
pub fn create_vm(_cfg: &CreateVmConfig) -> Result<String, String> {
    // BL5271 TODO: call org.sankasi.VirtualMachines.Create.
    Err("BL5271 backend not yet available".into())
}

/// Configuration for creating a new VM (wizard output).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateVmConfig {
    pub name: String,
    pub os: String,
    pub cpus: u32,
    pub ram_mib: u32,
    pub disk_gib: u32,
    /// Path to Windows ISO (empty = download).
    pub iso_path: String,
    /// Local account username for unattended install.
    pub local_user: String,
    /// Whether to attach virtio-win driver ISO automatically.
    pub virtio_drivers: bool,
    /// Whether to install SPICE guest tools automatically.
    pub spice_guest_tools: bool,
}