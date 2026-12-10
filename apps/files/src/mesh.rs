//! BL1608: Sankasi Mesh — trusted remote devices and file handoff with
//! device permission, audit and consent per transfer. An untrusted or
//! offline device shows a named state. Modelled after network.rs provider
//! pattern: a trait abstracts the backend so tests can supply a fake.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::SystemTime;

/// A device visible on the Mesh network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshDevice {
    /// Stable identifier for the device (e.g. hostname or public key hash).
    pub id: String,
    /// Human-readable display name.
    pub name: String,
    /// Whether this device has been explicitly trusted by the user.
    pub trusted: bool,
    /// Current connectivity state.
    pub state: DeviceState,
}

/// Named states for devices that are not available for handoff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceState {
    /// Device is online and reachable.
    Online,
    /// Device is offline / unreachable.
    Offline,
    /// Device is online but not yet trusted.
    Untrusted,
}

impl MeshDevice {
    /// The text label shown in the sidebar for this device's state.
    pub fn state_label(&self) -> &'static str {
        match self.state {
            DeviceState::Online => "Online",
            DeviceState::Offline => "Offline",
            DeviceState::Untrusted => "Untrusted",
        }
    }

    /// Whether a file handoff to this device is permitted right now.
    pub fn can_receive_handoff(&self) -> bool {
        self.trusted && self.state == DeviceState::Online
    }
}

/// Audit record for a file handoff attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffAuditEntry {
    /// Target device id.
    pub device_id: String,
    /// File path being transferred.
    pub file_path: String,
    /// Whether consent was recorded before the transfer.
    pub consented: bool,
    /// Whether the transfer succeeded.
    pub success: bool,
    /// When the attempt occurred.
    pub timestamp: SystemTime,
}

/// Why a handoff was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoffError {
    /// Target device is not trusted.
    UntrustedDevice(String),
    /// Target device is offline.
    DeviceOffline(String),
    /// User has not consented to this transfer.
    ConsentRequired(String),
}

/// Provider trait abstracting the Mesh backend so tests can supply a fake.
/// Mirrors the network.rs pattern: the real implementation talks to the
/// mesh daemon; tests inject a fake that returns canned device lists.
pub trait MeshProvider {
    /// List all known devices (trusted and untrusted, online and offline).
    fn list_devices(&self) -> Vec<MeshDevice>;

    /// Attempt a file handoff. Requires the target device to be trusted,
    /// online, and the user to have consented. Records an audit entry
    /// regardless of outcome.
    fn handoff(
        &self,
        device_id: &str,
        file_path: &str,
        consented: bool,
    ) -> Result<HandoffAuditEntry, HandoffError>;
}

// ── Fake provider for testing ────────────────────────────────────────────

/// A fake Mesh provider that returns a fixed device list and records
/// handoff attempts for assertion. Used by BL1608 unit tests.
#[derive(Clone, Debug)]
pub struct FakeMeshProvider {
    devices: Vec<MeshDevice>,
    /// Handoff attempts recorded by `handoff()`.
    pub audit_log: std::cell::RefCell<Vec<HandoffAuditEntry>>,
}

