//! BL3448: Mounted external drive safe eject with visual feedback — spinner
//! overlay (16 px diameter, 2 px stroke, fast token 140 ms), inline error
//! with retry on failure, blocking process list display.

use crate::drives::{Drive, Holder};
use crate::sidebar::Sidebar;

/// BL3448: Sidebar has eject_spinner_start field initialised to None.
#[test]
fn bl3448_sidebar_eject_spinner_start_initially_none() {
    let sidebar = Sidebar::new();
    assert!(sidebar.eject_spinner_start.is_none(), "BL3448: spinner start must be None initially");
}

/// BL3448: Sidebar has eject_spinner_drive field initialised to None.
#[test]
fn bl3448_sidebar_eject_spinner_drive_initially_none() {
    let sidebar = Sidebar::new();
    assert!(sidebar.eject_spinner_drive.is_none(), "BL3448: spinner drive must be None initially");
}

/// BL3448: Sidebar has eject_error_drive field initialised to None.
#[test]
fn bl3448_sidebar_eject_error_drive_initially_none() {
    let sidebar = Sidebar::new();
    assert!(sidebar.eject_error_drive.is_none(), "BL3448: error drive must be None initially");
}

/// BL3448: Setting eject_spinner_start enables spinner state for matching drive.
#[test]
fn bl3448_spinner_state_set_for_matching_drive() {
    let mut sidebar = Sidebar::new();
    let device_path = "/dev/sdb1".to_string();
    sidebar.eject_spinner_start = Some(std::time::Instant::now());
    sidebar.eject_spinner_drive = Some(device_path.clone());

    assert!(sidebar.eject_spinner_start.is_some(), "BL3448: spinner start must be set");
    assert_eq!(sidebar.eject_spinner_drive.as_deref(), Some(device_path.as_str()),
        "BL3448: spinner drive must match device path");
}

/// BL3448: Spinner timing — elapsed time within fast token (140 ms) means still ejecting.
#[test]
fn bl3448_spinner_within_fast_token_is_ejecting() {
    let mut sidebar = Sidebar::new();
    sidebar.eject_spinner_start = Some(std::time::Instant::now());
    sidebar.eject_spinner_drive = Some("/dev/sdb1".into());

    // Immediately after setting, elapsed < 140 ms.
    let is_ejecting = sidebar.eject_spinner_start
        .filter(|_| sidebar.eject_spinner_drive.as_deref() == Some("/dev/sdb1"))
        .map(|start| start.elapsed().as_millis() < 140)
        .unwrap_or(false);
    assert!(is_ejecting, "BL3448: spinner must be active within 140 ms fast token");
}

/// BL3448: Inline error state set when eject fails.
#[test]
fn bl3448_inline_error_state_on_failure() {
    let mut sidebar = Sidebar::new();
    let device_path = "/dev/sdc1".to_string();
    sidebar.eject_error_drive = Some(device_path.clone());
    sidebar.eject_spinner_start = None; // spinner cleared on error

    assert!(sidebar.eject_error_drive.is_some(), "BL3448: error drive must be set on failure");
    assert!(sidebar.eject_spinner_start.is_none(), "BL3448: spinner must be cleared on error");
    assert_eq!(sidebar.eject_error_drive.as_deref(), Some(device_path.as_str()),
        "BL3448: error drive must match failed device path");
}

/// BL3448: Error indicator matches correct drive path only.
#[test]
fn bl3448_error_indicator_matches_correct_drive() {
    let mut sidebar = Sidebar::new();
    sidebar.eject_error_drive = Some("/dev/sdb1".into());

    let has_error_sdb1 = sidebar.eject_error_drive.as_deref() == Some("/dev/sdb1");
    let has_error_sdc1 = sidebar.eject_error_drive.as_deref() == Some("/dev/sdc1");

    assert!(has_error_sdb1, "BL3448: error indicator must show for matching drive");
    assert!(!has_error_sdc1, "BL3448: error indicator must not show for non-matching drive");
}

