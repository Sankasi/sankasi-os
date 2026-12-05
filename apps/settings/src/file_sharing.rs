//! BL2736: File Sharing pane for Settings > Sharing.
//!
//! SMB/NFS share configuration: share name (editable), path picker, guest access
//! toggle, password protection toggle with user list; active shares listed with
//! connected client count and disconnect button; service status indicator (systemd
//! smbd/nfs-server) with start/stop controls. Share list uses same row pattern as
//! Bluetooth devices (44 px height) for consistency.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// BL2736: a configured file share (SMB or NFS).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileShare {
    /// Unique share identifier / name.
    pub name: String,
    /// Filesystem path being shared.
    pub path: String,
    /// Protocol: "smb" or "nfs".
    pub protocol: ShareProtocol,
    /// Whether guest (unauthenticated) access is allowed.
    pub guest_access: bool,
    /// Whether password protection is enabled.
    pub password_protected: bool,
    /// Users allowed when password_protected is true.
    pub allowed_users: Vec<String>,
}

/// BL2736: file sharing protocol.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ShareProtocol {
    Smb,
    Nfs,
}

impl ShareProtocol {
    pub fn label(&self) -> &'static str {
        match self {
            ShareProtocol::Smb => "SMB",
            ShareProtocol::Nfs => "NFS",
        }
    }

    /// The systemd service name for this protocol.
    pub fn service_name(&self) -> &'static str {
        match self {
            ShareProtocol::Smb => "smbd",
            ShareProtocol::Nfs => "nfs-server",
        }
    }
}

/// BL2736: runtime status of an active share.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveShareStatus {
    /// Number of currently connected clients.
    pub connected_clients: u32,
    /// Whether the backing service is running.
    pub service_running: bool,
}

/// BL2736: service control operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

/// Fake systemd/service backend for testing without root.
#[derive(Default)]
pub struct FakeServiceBackend {
    services: HashMap<String, bool>, // service_name -> running
    shares: Vec<FileShare>,
    active_statuses: HashMap<String, ActiveShareStatus>,
    actions_log: Vec<(String, ServiceAction)>,
}

impl FakeServiceBackend {
    pub fn new() -> Self {
        let mut services = HashMap::new();
        services.insert("smbd".into(), false);
        services.insert("nfs-server".into(), false);
        Self {
            services,
            shares: Vec::new(),
            active_statuses: HashMap::new(),
            actions_log: Vec::new(),
        }
    }

    /// Check if a service is running.
    pub fn is_service_running(&self, service: &str) -> bool {
        self.services.get(service).copied().unwrap_or(false)
    }

    /// Start or stop a service.
    pub fn set_service(&mut self, service: &str, action: ServiceAction) -> Result<(), String> {
        let running = match action {
            ServiceAction::Start | ServiceAction::Restart => true,
            ServiceAction::Stop => false,
        };
        self.services.insert(service.to_string(), running);
        self.actions_log.push((service.to_string(), action));
        Ok(())
    }

    /// Add a share.
    pub fn add_share(&mut self, share: FileShare) -> Result<(), String> {
        if self.shares.iter().any(|s| s.name == share.name) {
            return Err(format!("share '{}' already exists", share.name));
        }
        self.active_statuses.insert(
            share.name.clone(),
            ActiveShareStatus {
                connected_clients: 0,
                service_running: self.is_service_running(share.protocol.service_name()),
            },
        );
        self.shares.push(share);
        Ok(())
    }

    /// Remove a share.
    pub fn remove_share(&mut self, name: &str) -> Result<(), String> {
        let idx = self
            .shares
            .iter()
            .position(|s| s.name == name)
            .ok_or_else(|| format!("share '{}' not found", name))?;
        self.shares.remove(idx);
        self.active_statuses.remove(name);
        Ok(())
    }

    /// List all configured shares.
    pub fn list_shares(&self) -> &[FileShare] {
        &self.shares
    }

    /// Get active status for a share.
    pub fn share_status(&self, name: &str) -> Option<&ActiveShareStatus> {
        self.active_statuses.get(name)
    }

    /// Disconnect all clients from a share.
    pub fn disconnect_clients(&mut self, name: &str) -> Result<u32, String> {
        let status = self
            .active_statuses
            .get_mut(name)
            .ok_or_else(|| format!("share '{}' not found", name))?;
        let count = status.connected_clients;
        status.connected_clients = 0;
        Ok(count)
    }

    /// Set connected client count (for testing).
    pub fn set_connected_clients(&mut self, name: &str, count: u32) {
        if let Some(status) = self.active_statuses.get_mut(name) {
            status.connected_clients = count;
        }
    }