impl FakeMeshProvider {
    pub fn new(devices: Vec<MeshDevice>) -> Self {
        Self {
            devices,
            audit_log: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl MeshProvider for FakeMeshProvider {
    fn list_devices(&self) -> Vec<MeshDevice> {
        self.devices.clone()
    }

    fn handoff(
        &self,
        device_id: &str,
        file_path: &str,
        consented: bool,
    ) -> Result<HandoffAuditEntry, HandoffError> {
        let device = self
            .devices
            .iter()
            .find(|d| d.id == device_id)
            .ok_or_else(|| HandoffError::DeviceOffline(device_id.to_string()))?;

        if !device.trusted {
            return Err(HandoffError::UntrustedDevice(device_id.to_string()));
        }
        if device.state != DeviceState::Online {
            return Err(HandoffError::DeviceOffline(device_id.to_string()));
        }
        if !consented {
            return Err(HandoffError::ConsentRequired(device_id.to_string()));
        }

        let entry = HandoffAuditEntry {
            device_id: device_id.to_string(),
            file_path: file_path.to_string(),
            consented: true,
            success: true,
            timestamp: SystemTime::now(),
        };
        self.audit_log.borrow_mut().push(entry.clone());
        Ok(entry)
    }
}

// ── Tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod bl1608_tests {
    use super::*;

    fn sample_devices() -> Vec<MeshDevice> {
        vec![
            MeshDevice {
                id: "dev-alice".into(),
                name: "Alice's Laptop".into(),
                trusted: true,
                state: DeviceState::Online,
            },
            MeshDevice {
                id: "dev-bob".into(),
                name: "Bob's Phone".into(),
                trusted: false,
                state: DeviceState::Untrusted,
            },
            MeshDevice {
                id: "dev-carol".into(),
                name: "Carol's Tablet".into(),
                trusted: true,
                state: DeviceState::Offline,
            },
        ]
    }

    /// BL1608: trusted online devices appear in the device list.
    #[test]
    fn bl1608_trusted_devices_are_listed() {
        let provider = FakeMeshProvider::new(sample_devices());
        let devices = provider.list_devices();

        let trusted_online: Vec<_> = devices
            .iter()
            .filter(|d| d.trusted && d.state == DeviceState::Online)
            .collect();
        assert_eq!(
            trusted_online.len(),
            1,
            "BL1608: exactly one trusted online device expected"
        );
        assert_eq!(trusted_online[0].id, "dev-alice");
        assert_eq!(trusted_online[0].name, "Alice's Laptop");
    }

    /// BL1608: a handoff to an unconsented device is refused until consent
    /// is recorded. Without consent, the error is ConsentRequired.
    #[test]
    fn bl1608_handoff_to_unconsented_device_is_refused() {
        let provider = FakeMeshProvider::new(sample_devices());

        // No consent → refused.
        let err = provider
            .handoff("dev-alice", "/home/user/photo.jpg", false)
            .expect_err("BL1608: handoff without consent must be refused");
        assert_eq!(
            err,
            HandoffError::ConsentRequired("dev-alice".into()),
            "BL1608: must refuse with ConsentRequired"
        );

        // With consent → succeeds and appears in audit log.
        let entry = provider
            .handoff("dev-alice", "/home/user/photo.jpg", true)
            .expect("BL1608: handoff with consent must succeed");
        assert!(entry.consented);
        assert!(entry.success);
        assert_eq!(entry.file_path, "/home/user/photo.jpg");
        assert_eq!(provider.audit_log.borrow().len(), 1);
    }

    /// BL1608: a handoff to an untrusted device is refused even with consent.
    #[test]
    fn bl1608_handoff_to_untrusted_device_is_refused() {
        let provider = FakeMeshProvider::new(sample_devices());

        let err = provider
            .handoff("dev-bob", "/home/user/doc.pdf", true)
            .expect_err("BL1608: handoff to untrusted device must be refused");
        assert_eq!(
            err,
            HandoffError::UntrustedDevice("dev-bob".into()),
            "BL1608: must refuse untrusted device"
        );
    }

    /// BL1608: a handoff to an offline device is refused even if trusted.
    #[test]
    fn bl1608_handoff_to_offline_device_is_refused() {
        let provider = FakeMeshProvider::new(sample_devices());

        let err = provider
            .handoff("dev-carol", "/home/user/notes.txt", true)
            .expect_err("BL1608: handoff to offline device must be refused");
        assert_eq!(
            err,
            HandoffError::DeviceOffline("dev-carol".into()),
            "BL1608: must refuse offline device"
        );
    }

    /// BL1608: an offline device renders a distinct text state label.
    #[test]
    fn bl1608_offline_device_shows_distinct_state_label() {
        let devices = sample_devices();
        let carol = devices.iter().find(|d| d.id == "dev-carol").unwrap();
        assert_eq!(carol.state, DeviceState::Offline);
        assert_eq!(
            carol.state_label(),
            "Offline",
            "BL1608: offline device must show 'Offline' label"
        );

        let bob = devices.iter().find(|d| d.id == "dev-bob").unwrap();
        assert_eq!(bob.state_label(), "Untrusted");

        let alice = devices.iter().find(|d| d.id == "dev-alice").unwrap();
        assert_eq!(alice.state_label(), "Online");
    }

    /// BL1608: can_receive_handoff is true only for trusted + online devices.
    #[test]
    fn bl1608_can_receive_handoff_requires_trusted_and_online() {
        let devices = sample_devices();
        for d in &devices {
            let expected = d.trusted && d.state == DeviceState::Online;
            assert_eq!(
                d.can_receive_handoff(),
                expected,
                "BL1608: {} can_receive_handoff should be {}",
                d.name,
                expected
            );
        }
    }
}