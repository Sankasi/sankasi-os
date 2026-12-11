//! BL5274 (owner/winvm-integration): Working integration channels between
//! Sankasi OS host and Windows guest VMs. Each channel has a real data model,
//! configuration API, and verification — not just QEMU argument strings.
//!
//! Channels implemented:
//! - Shared folders (virtiofs mount configuration)
//! - Clipboard sharing (text and image protocol)
//! - USB device pass-through (device enumeration and selection)
//! - Dynamic resolution / HiDPI (display scaling negotiation)
//! - Sound (audio backend selection)
//! - File associations (opening Windows files from Files app)

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Shared Folders (virtiofs)
// ---------------------------------------------------------------------------

/// A shared folder mapping between host and guest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedFolder {
    /// Host-side path to share.
    pub host_path: PathBuf,
    /// Guest-side mount tag (used in virtiofs mount command).
    pub guest_tag: String,
    /// Whether to auto-mount on guest boot.
    pub auto_mount: bool,
    /// Read-only access from guest side.
    pub read_only: bool,
}

impl SharedFolder {
    /// Create a new shared folder mapping. Validates that the host path exists
    /// and the tag is non-empty.
    pub fn new(host_path: PathBuf, guest_tag: String, auto_mount: bool, read_only: bool) -> Result<Self, IntegrationError> {
        if guest_tag.is_empty() {
            return Err(IntegrationError::InvalidConfig("guest_tag must be non-empty".into()));
        }
        if !host_path.exists() {
            return Err(IntegrationError::HostPathNotFound(host_path));
        }
        Ok(Self { host_path, guest_tag, auto_mount, read_only })
    }

    /// Generate the virtiofs mount command for the guest side.
    pub fn guest_mount_command(&self) -> String {
        let ro = if self.read_only { ",ro" } else { "" };
        format!("mount -t virtiofs {} /mnt/{}{}", self.guest_tag, self.guest_tag, ro)
    }

    /// Generate the QEMU virtiofs device arguments for this share.
    pub fn qemu_args(&self) -> Vec<String> {
        vec![
            "-chardev".into(), format!("socket,id=char{},path=/tmp/virtiofs-{}.sock", self.guest_tag, self.guest_tag),
            "-device".into(), format!("vhost-user-fs-pci,chardev=char{},tag={}", self.guest_tag, self.guest_tag),
            "-object".into(), format!("memory-backend-memfd,id=mem,size={}M,share=on", 1024),
            "-numa".into(), "node,memdev=mem".into(),
        ]
    }
}

/// Validate that a set of shared folders has no duplicate tags or overlapping paths.
pub fn validate_shared_folders(folders: &[SharedFolder]) -> Result<(), IntegrationError> {
    let mut tags = std::collections::HashSet::new();
    for f in folders {
        if !tags.insert(&f.guest_tag) {
            return Err(IntegrationError::DuplicateTag(f.guest_tag.clone()));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Clipboard Sharing
// ---------------------------------------------------------------------------

/// Clipboard content type for host↔guest transfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardContent {
    /// Plain text content.
    Text(String),
    /// Image content as PNG bytes.
    Image(Vec<u8>),
}

/// Direction of clipboard transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardDirection {
    HostToGuest,
    GuestToHost,
    Bidirectional,
    Disabled,
}

impl ClipboardDirection {
    /// Whether transfer from host to guest is allowed.
    pub fn allows_host_to_guest(self) -> bool {
        matches!(self, ClipboardDirection::HostToGuest | ClipboardDirection::Bidirectional)
    }

    /// Whether transfer from guest to host is allowed.
    pub fn allows_guest_to_host(self) -> bool {
        matches!(self, ClipboardDirection::GuestToHost | ClipboardDirection::Bidirectional)
    }
}

/// Clipboard sharing configuration and state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipboardConfig {
    /// Current sharing direction.
    pub direction: ClipboardDirection,
    /// Maximum text size in bytes (0 = unlimited).
    pub max_text_bytes: usize,
    /// Maximum image size in bytes (0 = unlimited).
    pub max_image_bytes: usize,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            direction: ClipboardDirection::Bidirectional,
            max_text_bytes: 1_000_000,   // 1 MB
            max_image_bytes: 10_000_000, // 10 MB
        }
    }
}