    /// Get the action log.
    pub fn actions_log(&self) -> &[(String, ServiceAction)] {
        &self.actions_log
    }
}

thread_local! {
    static FAKE_BACKEND: std::cell::RefCell<Option<FakeServiceBackend>> = const { std::cell::RefCell::new(None) };
}

/// Install a fake service backend for this thread (tests only).
pub fn install_fake_backend(backend: FakeServiceBackend) {
    FAKE_BACKEND.with(|f| *f.borrow_mut() = Some(backend));
}

/// Remove the fake backend.
pub fn remove_fake_backend() {
    FAKE_BACKEND.with(|f| *f.borrow_mut() = None);
}

/// Run f on the installed fake backend.
pub fn with_fake_backend<R>(f: impl FnOnce(&FakeServiceBackend) -> R) -> Option<R> {
    FAKE_BACKEND.with(|c| c.borrow().as_ref().map(f))
}

/// Run f on the installed fake backend (mutable).
pub fn with_fake_backend_mut<R>(f: impl FnOnce(&mut FakeServiceBackend) -> R) -> Option<R> {
    FAKE_BACKEND.with(|c| c.borrow_mut().as_mut().map(f))
}

/// BL2736: validate a share name (alphanumeric, hyphens, underscores, 1-63 chars).
pub fn validate_share_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Share name must not be empty".into());
    }
    if name.len() > 63 {
        return Err(format!(
            "Share name must be at most 63 characters, got {}",
            name.len()
        ));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(
            "Share name must contain only letters, digits, hyphens, and underscores".into(),
        );
    }
    Ok(())
}

/// BL2736: validate a share path (must be absolute and exist).
pub fn validate_share_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("Share path must not be empty".into());
    }
    if !path.starts_with('/') {
        return Err("Share path must be absolute".into());
    }
    // In production, check existence; in tests, skip filesystem checks.
    if FAKE_BACKEND.with(|f| f.borrow().is_some()) {
        return Ok(());
    }
    if !std::path::Path::new(path).exists() {
        return Err(format!("Share path '{}' does not exist", path));
    }
    Ok(())
}

/// BL2736: share row height matches Bluetooth device row pattern (44 px).
pub const SHARE_ROW_HEIGHT: u32 = 44;

#[cfg(test)]
mod bl2736_tests {
    use super::*;

    /// BL2736: default share protocol labels are correct.
    #[test]
    fn bl2736_protocol_labels() {
        assert_eq!(ShareProtocol::Smb.label(), "SMB");
        assert_eq!(ShareProtocol::Nfs.label(), "NFS");
    }

    /// BL2736: protocol maps to correct systemd service name.
    #[test]
    fn bl2736_protocol_service_names() {
        assert_eq!(ShareProtocol::Smb.service_name(), "smbd");
        assert_eq!(ShareProtocol::Nfs.service_name(), "nfs-server");
    }

    /// BL2736: share name validation accepts valid names.
    #[test]
    fn bl2736_validate_share_name_accepts_valid() {
        assert!(validate_share_name("my-share").is_ok());
        assert!(validate_share_name("Documents_2024").is_ok());
        assert!(validate_share_name("a").is_ok());
        assert!(validate_share_name("A1b2C3").is_ok());
    }

    /// BL2736: share name validation rejects invalid names.
    #[test]
    fn bl2736_validate_share_name_rejects_invalid() {
        assert!(validate_share_name("").is_err(), "empty name rejected");
        assert!(
            validate_share_name("a".repeat(64).as_str()).is_err(),
            "64-char name rejected"
        );
        assert!(
            validate_share_name("my share").is_err(),
            "space in name rejected"
        );
        assert!(
            validate_share_name("share/path").is_err(),
            "slash in name rejected"
        );
        assert!(
            validate_share_name("share@home").is_err(),
            "special char rejected"
        );
    }

    /// BL2736: share path validation requires absolute path.
    #[test]
    fn bl2736_validate_share_path_requires_absolute() {
        let backend = FakeServiceBackend::new();
        install_fake_backend(backend);

        assert!(
            validate_share_path("/home/user/Documents").is_ok(),
            "absolute path accepted"
        );
        assert!(
            validate_share_path("relative/path").is_err(),
            "relative path rejected"
        );
        assert!(
            validate_share_path("").is_err(),
            "empty path rejected"
        );

        remove_fake_backend();
    }