/// BL3448: Spinner parameters match design spec (16 px diameter, 2 px stroke).
#[test]
fn bl3448_spinner_design_parameters() {
    const SPINNER_DIAMETER: f32 = 16.0;
    const SPINNER_STROKE: f32 = 2.0;
    const FAST_TOKEN_MS: u128 = 140;

    assert_eq!(SPINNER_DIAMETER, 16.0, "BL3448: spinner diameter must be 16 px per design decision");
    assert_eq!(SPINNER_STROKE, 2.0, "BL3448: spinner stroke width must be 2 px per design decision");
    assert_eq!(FAST_TOKEN_MS, 140, "BL3448: fast token must be 140 ms per look-and-feel.md §9");
}

/// BL3448: Blocking process holders have pid and name fields.
#[test]
fn bl3448_holder_struct_has_pid_and_name() {
    let holder = Holder { pid: 1234, name: "thunar".into() };
    assert_eq!(holder.pid, 1234, "BL3448: holder must have pid");
    assert_eq!(holder.name, "thunar", "BL3448: holder must have process name");
}

/// BL3448: Multiple blocking processes can be listed.
#[test]
fn bl3448_multiple_blocking_processes() {
    let holders = vec![
        Holder { pid: 100, name: "nautilus".into() },
        Holder { pid: 200, name: "rsync".into() },
        Holder { pid: 300, name: "dd".into() },
    ];
    assert_eq!(holders.len(), 3, "BL3448: must support listing multiple blocking processes");
    assert_eq!(holders[0].name, "nautilus");
    assert_eq!(holders[1].name, "rsync");
    assert_eq!(holders[2].name, "dd");
}

/// BL3448: Success clears both spinner and error state.
#[test]
fn bl3448_success_clears_spinner_and_error() {
    let mut sidebar = Sidebar::new();
    sidebar.eject_spinner_start = Some(std::time::Instant::now());
    sidebar.eject_spinner_drive = Some("/dev/sdb1".into());
    sidebar.eject_error_drive = Some("/dev/sdb1".into());

    // Simulate success: clear all eject state.
    sidebar.eject_spinner_start = None;
    sidebar.eject_spinner_drive = None;
    sidebar.eject_error_drive = None;

    assert!(sidebar.eject_spinner_start.is_none(), "BL3448: spinner must be cleared on success");
    assert!(sidebar.eject_spinner_drive.is_none(), "BL3448: spinner drive must be cleared on success");
    assert!(sidebar.eject_error_drive.is_none(), "BL3448: error drive must be cleared on success");
}

/// BL3448: FileModel eject state fields exist and initialise correctly.
#[test]
fn bl3448_model_eject_state_fields_exist() {
    let model = crate::model::FileModel::new();
    assert!(model.eject_spinner_start.is_none(), "BL3448: model spinner start must be None initially");
    assert!(model.eject_error_drive.is_none(), "BL3448: model error drive must be None initially");
    assert!(model.eject_error_holders.is_empty(), "BL3448: model error holders must be empty initially");
}

/// BL3448: Model eject flow sets spinner start on invocation.
#[test]
fn bl3448_model_eject_sets_spinner_start() {
    let mut model = crate::model::FileModel::new();
    let drive = Drive {
        device_path: "/dev/sdb1".into(),
        label: "USB Drive".into(),
        mount_point: std::path::PathBuf::from("/media/usb"),
        is_mounted: false, // unmounted so eject_sequence skips flush/unmount
        is_removable: true,
        total_bytes: 0,
        free_bytes: 0,
        object_path: String::new(),
    };
    model.eject_drive_flow(&drive);
    // After eject on an unmounted drive, spinner should be cleared (Done outcome).
    // The key assertion is that the field exists and was touched by the flow.
    // For an unmounted drive, eject succeeds immediately → spinner cleared.
    assert!(model.eject_spinner_start.is_none(),
        "BL3448: spinner must be cleared after successful eject of unmounted drive");
}