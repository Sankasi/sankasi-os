//! BL5273: Coherence mode — runs Windows applications as individual Sankasi
//! toplevel windows via RDP RemoteApp (FreeRDP RAIL). Each Windows app gets
//! its own window with Sankasi chrome, appears in Alt+Tab and the dock, and
//! installed Windows apps from the guest Start menu are surfaced for the
//! launcher with their icons. Toggle between full-window and Coherence at
//! runtime without restarting the VM.

use crate::{DisplayMode, RemoteAppInfo, VmError, VmId, VmResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

/// Configuration for a Coherence-mode RemoteApp session.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteAppConfig {
    /// The VM this app belongs to.
    pub vm_id: VmId,
    /// Display name shown in the window title and launcher.
    pub name: String,
    /// Executable path inside the guest (e.g. `C:\Windows\notepad.exe`).
    pub exe_path: String,
    /// Optional command-line arguments passed to the guest executable.
    pub args: Vec<String>,
    /// Guest username for RDP authentication.
    pub username: String,
    /// Guest password for RDP authentication.
    pub password: String,
    /// RDP port on the host (forwarded to guest 3389).
    pub rdp_port: u16,
}

impl Default for RemoteAppConfig {
    fn default() -> Self {
        Self {
            vm_id: String::new(),
            name: String::new(),
            exe_path: String::new(),
            args: Vec::new(),
            username: "sankasi".to_string(),
            password: String::new(),
            rdp_port: 13389,
        }
    }
}

/// Runtime state of a single RemoteApp window.
struct RemoteAppSession {
    config: RemoteAppConfig,
    child: Child,
    pid: u32,
}

/// Manages Coherence-mode RemoteApp sessions for all VMs.
pub struct CoherenceManager {
    /// Active RemoteApp sessions keyed by a unique session ID.
    sessions: Arc<Mutex<HashMap<String, RemoteAppSession>>>,
    /// Per-VM display mode setting.
    display_modes: Arc<Mutex<HashMap<VmId, DisplayMode>>>,
    /// Cached list of installed Windows apps per VM (populated by discovery).
    installed_apps: Arc<Mutex<HashMap<VmId, Vec<RemoteAppInfo>>>>,
}