    /// BL2736: fake backend add/remove share works correctly.
    #[test]
    fn bl2736_fake_backend_add_remove_share() {
        let mut backend = FakeServiceBackend::new();

        let share = FileShare {
            name: "test-share".into(),
            path: "/srv/share".into(),
            protocol: ShareProtocol::Smb,
            guest_access: false,
            password_protected: true,
            allowed_users: vec!["alice".into()],
        };

        backend.add_share(share.clone()).unwrap();
        assert_eq!(backend.list_shares().len(), 1);
        assert_eq!(backend.list_shares()[0].name, "test-share");

        // Duplicate name rejected.
        assert!(backend.add_share(share).is_err());

        // Remove works.
        backend.remove_share("test-share").unwrap();
        assert!(backend.list_shares().is_empty());

        // Remove nonexistent fails.
        assert!(backend.remove_share("nonexistent").is_err());
    }

    /// BL2736: service start/stop is tracked correctly.
    #[test]
    fn bl2736_service_start_stop_tracking() {
        let mut backend = FakeServiceBackend::new();

        assert!(!backend.is_service_running("smbd"));

        backend.set_service("smbd", ServiceAction::Start).unwrap();
        assert!(backend.is_service_running("smbd"));

        backend.set_service("smbd", ServiceAction::Stop).unwrap();
        assert!(!backend.is_service_running("smbd"));

        let log = backend.actions_log();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], ("smbd".into(), ServiceAction::Start));
        assert_eq!(log[1], ("smbd".into(), ServiceAction::Stop));
    }

    /// BL2736: active share status tracks connected clients.
    #[test]
    fn bl2736_active_share_client_count() {
        let mut backend = FakeServiceBackend::new();
        backend
            .set_service("smbd", ServiceAction::Start)
            .unwrap();

        let share = FileShare {
            name: "shared-docs".into(),
            path: "/srv/docs".into(),
            protocol: ShareProtocol::Smb,
            guest_access: true,
            password_protected: false,
            allowed_users: vec![],
        };
        backend.add_share(share).unwrap();

        let status = backend.share_status("shared-docs").unwrap();
        assert_eq!(status.connected_clients, 0);
        assert!(status.service_running);

        // Simulate clients connecting.
        backend.set_connected_clients("shared-docs", 3);
        let status = backend.share_status("shared-docs").unwrap();
        assert_eq!(status.connected_clients, 3);

        // Disconnect all.
        let disconnected = backend.disconnect_clients("shared-docs").unwrap();
        assert_eq!(disconnected, 3);
        let status = backend.share_status("shared-docs").unwrap();
        assert_eq!(status.connected_clients, 0);
    }

    /// BL2736: share row height is 44 px (matches Bluetooth device row).
    #[test]
    fn bl2736_share_row_height_matches_bluetooth() {
        assert_eq!(
            SHARE_ROW_HEIGHT, 44,
            "BL2736: share row height must be 44 px to match Bluetooth device rows"
        );
    }

    /// BL2736: FileShare serialization round-trips correctly.
    #[test]
    fn bl2736_share_serialization_roundtrip() {
        let share = FileShare {
            name: "media".into(),
            path: "/srv/media".into(),
            protocol: ShareProtocol::Nfs,
            guest_access: false,
            password_protected: true,
            allowed_users: vec!["bob".into(), "carol".into()],
        };

        let json = serde_json::to_string(&share).unwrap();
        let deserialized: FileShare = serde_json::from_str(&json).unwrap();
        assert_eq!(share, deserialized);
    }

    /// BL2736: NFS share uses nfs-server service.
    #[test]
    fn bl2736_nfs_share_uses_correct_service() {
        let mut backend = FakeServiceBackend::new();
        backend
            .set_service("nfs-server", ServiceAction::Start)
            .unwrap();

        let share = FileShare {
            name: "nfs-data".into(),
            path: "/srv/nfs".into(),
            protocol: ShareProtocol::Nfs,
            guest_access: false,
            password_protected: false,
            allowed_users: vec![],
        };
        backend.add_share(share).unwrap();

        let status = backend.share_status("nfs-data").unwrap();
        assert!(
            status.service_running,
            "BL2736: NFS share must reflect nfs-server service status"
        );
    }

    /// BL2736: guest access and password protection are independent toggles.
    #[test]
    fn bl2736_guest_and_password_toggles_independent() {
        let share_guest_only = FileShare {
            name: "public".into(),
            path: "/srv/public".into(),
            protocol: ShareProtocol::Smb,
            guest_access: true,
            password_protected: false,
            allowed_users: vec![],
        };
        assert!(share_guest_only.guest_access);
        assert!(!share_guest_only.password_protected);

        let share_both = FileShare {
            name: "restricted".into(),
            path: "/srv/restricted".into(),
            protocol: ShareProtocol::Smb,
            guest_access: true,
            password_protected: true,
            allowed_users: vec!["admin".into()],
        };
        assert!(share_both.guest_access);
        assert!(share_both.password_protected);
        assert_eq!(share_both.allowed_users.len(), 1);
    }
}