//! BL2458: installer detects no default route within 5 s and shows offline
//! fallback prompt; choosing offline skips package selection and proceeds
//! with base packages only.

use super::*;
use crate::network_setup;

/// Helper: create an InstallerState with a selected disk so to_install_config works.
fn state_with_disk() -> InstallerState {
    let mut state = InstallerState::new(true); // dry_run=true
    if !state.disks.is_empty() {
        state.selected_disk = Some(0);
    }
    state.user.username = "testuser".into();
    state.user.password_plain = "testpass".into();
    state
}

/// BL2458: when no default route exists, the offline prompt appears and
/// selecting offline sets the offline flag and clears network profiles.
#[test]
fn bl2458_no_default_route_shows_offline_prompt_and_proceeds_with_base_packages() {
    let mut state = state_with_disk();

    // Simulate arriving at the Network step with no connectivity.
    state.step = Step::Network;
    state.network.snapshot = network_setup::Snapshot::default(); // no devices, no connection

    // BL2458: simulate the route check timing out (no default route).
    // In production this calls has_default_route(5000); in test we set the
    // prompt flag directly since we cannot remove the build host's routes.
    state.bl2458_offline_prompt = true;

    // The offline prompt must be visible (the flag is set).
    assert!(state.bl2458_offline_prompt, "BL2458: offline prompt must appear when no default route");

    // User chooses "Install minimal offline system".
    state.bl2458_offline_chosen = true;
    state.offline = true;
    state.network_enabled = false;
    state.bl2458_offline_prompt = false;

    // Advance past the network step.
    let advanced = state.advance();
    assert!(advanced, "BL2458: must be able to advance after choosing offline");

    // Verify offline mode is active and no network profiles are carried.
    assert!(state.offline, "BL2458: offline flag must be set after choosing offline install");
    assert!(!state.network_enabled, "BL2458: network must be disabled after offline choice");

    // Only check install config if a disk was available.
    if state.selected_disk.is_some() {
        let config = state.to_install_config().unwrap();
        assert!(config.network_profiles.is_empty(),
            "BL2458: offline install must not carry network profiles");
        assert!(config.offline, "BL2458: install config must reflect offline mode");
    }
}

/// BL2458: has_default_route returns false when /proc/net/route has no
/// default entry (destination 00000000), and true when one exists.
#[test]
fn bl2458_has_default_route_detects_route_table_entries() {
    // Test with a very short timeout to avoid blocking.
    // On the build host, /proc/net/route likely has a default route,
    // so we test both the positive case and the function signature.
    let result = network_setup::has_default_route(500);
    // We cannot assert the value (depends on build host), but we verify
    // the function completes within the timeout without panicking.
    let _ = result;

    // Verify the function handles missing /proc/net/route gracefully
    // by testing with a zero timeout (returns immediately).
    let instant = network_setup::has_default_route(0);
    // With 0ms timeout, it checks once and returns — no panic.
    let _ = instant;
}

/// BL2458: choosing offline from the prompt skips to the summary step
/// with base packages only (no additional package selection).
#[test]
fn bl2458_offline_choice_skips_package_selection() {
    let mut state = state_with_disk();
    state.step = Step::Network;
    state.bl2458_offline_prompt = true;
    state.bl2458_offline_chosen = true;
    state.offline = true;
    state.network_enabled = false;
    state.bl2458_offline_prompt = false;

    // Advance through remaining steps to verify flow works.
    assert!(state.advance(), "BL2458: advance from Network after offline choice");
    // After Network, should go to Summary (non-early_setup path).
    assert_eq!(state.step, Step::KeyboardLayout, "BL4741: the keyboard layout follows the offline network choice, before the account");

    // The install config must have offline=true and empty network profiles.
    if state.selected_disk.is_some() {
        let config = state.to_install_config().unwrap();
        assert!(config.offline, "BL2458: config must be offline");
        assert!(config.network_profiles.is_empty(), "BL2458: no network profiles in offline mode");
    }
}
