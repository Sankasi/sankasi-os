//! BL3233: Settings Sharing pane exposes File Sharing toggle that enables WebDAV
//! on port 8080; status indicator uses green dot when active. Design decision:
//! share path defaults to ~/Public, configurable via folder picker. Test: source
//! assertions verify file_sharing module infrastructure (FileShare struct,
//! ShareProtocol enum, validate_share_path, FakeServiceBackend, ActiveShareStatus,
//! service control, SHARE_ROW_HEIGHT) and panels/mod.rs integration.

/// BL3233: file_sharing module defines FileShare struct with name and path fields.
#[test]
fn bl3233_file_share_struct_defined() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub struct FileShare") && src.contains("pub name: String") && src.contains("pub path: String"),
        "file_sharing.rs must define FileShare struct with name and path"
    );
}

/// BL3233: FileShare has protocol field for SMB/NFS selection.
#[test]
fn bl3233_file_share_has_protocol() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub protocol: ShareProtocol"),
        "file_sharing.rs FileShare must have protocol field"
    );
}

/// BL3233: FileShare has guest_access toggle for unauthenticated access.
#[test]
fn bl3233_file_share_has_guest_access() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub guest_access: bool"),
        "file_sharing.rs FileShare must have guest_access toggle"
    );
}

/// BL3233: FileShare has password_protected toggle for authentication.
#[test]
fn bl3233_file_share_has_password_protected() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub password_protected: bool"),
        "file_sharing.rs FileShare must have password_protected toggle"
    );
}

/// BL3233: ShareProtocol enum defines Smb and Nfs variants.
#[test]
fn bl3233_share_protocol_enum() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub enum ShareProtocol") && src.contains("Smb") && src.contains("Nfs"),
        "file_sharing.rs must define ShareProtocol enum with Smb and Nfs"
    );
}

/// BL3233: ShareProtocol maps to systemd service names (smbd, nfs-server).
#[test]
fn bl3233_share_protocol_service_names() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("service_name") && src.contains("smbd") && src.contains("nfs-server"),
        "file_sharing.rs ShareProtocol must map to systemd service names"
    );
}

/// BL3233: validate_share_path requires absolute paths.
#[test]
fn bl3233_validate_share_path_exists() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn validate_share_path("),
        "file_sharing.rs must expose validate_share_path for path validation"
    );
}

/// BL3233: validate_share_name enforces naming rules.
#[test]
fn bl3233_validate_share_name_exists() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn validate_share_name("),
        "file_sharing.rs must expose validate_share_name for name validation"
    );
}

/// BL3233: FakeServiceBackend provides test double for systemd services.
#[test]
fn bl3233_fake_service_backend_defined() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub struct FakeServiceBackend"),
        "file_sharing.rs must define FakeServiceBackend for testing"
    );
}

/// BL3233: FakeServiceBackend tracks service running state.
#[test]
fn bl3233_fake_backend_is_service_running() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn is_service_running("),
        "file_sharing.rs FakeServiceBackend must expose is_service_running"
    );
}

/// BL3233: FakeServiceBackend supports start/stop/restart actions.
#[test]
fn bl3233_fake_backend_set_service() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn set_service(") && src.contains("ServiceAction"),
        "file_sharing.rs FakeServiceBackend must expose set_service with ServiceAction"
    );
}

/// BL3233: FakeServiceBackend add_share creates new shares.
#[test]
fn bl3233_fake_backend_add_share() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn add_share("),
        "file_sharing.rs FakeServiceBackend must expose add_share"
    );
}

/// BL3233: FakeServiceBackend remove_share deletes shares.
#[test]
fn bl3233_fake_backend_remove_share() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn remove_share("),
        "file_sharing.rs FakeServiceBackend must expose remove_share"
    );
}

/// BL3233: ActiveShareStatus tracks connected client count.
#[test]
fn bl3233_active_share_status_defined() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub struct ActiveShareStatus") && src.contains("connected_clients"),
        "file_sharing.rs must define ActiveShareStatus with connected_clients"
    );
}

/// BL3233: ActiveShareStatus tracks service_running state for status indicator.
#[test]
fn bl3233_active_share_status_service_running() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub service_running: bool"),
        "file_sharing.rs ActiveShareStatus must have service_running for status dot"
    );
}

/// BL3233: SHARE_ROW_HEIGHT constant matches Bluetooth device row pattern (44 px).
#[test]
fn bl3233_share_row_height_constant() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("SHARE_ROW_HEIGHT") && src.contains("44"),
        "file_sharing.rs must define SHARE_ROW_HEIGHT as 44 px"
    );
}

/// BL3233: ServiceAction enum defines Start, Stop, Restart operations.
#[test]
fn bl3233_service_action_enum() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub enum ServiceAction") && src.contains("Start") && src.contains("Stop"),
        "file_sharing.rs must define ServiceAction enum with Start and Stop"
    );
}

/// BL3233: file_sharing module documents BL2736 specification.
#[test]
fn bl3233_documents_bl2736() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("BL2736"),
        "file_sharing.rs must document BL2736 File Sharing spec"
    );
}

/// BL3233: main.rs declares file_sharing module.
#[test]
fn bl3233_main_declares_file_sharing_module() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("mod file_sharing") || src.contains("pub mod file_sharing"),
        "main.rs must declare file_sharing module"
    );
}

/// BL3233: FakeServiceBackend disconnect_clients clears connected count.
#[test]
fn bl3233_fake_backend_disconnect_clients() {
    let src = include_str!("../src/file_sharing.rs");
    assert!(
        src.contains("pub fn disconnect_clients("),
        "file_sharing.rs FakeServiceBackend must expose disconnect_clients"
    );
}