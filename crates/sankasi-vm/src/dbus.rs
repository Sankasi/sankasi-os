//! BL5271 + BL5273: D-Bus interface for org.sankasi.VirtualMachines — exposes
//! VM lifecycle operations and Coherence mode (RemoteApp/RAIL) over the
//! session bus.

use crate::backend::VmManager;
use crate::coherence::CoherenceManager;
use crate::{DisplayMode, VmConfig};
use std::sync::Arc;
use zbus::{interface, Connection};

/// The D-Bus object that serves the VirtualMachines interface.
pub struct VirtualMachinesInterface {
    manager: Arc<VmManager>,
    coherence: Arc<CoherenceManager>,
}

impl VirtualMachinesInterface {
    pub fn new(manager: Arc<VmManager>, coherence: Arc<CoherenceManager>) -> Self {
        Self {
            manager,
            coherence,
        }
    }
}

#[interface(name = "org.sankasi.VirtualMachines")]
impl VirtualMachinesInterface {
    /// Create a new virtual machine. Returns the assigned VM ID.
    async fn create_vm(
        &self,
        name: String,
        vcpus: u32,
        ram_mib: u32,
        disk_path: String,
        disk_size_gib: u32,
        install_iso: String,
        secure_boot: bool,
        tpm: bool,
    ) -> zbus::fdo::Result<String> {
        let config = VmConfig {
            name,
            vcpus,
            ram_mib,
            disk_path: disk_path.into(),
            disk_size_gib,
            install_iso: if install_iso.is_empty() {
                None
            } else {
                Some(install_iso.into())
            },
            virtio_iso: None,
            secure_boot,
            tpm,
            network_mode: "user".to_string(),
            // BL5274: integration channels use defaults (clipboard/audio/dynamic_resolution on,
            // shared_folders/usb_passthrough empty).
            ..Default::default()
        };
        self.manager
            .create_vm(config)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Start a virtual machine by ID.
    async fn start_vm(&self, id: String) -> zbus::fdo::Result<()> {
        self.manager
            .start_vm(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Stop a running virtual machine.
    async fn stop_vm(&self, id: String) -> zbus::fdo::Result<()> {
        self.manager
            .stop_vm(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Pause a running virtual machine (freeze vCPUs).
    async fn pause_vm(&self, id: String) -> zbus::fdo::Result<()> {
        self.manager
            .pause_vm(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Resume a paused virtual machine.
    async fn resume_vm(&self, id: String) -> zbus::fdo::Result<()> {
        self.manager
            .resume_vm(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Save VM state to disk (hibernate via qcow2 snapshot).
    async fn save_vm(&self, id: String) -> zbus::fdo::Result<()> {
        self.manager
            .save_vm(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Get information about a specific VM as JSON.
    async fn get_vm_info(&self, id: String) -> zbus::fdo::Result<String> {
        let info = self
            .manager
            .get_vm_info(&id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        serde_json::to_string(&info).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// List all known VMs as a JSON array.
    async fn list_vms(&self) -> zbus::fdo::Result<String> {
        let vms = self.manager.list_vms().await;
        serde_json::to_string(&vms).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Check whether KVM hardware acceleration is available.
    fn check_kvm(&self) -> zbus::fdo::Result<bool> {
        Ok(crate::backend::check_kvm().is_ok())
    }

    // ── BL5273: Coherence mode methods ───────────────────────────────

    /// Set the display mode for a VM ("full-window" or "coherence").
    async fn set_display_mode(
        &self,
        vm_id: String,
        mode: String,
    ) -> zbus::fdo::Result<()> {
        let dm = DisplayMode::from_str(&mode);
        self.coherence.set_display_mode(&vm_id, dm).await;
        Ok(())
    }

    /// Get the current display mode for a VM.
    async fn get_display_mode(&self, vm_id: String) -> zbus::fdo::Result<String> {
        Ok(format!("{}", self.coherence.get_display_mode(&vm_id).await))
    }

    /// Toggle the display mode for a VM between full-window and coherence.
    /// Returns the new mode.
    async fn toggle_display_mode(&self, vm_id: String) -> zbus::fdo::Result<String> {
        let new_mode = self.coherence.toggle_display_mode(&vm_id).await;
        Ok(format!("{}", new_mode))
    }

    /// Launch a Windows application as a RemoteApp in Coherence mode.
    /// Returns the session ID.
    async fn launch_remote_app(
        &self,
        vm_id: String,
        name: String,
        exe_path: String,
        args: String,
        username: String,
        password: String,
        rdp_port: u16,
    ) -> zbus::fdo::Result<String> {
        let config = crate::coherence::RemoteAppConfig {
            vm_id,
            name,
            exe_path,
            args: if args.is_empty() {
                Vec::new()
            } else {
                args.split_whitespace().map(String::from).collect()
            },
            username,
            password,
            rdp_port,
        };
        self.coherence
            .launch_remote_app(config)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Close a running RemoteApp session by its session ID.
    async fn close_remote_app(&self, session_id: String) -> zbus::fdo::Result<()> {
        self.coherence
            .close_remote_app(&session_id)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// List active RemoteApp sessions for a VM as JSON.
    async fn list_active_apps(&self, vm_id: String) -> zbus::fdo::Result<String> {
        let apps = self.coherence.list_active_apps(&vm_id).await;
        serde_json::to_string(&apps).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Discover installed Windows applications from the guest Start menu.
    /// Returns a JSON array of RemoteAppInfo.
    async fn discover_installed_apps(&self, vm_id: String) -> zbus::fdo::Result<String> {
        let apps = self.coherence.discover_installed_apps(&vm_id).await;
        // BL5273: persist discovered apps to cache so launcher can render icons
        if let Err(e) = crate::coherence::write_coherence_cache(&apps) {
            tracing::warn!("BL5273: failed to write coherence cache: {}", e);
        }
        serde_json::to_string(&apps).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
}

/// Serve the VirtualMachines D-Bus interface on the session bus.
pub async fn serve(
    manager: Arc<VmManager>,
    coherence: Arc<CoherenceManager>,
) -> zbus::Result<Connection> {
    let iface = VirtualMachinesInterface::new(manager, coherence);
    let conn = Connection::session().await?;
    conn.object_server()
        .at("/org/sankasi/VirtualMachines", iface)
        .await?;
    conn.request_name("org.sankasi.VirtualMachines").await?;
    tracing::info!("BL5273: D-Bus service org.sankasi.VirtualMachines registered (with Coherence)");
    Ok(conn)
}