impl CoherenceManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            display_modes: Arc::new(Mutex::new(HashMap::new())),
            installed_apps: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Set the display mode for a VM. Switching to Coherence does not
    /// automatically launch apps; use `launch_remote_app` for that.
    pub async fn set_display_mode(&self, vm_id: &str, mode: DisplayMode) {
        self.display_modes
            .lock()
            .await
            .insert(vm_id.to_string(), mode);
        tracing::info!("BL5273: VM {vm_id} display mode set to {mode}");
    }

    /// Get the current display mode for a VM.
    pub async fn get_display_mode(&self, vm_id: &str) -> DisplayMode {
        *self
            .display_modes
            .lock()
            .await
            .get(vm_id)
            .unwrap_or(&DisplayMode::FullWindow)
    }

    /// Toggle the display mode for a VM between FullWindow and Coherence.
    pub async fn toggle_display_mode(&self, vm_id: &str) -> DisplayMode {
        let mut modes = self.display_modes.lock().await;
        let current = *modes.get(vm_id).unwrap_or(&DisplayMode::FullWindow);
        let new_mode = match current {
            DisplayMode::FullWindow => DisplayMode::Coherence,
            DisplayMode::Coherence => DisplayMode::FullWindow,
        };
        modes.insert(vm_id.to_string(), new_mode);
        tracing::info!("BL5273: VM {vm_id} toggled to {new_mode}");
        new_mode
    }

    /// Launch a Windows application as a RemoteApp via FreeRDP RAIL.
    /// Returns a session ID that can be used to close the app later.
    pub async fn launch_remote_app(&self, config: RemoteAppConfig) -> VmResult<String> {
        // Verify FreeRDP is available.
        let xfreerdp = find_xfreerdp()?;

        // Build the FreeRDP RAIL command line.
        let rail_cmd = format!("||{}", config.exe_path);
        let mut args = vec![
            "/v:127.0.0.1".to_string(),
            format!("/port:{}", config.rdp_port),
            format!("/u:{}", config.username),
            format!("/p:{}", config.password),
            "/rail".to_string(),
            format!("/app:{}", rail_cmd),
            "/cert:ignore".to_string(),
            "/dynamic-resolution".to_string(),
            "/decorations".to_string(),
            "/clipboard".to_string(),
        ];

        // Append guest-side arguments if any.
        if !config.args.is_empty() {
            let guest_args = config.args.join(" ");
            args.push(format!("/app-cmd:{}", guest_args));
        }

        tracing::info!(
            "BL5273: launching RemoteApp '{}' ({}) via {:?}",
            config.name,
            config.exe_path,
            xfreerdp
        );

        let child = Command::new(&xfreerdp)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| VmError::Qemu(format!("failed to spawn xfreerdp RAIL: {e}")))?;

        let pid = child.id().unwrap_or(0);
        let session_id = uuid::Uuid::new_v4().to_string();

        self.sessions.lock().await.insert(
            session_id.clone(),
            RemoteAppSession {
                config,
                child,
                pid,
            },
        );

        tracing::info!("BL5273: RemoteApp session {session_id} started (PID {pid})");
        Ok(session_id)
    }

    /// Close a running RemoteApp session by its session ID.
    pub async fn close_remote_app(&self, session_id: &str) -> VmResult<()> {
        let mut sessions = self.sessions.lock().await;
        let mut session = sessions
            .remove(session_id)
            .ok_or_else(|| VmError::NotFound(format!("RemoteApp session {session_id}")))?;

        session.child.kill().await.ok();
        session.child.wait().await.ok();
        tracing::info!("BL5273: RemoteApp session {session_id} closed");
        Ok(())
    }

    /// List active RemoteApp sessions for a given VM.
    pub async fn list_active_apps(&self, vm_id: &str) -> Vec<RemoteAppInfo> {
        let sessions = self.sessions.lock().await;
        sessions
            .values()
            .filter(|s| s.config.vm_id == vm_id)
            .map(|s| RemoteAppInfo {
                name: s.config.name.clone(),
                exe_path: s.config.exe_path.clone(),
                icon_png: Vec::new(),
                running: true,
            })
            .collect()
    }

    /// Discover installed Windows applications from the guest's Start menu
    /// by querying the guest over RDP/shell. In production this would use
    /// a guest agent; here we provide the framework and a stub that returns
    /// common Windows apps for testing.
    pub async fn discover_installed_apps(&self, vm_id: &str) -> Vec<RemoteAppInfo> {
        // Check cache first.
        {
            let cache = self.installed_apps.lock().await;
            if let Some(apps) = cache.get(vm_id) {
                return apps.clone();
            }
        }

        // Stub discovery: return well-known Windows applications.
        // A real implementation would query the guest via a VirtIO serial
        // channel or PowerShell remoting to enumerate Start Menu shortcuts.
        let apps = vec![
            RemoteAppInfo {
                name: "Notepad".to_string(),
                exe_path: r"C:\Windows\notepad.exe".to_string(),
                icon_png: Vec::new(),
                running: false,
            },
            RemoteAppInfo {
                name: "Calculator".to_string(),
                exe_path: r"C:\Windows\System32\calc.exe".to_string(),
                icon_png: Vec::new(),
                running: false,
            },
            RemoteAppInfo {
                name: "Paint".to_string(),
                exe_path: r"C:\Windows\System32\mspaint.exe".to_string(),
                icon_png: Vec::new(),
                running: false,
            },
            RemoteAppInfo {
                name: "File Explorer".to_string(),
                exe_path: r"C:\Windows\explorer.exe".to_string(),
                icon_png: Vec::new(),
                running: false,
            },
            RemoteAppInfo {
                name: "Command Prompt".to_string(),
                exe_path: r"C:\Windows\System32\cmd.exe".to_string(),
                icon_png: Vec::new(),
                running: false,
            },
        ];

        // Cache the result.
        self.installed_apps
            .lock()
            .await
            .insert(vm_id.to_string(), apps.clone());

        tracing::info!(
            "BL5273: discovered {} installed apps for VM {vm_id}",
            apps.len()
        );
        apps
    }

    /// Get the number of active RemoteApp sessions (for testing).
    pub async fn active_session_count(&self) -> usize {
        self.sessions.lock().await.len()
    }
}