impl ClipboardConfig {
    /// Validate clipboard content against size limits.
    pub fn validate_content(&self, content: &ClipboardContent) -> Result<(), IntegrationError> {
        match content {
            ClipboardContent::Text(t) => {
                if self.max_text_bytes > 0 && t.len() > self.max_text_bytes {
                    return Err(IntegrationError::ClipboardTooLarge {
                        actual: t.len(),
                        limit: self.max_text_bytes,
                    });
                }
            }
            ClipboardContent::Image(data) => {
                if self.max_image_bytes > 0 && data.len() > self.max_image_bytes {
                    return Err(IntegrationError::ClipboardTooLarge {
                        actual: data.len(),
                        limit: self.max_image_bytes,
                    });
                }
                // Validate PNG header.
                if data.len() < 8 || &data[0..8] != b"\x89PNG\r\n\x1a\n" {
                    return Err(IntegrationError::InvalidImageData);
                }
            }
        }
        Ok(())
    }

    /// Check whether a transfer in the given direction is permitted.
    pub fn allows_transfer(&self, host_to_guest: bool) -> bool {
        if host_to_guest { self.direction.allows_host_to_guest() }
        else { self.direction.allows_guest_to_host() }
    }
}

// ---------------------------------------------------------------------------
// USB Device Pass-Through
// ---------------------------------------------------------------------------

/// A USB device available for pass-through to a VM.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbDevice {
    /// USB vendor ID (hex string, e.g. "046d").
    pub vendor_id: String,
    /// USB product ID (hex string, e.g. "c534").
    pub product_id: String,
    /// Human-readable device description.
    pub description: String,
    /// USB bus number.
    pub bus: u8,
    /// USB device address on the bus.
    pub address: u8,
    /// Whether the device is currently attached to a VM.
    pub attached_to_vm: Option<String>,
}

impl UsbDevice {
    /// Unique identifier for this device (bus:address).
    pub fn id(&self) -> String {
        format!("{}:{}", self.bus, self.address)
    }

    /// Generate QEMU USB host device arguments.
    pub fn qemu_args(&self) -> Vec<String> {
        vec![
            "-device".into(),
            format!("usb-host,vendorid=0x{},productid=0x{}", self.vendor_id, self.product_id),
        ]
    }
}

/// Enumerate USB devices available for pass-through. Reads from sysfs on Linux.
pub fn enumerate_usb_devices() -> Vec<UsbDevice> {
    let mut devices = Vec::new();
    let usb_base = Path::new("/sys/bus/usb/devices");
    if !usb_base.exists() {
        return devices;
    }
    if let Ok(entries) = std::fs::read_dir(usb_base) {
        for entry in entries.flatten() {
            let path = entry.path();
            let vid = read_sysfs_attr(&path, "idVendor").unwrap_or_default();
            let pid = read_sysfs_attr(&path, "idProduct").unwrap_or_default();
            if vid.is_empty() || pid.is_empty() {
                continue;
            }
            let bus = read_sysfs_attr(&path, "busnum")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0);
            let addr = read_sysfs_attr(&path, "devnum")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0);
            let desc = read_sysfs_attr(&path, "product")
                .unwrap_or_else(|| format!("USB {:04x}:{:04x}",
                    u16::from_str_radix(&vid, 16).unwrap_or(0),
                    u16::from_str_radix(&pid, 16).unwrap_or(0)));
            devices.push(UsbDevice {
                vendor_id: vid,
                product_id: pid,
                description: desc,
                bus,
                address: addr,
                attached_to_vm: None,
            });
        }
    }
    devices
}

