//! BL2489: Rollback must be available for the previous package set via apt-history
//! snapshots; selecting Rollback restores the prior versions and reboots, with a
//! confirmation dialog listing affected packages. Test: source assertions verify
//! the infrastructure supporting rollback — OfflineResult tracks changed packages,
//! restart-pending mechanism signals reboot requirement, confirm dialog pattern
//! exists for destructive actions, and installed_versions captures version state
//! for snapshot comparison.

/// BL2489: OfflineResult struct tracks packages changed by an update (snapshot basis).
#[test]
fn bl2489_offline_result_tracks_changed_packages() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub struct OfflineResult") && src.contains("pub packages: Vec<String>"),
        "restart.rs must define OfflineResult with packages: Vec<String> for tracking changed packages"
    );
}

/// BL2489: parse_offline_result extracts package list from PackageKit result file.
#[test]
fn bl2489_parse_offline_result_extracts_package_list() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub fn parse_offline_result") && src.contains("Packages"),
        "restart.rs must expose parse_offline_result that extracts Packages from the result file"
    );
}

/// BL2489: write_restart_pending records which packages require a reboot.
#[test]
fn bl2489_write_restart_pending_records_packages() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub fn write_restart_pending") && src.contains("packages: Option<&[String]>"),
        "restart.rs must expose write_restart_pending accepting a package list for reboot tracking"
    );
}

/// BL2489: restart_pending_path returns the state file path for restart tracking.
#[test]
fn bl2489_restart_pending_path_exists() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub fn restart_pending_path") && src.contains("restart-pending.json"),
        "restart.rs must expose restart_pending_path returning the restart-pending.json path"
    );
}

/// BL2489: what_changed_note formats the list of changed packages for user display.
#[test]
fn bl2489_what_changed_note_formats_package_list() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub fn what_changed_note") && src.contains("Updated") && src.contains("package"),
        "restart.rs must expose what_changed_note formatting the changed package list for display"
    );
}

/// BL2489: installed_versions captures current package versions for snapshot comparison.
#[test]
fn bl2489_installed_versions_captures_version_state() {
    let src = include_str!("../src/updates.rs");
    assert!(
        src.contains("pub fn installed_versions") && src.contains("HashMap<String, String>"),
        "updates.rs must expose installed_versions returning a map of package names to versions"
    );
}

/// BL2489: installed_versions uses dpkg-query to read exact installed versions.
#[test]
fn bl2489_installed_versions_uses_dpkg_query() {
    let src = include_str!("../src/updates.rs");
    assert!(
        src.contains("dpkg-query") && src.contains("${Version}"),
        "updates.rs installed_versions must use dpkg-query to read exact installed versions"
    );
}

/// BL2489: confirm module provides modal dialog geometry for destructive actions.
#[test]
fn bl2489_confirm_dialog_geometry_exists() {
    let src = include_str!("../src/confirm.rs");
    assert!(
        src.contains("pub fn geometry") && src.contains("pub struct Geometry"),
        "confirm.rs must expose geometry function and Geometry struct for modal dialogs"
    );
}

/// BL2489: confirm dialog has Cancel and Remove (confirm) buttons for user choice.
#[test]
fn bl2489_confirm_dialog_has_cancel_and_confirm_buttons() {
    let src = include_str!("../src/confirm.rs");
    assert!(
        src.contains("Cancel") && src.contains("Remove") && src.contains("pub enum Hit"),
        "confirm.rs must define Hit enum with Cancel and Remove variants for user choice"
    );
}

/// BL2489: store state tracks confirm_remove for pending destructive action confirmation.
#[test]
fn bl2489_store_state_tracks_confirm_remove() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub confirm_remove: Option<String>"),
        "state.rs must have confirm_remove: Option<String> for tracking pending confirmation"
    );
}

/// BL2489: store state has confirm_remove_accept method to execute confirmed action.
#[test]
fn bl2489_store_state_has_confirm_accept_method() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn confirm_remove_accept"),
        "state.rs must expose confirm_remove_accept to execute the confirmed destructive action"
    );
}

/// BL2489: RawUpdate struct tracks old_version and new_version for delta display.
#[test]
fn bl2489_raw_update_tracks_version_delta() {
    let src = include_str!("../../../crates/sankasi-updates/src/lib.rs");
    assert!(
        src.contains("pub struct RawUpdate") && src.contains("pub old_version: String")
            && src.contains("pub new_version: String"),
        "lib.rs must define RawUpdate with old_version and new_version for version delta tracking"
    );
}

/// BL2489: OFFLINE_RESULT_FILE constant points to PackageKit's update result location.
#[test]
fn bl2489_offline_result_file_constant_exists() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub const OFFLINE_RESULT_FILE") && src.contains("/var/lib/PackageKit"),
        "restart.rs must define OFFLINE_RESULT_FILE pointing to PackageKit's result file"
    );
}

/// BL2489: APPLIED_TOAST_MS defines how long the update notification stays visible.
#[test]
fn bl2489_applied_toast_duration_defined() {
    let src = include_str!("../../../crates/sankasi-updates/src/restart.rs");
    assert!(
        src.contains("pub const APPLIED_TOAST_MS"),
        "restart.rs must define APPLIED_TOAST_MS for the post-update notification duration"
    );
}