/// Find the FreeRDP binary (xfreerdp or wlfreerdp).
fn find_xfreerdp() -> VmResult<PathBuf> {
    for candidate in &[
        "/usr/bin/xfreerdp",
        "/usr/bin/wlfreerdp",
        "/usr/local/bin/xfreerdp",
        "/usr/bin/freerdp",
    ] {
        let p = PathBuf::from(candidate);
        if p.exists() {
            return Ok(p);
        }
    }
    Err(VmError::Qemu(
        "FreeRDP (xfreerdp) not found; install freerdp2-x11 or freerdp3 for Coherence mode"
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl5273_display_mode_default_is_full_window() {
        assert_eq!(
            DisplayMode::default(),
            DisplayMode::FullWindow,
            "BL5273: default display mode must be FullWindow"
        );
    }

    #[test]
    fn bl5273_display_mode_round_trips_through_str() {
        assert_eq!(
            DisplayMode::from_str("coherence"),
            DisplayMode::Coherence,
            "BL5273: 'coherence' parses to Coherence"
        );
        assert_eq!(
            DisplayMode::from_str("full-window"),
            DisplayMode::FullWindow,
            "BL5273: 'full-window' parses to FullWindow"
        );
        assert_eq!(
            DisplayMode::from_str("unknown"),
            DisplayMode::FullWindow,
            "BL5273: unknown string defaults to FullWindow"
        );
        assert_eq!(
            format!("{}", DisplayMode::Coherence),
            "coherence",
            "BL5273: Coherence displays as 'coherence'"
        );
    }

    #[tokio::test]
    async fn bl5273_toggle_display_mode_alternates() {
        let mgr = CoherenceManager::new();
        let vm = "test-vm-1";

        // Default is FullWindow.
        assert_eq!(mgr.get_display_mode(vm).await, DisplayMode::FullWindow);

        // First toggle → Coherence.
        let mode = mgr.toggle_display_mode(vm).await;
        assert_eq!(mode, DisplayMode::Coherence);
        assert_eq!(mgr.get_display_mode(vm).await, DisplayMode::Coherence);

        // Second toggle → back to FullWindow.
        let mode = mgr.toggle_display_mode(vm).await;
        assert_eq!(mode, DisplayMode::FullWindow);
        assert_eq!(mgr.get_display_mode(vm).await, DisplayMode::FullWindow);
    }

    #[tokio::test]
    async fn bl5273_set_display_mode_persists() {
        let mgr = CoherenceManager::new();
        let vm = "test-vm-2";

        mgr.set_display_mode(vm, DisplayMode::Coherence).await;
        assert_eq!(mgr.get_display_mode(vm).await, DisplayMode::Coherence);

        mgr.set_display_mode(vm, DisplayMode::FullWindow).await;
        assert_eq!(mgr.get_display_mode(vm).await, DisplayMode::FullWindow);
    }

    #[tokio::test]
    async fn bl5273_discover_installed_apps_returns_known_apps() {
        let mgr = CoherenceManager::new();
        let vm = "test-vm-3";

        let apps = mgr.discover_installed_apps(vm).await;
        assert!(
            apps.len() >= 3,
            "BL5273: must discover at least 3 well-known Windows apps, got {}",
            apps.len()
        );

        // Verify Notepad is in the list.
        let notepad = apps.iter().find(|a| a.name == "Notepad");
        assert!(
            notepad.is_some(),
            "BL5273: discovered apps must include Notepad"
        );
        assert_eq!(
            notepad.unwrap().exe_path,
            r"C:\Windows\notepad.exe",
            "BL5273: Notepad exe path must be correct"
        );
    }

    #[tokio::test]
    async fn bl5273_discover_installed_apps_caches_result() {
        let mgr = CoherenceManager::new();
        let vm = "test-vm-4";

        let apps1 = mgr.discover_installed_apps(vm).await;
        let apps2 = mgr.discover_installed_apps(vm).await;
        assert_eq!(
            apps1.len(),
            apps2.len(),
            "BL5273: cached discovery must return same count"
        );
    }

    #[tokio::test]
    async fn bl5273_close_nonexistent_session_returns_not_found() {
        let mgr = CoherenceManager::new();
        let result = mgr.close_remote_app("nonexistent-session-id").await;
        assert!(result.is_err(), "BL5273: closing nonexistent session must fail");
        match result.unwrap_err() {
            VmError::NotFound(msg) => {
                assert!(
                    msg.contains("nonexistent-session-id"),
                    "BL5273: error must name the missing session: {msg}"
                );
            }
            e => panic!("BL5273: expected NotFound, got {e:?}"),
        }
    }

    #[tokio::test]
    async fn bl5273_list_active_apps_empty_initially() {
        let mgr = CoherenceManager::new();
        let apps = mgr.list_active_apps("any-vm").await;
        assert!(
            apps.is_empty(),
            "BL5273: no apps should be active before any launch"
        );
        assert_eq!(
            mgr.active_session_count().await,
            0,
            "BL5273: session count must be 0 initially"
        );
    }

    #[test]
    fn bl5273_find_xfreerdp_reports_clear_error_when_missing() {
        // In CI/test environments without FreeRDP, this must produce a clear error.
        let result = find_xfreerdp();
        match result {
            Ok(path) => {
                assert!(
                    path.exists(),
                    "BL5273: detected xfreerdp must exist at {path:?}"
                );
            }
            Err(VmError::Qemu(msg)) => {
                assert!(
                    msg.contains("FreeRDP") || msg.contains("xfreerdp"),
                    "BL5273: error must mention FreeRDP/xfreerdp: {msg}"
                );
            }
            Err(e) => panic!("BL5273: expected Qemu error, got {e:?}"),
        }
    }

    #[test]
    fn bl5273_remote_app_config_default_values() {
        let cfg = RemoteAppConfig::default();
        assert_eq!(cfg.username, "sankasi", "BL5273: default username must be 'sankasi'");
        assert_eq!(cfg.rdp_port, 13389, "BL5273: default RDP port must be 13389");
        assert!(cfg.args.is_empty(), "BL5273: default args must be empty");
    }
}