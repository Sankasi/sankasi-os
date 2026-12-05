//! BL3105: Users pane user list shows each account's avatar (48 px), full name,
//! username, and account type badge; clicking a user expands inline edit form
//! with Remove Account danger button. Design decision: expanded section uses
//! surface_raised token with 8 px padding. Motion: expand/collapse uses base
//! token (220 ms) per look-and-feel.md §9. Test: source assertions verify
//! users_flow draw/expand/delete infrastructure, accounts User struct fields,
//! avatar handling, and accountsservice integration.

/// BL3105: users_flow module exposes draw function for Users pane rendering.
#[test]
fn bl3105_users_flow_draw_exists() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("pub") && src.contains("fn draw("),
        "users_flow.rs must expose draw function for Users pane rendering"
    );
}

/// BL3105: users_flow validates username with validate_username function.
#[test]
fn bl3105_validate_username_exists() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("fn validate_username("),
        "users_flow.rs must expose validate_username for input validation"
    );
}

/// BL3105: users_flow suggests username from full name via suggest_username.
#[test]
fn bl3105_suggest_username_exists() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("fn suggest_username("),
        "users_flow.rs must expose suggest_username for auto-fill"
    );
}

/// BL3105: AddUserForm holds username field for account creation.
#[test]
fn bl3105_add_user_form_has_username() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("pub username: String"),
        "users_flow.rs AddUserForm must have username field"
    );
}

/// BL3105: AddUserForm tracks username_touched to stop auto-suggestion.
#[test]
fn bl3105_add_user_form_tracks_username_touched() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("pub username_touched: bool"),
        "users_flow.rs AddUserForm must track username_touched state"
    );
}

/// BL3105: accounts module User struct has real_name field for display.
#[test]
fn bl3105_accounts_user_has_real_name() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub real_name: String"),
        "accounts.rs User must have real_name field for display"
    );
}

/// BL3105: accounts module User struct has is_admin for account type badge.
#[test]
fn bl3105_accounts_user_has_is_admin() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub is_admin: bool"),
        "accounts.rs User must have is_admin for account type badge"
    );
}

/// BL3105: accounts module User struct has avatar_path for avatar display.
#[test]
fn bl3105_accounts_user_has_avatar_path() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub avatar_path: Option<String>"),
        "accounts.rs User must have avatar_path for avatar display"
    );
}

/// BL3105: accounts module delete_user removes account via accountsservice.
#[test]
fn bl3105_accounts_delete_user_exists() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub fn delete_user("),
        "accounts.rs must expose delete_user for account removal"
    );
}

/// BL3105: delete_user accepts remove_files parameter for home dir purge.
#[test]
fn bl3105_delete_user_has_remove_files_param() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("remove_files: bool"),
        "accounts.rs delete_user must accept remove_files for home dir purge"
    );
}

/// BL3105: delete_user calls accountsservice DeleteUser via busctl.
#[test]
fn bl3105_delete_user_calls_accountsservice() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("DeleteUser") && src.contains("busctl_call"),
        "accounts.rs delete_user must call accountsservice DeleteUser"
    );
}

/// BL3105: accounts module create_user creates account via accountsservice.
#[test]
fn bl3105_accounts_create_user_exists() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub fn create_user("),
        "accounts.rs must expose create_user for account creation"
    );
}

/// BL3105: create_user passes is_admin as account type to accountsservice.
#[test]
fn bl3105_create_user_passes_account_type() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("CreateUser") && src.contains("is_admin"),
        "accounts.rs create_user must pass account type to accountsservice"
    );
}

/// BL3105: panels/mod.rs references users_motion for expand/collapse animation.
#[test]
fn bl3105_panels_references_users_motion() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("users_motion"),
        "panels/mod.rs must reference users_motion for expand/collapse"
    );
}

/// BL3105: panels/mod.rs tracks expanded user state for inline edit form.
#[test]
fn bl3105_panels_tracks_expanded_user() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("expanded") && src.contains("username"),
        "panels/mod.rs must track expanded user for inline edit form"
    );
}

/// BL3105: users_flow documents BL1840/BL1841/BL1842 account flows.
#[test]
fn bl3105_users_flow_documents_account_flows() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("BL1840") || src.contains("BL1841") || src.contains("BL1842"),
        "users_flow.rs must document account flow BL references"
    );
}

/// BL3105: users_flow write_avatar sets account avatar via accountsservice.
#[test]
fn bl3105_users_flow_write_avatar() {
    let src = include_str!("../src/panels/users_flow.rs");
    assert!(
        src.contains("write_avatar"),
        "users_flow.rs must have write_avatar for avatar persistence"
    );
}

/// BL3105: accounts set_avatar updates avatar via accountsservice SetIconFile.
#[test]
fn bl3105_accounts_set_avatar() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("SetIconFile") || src.contains("set_avatar"),
        "accounts.rs must update avatar via accountsservice SetIconFile"
    );
}

/// BL3105: accounts set_account_type changes admin status via accountsservice.
#[test]
fn bl3105_accounts_set_account_type() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub fn set_account_type("),
        "accounts.rs must expose set_account_type for admin toggle"
    );
}

/// BL3105: accounts set_real_name updates display name via accountsservice.
#[test]
fn bl3105_accounts_set_real_name() {
    let src = include_str!("../src/accounts.rs");
    assert!(
        src.contains("pub fn set_real_name("),
        "accounts.rs must expose set_real_name for name editing"
    );
}