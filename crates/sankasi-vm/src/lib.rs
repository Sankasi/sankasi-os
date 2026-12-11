//! BL5271: Windows VM backend — QEMU/KVM with UEFI (OVMF), software TPM
//! (swtpm), Secure Boot for Windows 11, virtio disk/net/gpu, virtio-win
//! driver ISO auto-attach, qcow2 disks with snapshots, exposed over the
//! org.sankasi.VirtualMachines D-Bus API.

pub mod backend;
pub mod coherence;
pub mod dbus;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Unique identifier for a virtual machine.
pub type VmId = String;

/// Current state of a virtual machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VmState {
    /// Not running; disk image exists on disk.
    #[default]
    Stopped,
    /// Running normally.
    Running,
    /// Execution paused (vCPUs frozen, memory retained).
    Paused,
    /// State saved to disk (hibernated); can be resumed.
    Saved,
}

impl std::fmt::Display for VmState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VmState::Stopped => write!(f, "stopped"),
            VmState::Running => write!(f, "running"),
            VmState::Paused => write!(f, "paused"),
            VmState::Saved => write!(f, "saved"),
        }
    }
}

impl VmState {
    /// Parse a state string from D-Bus or config.
    pub fn from_str(s: &str) -> Self {
        match s {
            "running" => VmState::Running,
            "paused" => VmState::Paused,
            "saved" => VmState::Saved,
            _ => VmState::Stopped,
        }
    }
}

/// Configuration for a virtual machine.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VmConfig {
    /// Human-readable name.
    pub name: String,
    /// Number of vCPUs.
    pub vcpus: u32,
    /// RAM in MiB.
    pub ram_mib: u32,
    /// Path to the primary qcow2 disk image.
    pub disk_path: PathBuf,
    /// Disk size in GiB (for creation).
    pub disk_size_gib: u32,
    /// Path to the Windows installation ISO (optional).
    pub install_iso: Option<PathBuf>,
    /// Path to the virtio-win driver ISO (auto-detected if None).
    pub virtio_iso: Option<PathBuf>,
    /// Whether to enable UEFI Secure Boot.
    pub secure_boot: bool,
    /// Whether to attach a software TPM (required for Windows 11).
    pub tpm: bool,
    /// Network mode: "user" (SLIRP) or "bridge".
    pub network_mode: String,
    // ── BL5274: Integration channels ────────────────────────────────────
    /// Shared host folders exposed to the guest via virtiofs. Each entry is
    /// `(host_path, mount_tag)` where `mount_tag` is the tag the guest uses
    /// to mount the share (e.g. `"home"` → `mount -t virtiofs home /mnt/home`).
    #[serde(default)]
    pub shared_folders: Vec<(PathBuf, String)>,
    /// Enable SPICE agent channel for shared clipboard (text + images) and
    /// drag-and-drop file transfer between host and guest.
    #[serde(default = "default_true")]
    pub clipboard: bool,
    /// USB device pass-through: list of `vendor_id:product_id` strings
    /// (e.g. `"0x046d:0xc534"`) to attach exclusively to this VM.
    #[serde(default)]
    pub usb_passthrough: Vec<String>,
    /// Enable audio output via virtio-snd (ALSA/PulseAudio backend).
    #[serde(default = "default_true")]
    pub audio: bool,
    /// Enable dynamic resolution / HiDPI via virtio-gpu EDID and SPICE
    /// resize channel so the guest adapts to window size changes.
    #[serde(default = "default_true")]
    pub dynamic_resolution: bool,
}

fn default_true() -> bool { true }

impl Default for VmConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            vcpus: 4,
            ram_mib: 8192,
            disk_path: PathBuf::new(),
            disk_size_gib: 64,
            install_iso: None,
            virtio_iso: None,
            secure_boot: true,
            tpm: true,
            network_mode: "user".to_string(),
            // BL5274: integration channels default to enabled (except shared
            // folders and USB passthrough which require explicit configuration).
            shared_folders: Vec::new(),
            clipboard: true,
            usb_passthrough: Vec::new(),
            audio: true,
            dynamic_resolution: true,
        }
    }
}

/// Runtime information about a virtual machine.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VmInfo {
    /// Unique identifier.
    pub id: VmId,
    /// Current configuration.
    pub config: VmConfig,
    /// Current state.
    pub state: VmState,
    /// PID of the QEMU process (if running).
    pub pid: Option<u32>,
}

/// Errors from VM operations.
#[derive(Debug, thiserror::Error)]
pub enum VmError {
    #[error("KVM not available: {0}")]
    KvmNotAvailable(String),
    #[error("VM not found: {0}")]
    NotFound(String),
    #[error("VM already running: {0}")]
    AlreadyRunning(String),
    #[error("VM not running: {0}")]
    NotRunning(String),
    #[error("QEMU error: {0}")]
    Qemu(String),
    #[error("disk error: {0}")]
    Disk(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

/// Result type for VM operations.
pub type VmResult<T> = Result<T, VmError>;

/// Display mode for a VM: full-window or Coherence (individual app windows).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayMode {
    /// Full desktop in a single window.
    #[default]
    FullWindow,
    /// Coherence mode: each Windows app runs as its own Sankasi toplevel
    /// via RDP RemoteApp (FreeRDP RAIL), with Sankasi chrome, Alt+Tab,
    /// and dock integration.
    Coherence,
}

impl std::fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DisplayMode::FullWindow => write!(f, "full-window"),
            DisplayMode::Coherence => write!(f, "coherence"),
        }
    }
}

impl DisplayMode {
    pub fn from_str(s: &str) -> Self {
        match s {
            "coherence" => DisplayMode::Coherence,
            _ => DisplayMode::FullWindow,
        }
    }
}

/// A Windows application discovered from the guest Start menu, available
/// for launch in Coherence mode.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteAppInfo {
    /// Display name (e.g. "Notepad").
    pub name: String,
    /// Executable path inside the guest (e.g. "C:\\Windows\\notepad.exe").
    pub exe_path: String,
    /// Icon data as PNG bytes (extracted from the guest).
    pub icon_png: Vec<u8>,
    /// Whether this app is currently running in Coherence mode.
    pub running: bool,
}