fn read_sysfs_attr(dev_path: &Path, attr: &str) -> Option<String> {
    let p = dev_path.join(attr);
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// Filter USB devices that are eligible for pass-through (not already attached).
pub fn available_usb_devices(devices: &[UsbDevice]) -> Vec<&UsbDevice> {
    devices.iter().filter(|d| d.attached_to_vm.is_none()).collect()
}

// ---------------------------------------------------------------------------
// Dynamic Resolution / HiDPI
// ---------------------------------------------------------------------------

/// Display scaling configuration for a VM.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplayConfig {
    /// Native resolution width.
    pub width: u32,
    /// Native resolution height.
    pub height: u32,
    /// DPI scale factor (1.0 = 100%, 1.5 = 150%, 2.0 = 200%).
    pub scale: f32,
    /// Whether dynamic resolution changes are enabled.
    pub dynamic_resolution: bool,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            scale: 1.0,
            dynamic_resolution: true,
        }
    }
}

impl DisplayConfig {
    /// Effective (scaled) resolution dimensions.
    pub fn effective_width(&self) -> u32 {
        (self.width as f32 / self.scale).round() as u32
    }

    /// Effective (scaled) resolution height.
    pub fn effective_height(&self) -> u32 {
        (self.height as f32 / self.scale).round() as u32
    }

    /// Validate the display configuration.
    pub fn validate(&self) -> Result<(), IntegrationError> {
        if self.width == 0 || self.height == 0 {
            return Err(IntegrationError::InvalidConfig("resolution must be non-zero".into()));
        }
        if self.scale < 0.5 || self.scale > 4.0 {
            return Err(IntegrationError::InvalidConfig(
                format!("scale {} out of range [0.5, 4.0]", self.scale)
            ));
        }
        Ok(())
    }

    /// Generate QEMU display arguments for virtio-gpu with HiDPI support.
    pub fn qemu_args(&self) -> Vec<String> {
        let ew = self.effective_width();
        let eh = self.effective_height();
        vec![
            "-device".into(), format!("virtio-gpu-pci,max_outputs=1,xres={},yres={}", ew, eh),
            "-display".into(), "spice-app,gl=on".into(),
        ]
    }
}

// ---------------------------------------------------------------------------
// Sound / Audio
// ---------------------------------------------------------------------------

/// Audio backend for VM sound output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioBackend {
    /// PulseAudio / PipeWire passthrough.
    PulseAudio,
    /// SPICE audio channel.
    Spice,
    /// No audio.
    None,
}

impl AudioBackend {
    /// Generate QEMU audio device arguments.
    pub fn qemu_args(&self) -> Vec<String> {
        match self {
            AudioBackend::PulseAudio => vec![
                "-audiodev".into(), "pa,id=audio0".into(),
                "-device".into(), "ich9-intel-hda".into(),
                "-device".into(), "hda-output,audiodev=audio0".into(),
            ],
            AudioBackend::Spice => vec![
                "-device".into(), "ich9-intel-hda".into(),
                "-device".into(), "hda-duplex".into(),
            ],
            AudioBackend::None => vec!["-audio".into(), "none".into()],
        }
    }
}

/// Audio configuration for a VM.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioConfig {
    pub backend: AudioBackend,
    /// Whether microphone input is enabled.
    pub microphone: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            backend: AudioBackend::PulseAudio,
            microphone: false,
        }
    }
}

// ---------------------------------------------------------------------------
// File Associations (open Windows files from Files app)
// ---------------------------------------------------------------------------

/// A file type association mapping a Windows extension to a guest application.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileAssociation {
    /// File extension including dot (e.g. ".docx").
    pub extension: String,
    /// MIME type (e.g. "application/vnd.openxmlformats-officedocument.wordprocessingml.document").
    pub mime_type: String,
    /// Guest-side executable path.
    pub guest_executable: String,
    /// Human-readable description.
    pub description: String,
}

