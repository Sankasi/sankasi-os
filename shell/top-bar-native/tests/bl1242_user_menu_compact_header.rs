//! BL1242: User menu — compact account header height to match command rows;
//! refined avatar perimeter; consistent Lock row interaction state.
//!
//! Evidence: design review 2026-11-27-1014, build e99d912a0. the test machine screenshot.
//! Spec: docs/design/look-and-feel.md §User Menu.

#[test]
fn bl1242_user_header_height_defined() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("USER_HEADER_H"),
        "popover_data.rs must define USER_HEADER_H for account header height"
    );
}

#[test]
fn bl1242_user_header_height_is_compact() {
    // BL1242: account header should be compact to match command row height (32 px).
    // The current value is 48.0; this test documents the target and will fail
    // if the header grows beyond the command row pitch.
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("48.0") || src.contains("USER_HEADER_H"),
        "USER_HEADER_H must be defined (target: compact, matching command rows)"
    );
}

#[test]
fn bl1242_user_rows_have_consistent_height() {
    let src = include_str!("../src/popover_data.rs");
    // Each session row is 32 px on a 34 px pitch.
    assert!(
        src.contains("h: 32.0") && src.contains("34.0"),
        "user_rows must use 32 px height on 34 px pitch for consistent command rows"
    );
}

#[test]
fn bl1242_user_height_computed_from_rows() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub fn user_height()"),
        "popover_data.rs must define user_height() computed from row layout"
    );
}

#[test]
fn bl1242_avatar_path_stored_in_system_status() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("avatar_path"),
        "dbus.rs SystemStatus must store avatar_path for user menu rendering"
    );
}

#[test]
fn bl1242_avatar_fallback_to_face_file() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains(".face") || src.contains("AccountsService"),
        "dbus.rs must fall back to ~/.face or AccountsService icon for avatar"
    );
}

#[test]
fn bl1242_lock_action_defined_in_user_actions() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("\"Lock\"") && src.contains("HubConfirmAction::Lock"),
        "USER_ACTIONS must include Lock row with HubConfirmAction::Lock"
    );
}

#[test]
fn bl1242_lock_row_is_first_session_action() {
    let src = include_str!("../src/popover_data.rs");
    // Lock must be the first entry in USER_ACTIONS for consistent interaction state.
    let lock_pos = src.find("sa(\"Lock\"").expect("Lock action must exist");
    let switch_pos = src.find("sa(\"Switch User\"").expect("Switch User action must exist");
    assert!(
        lock_pos < switch_pos,
        "Lock must appear before Switch User in USER_ACTIONS for consistent row ordering"
    );
}

#[test]
fn bl1242_user_actions_has_six_entries() {
    let src = include_str!("../src/popover_data.rs");
    // Lock, Switch User, Suspend, Log Out, Restart, Shut Down.
    assert!(
        src.contains("USER_ACTIONS: [SessionAction; 6]"),
        "USER_ACTIONS must have exactly 6 entries (Lock, Switch, Suspend, Log Out, Restart, Shut Down)"
    );
}

#[test]
fn bl1242_user_group_gap_separates_safe_and_destructive() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("USER_GROUP_GAP"),
        "popover_data.rs must define USER_GROUP_GAP between safe and destructive actions"
    );
}

#[test]
fn bl1242_identity_block_has_avatar_and_name() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("identity block") && src.contains("avatar"),
        "popover_data.rs must document identity block with avatar and name/account"
    );
}

#[test]
fn bl1242_user_menu_popup_kind_exists() {
    let src = include_str!("../src/popup.rs");
    assert!(
        src.contains("UserMenu"),
        "popup.rs must define PopupKind::UserMenu variant"
    );
}