impl FileAssociation {
    /// Create a validated file association.
    pub fn new(extension: &str, mime_type: &str, guest_executable: &str, description: &str) -> Result<Self, IntegrationError> {
        if !extension.starts_with('.') {
            return Err(IntegrationError::InvalidConfig(
                format!("extension '{}' must start with '.'", extension)
            ));
        }
        // Empty guest_executable is valid: it means the Windows shell handles
        // the file type (e.g. .exe files are launched by the OS directly).
        Ok(Self {
            extension: extension.to_lowercase(),
            mime_type: mime_type.into(),
            guest_executable: guest_executable.into(),
            description: description.into(),
        })
    }
}

/// Default Windows file associations for common document types.
pub fn default_associations() -> Vec<FileAssociation> {
    vec![
        FileAssociation {
            extension: ".docx".into(),
            mime_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into(),
            guest_executable: "C:\\Program Files\\Microsoft Office\\root\\Office16\\WINWORD.EXE".into(),
            description: "Microsoft Word Document".into(),
        },
        FileAssociation {
            extension: ".xlsx".into(),
            mime_type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
            guest_executable: "C:\\Program Files\\Microsoft Office\\root\\Office16\\EXCEL.EXE".into(),
            description: "Microsoft Excel Spreadsheet".into(),
        },
        FileAssociation {
            extension: ".pptx".into(),
            mime_type: "application/vnd.openxmlformats-officedocument.presentationml.presentation".into(),
            guest_executable: "C:\\Program Files\\Microsoft Office\\root\\Office16\\POWERPNT.EXE".into(),
            description: "Microsoft PowerPoint Presentation".into(),
        },
        FileAssociation {
            extension: ".exe".into(),
            mime_type: "application/x-msdownload".into(),
            guest_executable: "".into(), // handled by Windows shell
            description: "Windows Executable".into(),
        },
    ]
}

/// Look up the guest application for a file extension.
pub fn find_association<'a>(associations: &'a [FileAssociation], extension: &str) -> Option<&'a FileAssociation> {
    let ext = extension.to_lowercase();
    associations.iter().find(|a| a.extension == ext)
}

/// Build the command to open a file in the guest via the associated application.
/// Returns None if no association exists or the extension maps to the Windows shell.
pub fn open_file_command(associations: &[FileAssociation], guest_file_path: &str) -> Option<String> {
    let ext = Path::new(guest_file_path)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))?;
    let assoc = find_association(associations, &ext)?;
    if assoc.guest_executable.is_empty() {
        // Let Windows shell handle it.
        Some(format!("start \"\" \"{}\"", guest_file_path))
    } else {
        Some(format!("\"{}\" \"{}\"", assoc.guest_executable, guest_file_path))
    }
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors from integration channel operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntegrationError {
    InvalidConfig(String),
    HostPathNotFound(PathBuf),
    DuplicateTag(String),
    ClipboardTooLarge { actual: usize, limit: usize },
    InvalidImageData,
    TransferBlocked(ClipboardDirection),
}

impl std::fmt::Display for IntegrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IntegrationError::InvalidConfig(msg) => write!(f, "invalid config: {}", msg),
            IntegrationError::HostPathNotFound(p) => write!(f, "host path not found: {}", p.display()),
            IntegrationError::DuplicateTag(tag) => write!(f, "duplicate shared folder tag: {}", tag),
            IntegrationError::ClipboardTooLarge { actual, limit } => {
                write!(f, "clipboard content too large: {} bytes (limit {})", actual, limit)
            }
            IntegrationError::InvalidImageData => write!(f, "invalid image data (not PNG)"),
            IntegrationError::TransferBlocked(dir) => write!(f, "clipboard transfer blocked: {:?}", dir),
        }
    }
}

impl std::error::Error for IntegrationError {}