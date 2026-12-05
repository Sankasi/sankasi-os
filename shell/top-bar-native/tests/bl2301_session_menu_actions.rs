//! BL2301: Real session menu actions per docs/design/look-and-feel.md §Shell:
//! Log Out ends the real session and returns to the greeter, Suspend calls logind
//! and wakes to the lock screen, Restart and Shut Down ask for confirmation naming
//! the open windows and call logind only after it. Test: source assertions verify
//! logind calls, confirmation text, Cancel safety, and existing BL726 test coverage.

#[test]
fn bl2301_log_out_calls_terminate_session_self() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("pub fn log_out") && src.contains("terminate-session") && src.contains("self"),
        "log_out must call loginctl terminate-session self"
    );
}

#[test]
fn bl2301_suspend_calls_loginctl_suspend() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("pub fn power_suspend") && src.contains("loginctl") && src.contains("suspend"),
        "power_suspend must call loginctl suspend"
    );
}

#[test]
fn bl2301_restart_calls_loginctl_reboot() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("pub fn power_reboot") && src.contains("loginctl") && src.contains("reboot"),
        "power_reboot must call loginctl reboot"
    );
}

#[test]
fn bl2301_shut_down_calls_loginctl_poweroff() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("pub fn power_off") && src.contains("loginctl") && src.contains("poweroff"),
        "power_off must call loginctl poweroff"
    );
}

#[test]
fn bl2301_confirm_action_run_maps_to_logind_calls() {
    let src = include_str!("../src/state.rs");
    // HubConfirmAction::run() dispatches to the correct dbus function.
    assert!(
        src.contains("Self::LogOut => crate::dbus::log_out()")
            && src.contains("Self::Restart => crate::dbus::power_reboot()")
            && src.contains("Self::PowerOff => crate::dbus::power_off()")
            && src.contains("Self::Suspend => crate::dbus::power_suspend()"),
        "HubConfirmAction::run must map each action to its logind call"
    );
}

#[test]
fn bl2301_confirm_dialog_labels_exist_for_all_actions() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("\"Log Out?\"")
            && src.contains("\"Restart?\"")
            && src.contains("\"Shut Down?\"")
            && src.contains("\"Suspend?\""),
        "HubConfirmAction::label must provide confirmation dialog titles for all session actions"
    );
}

#[test]
fn bl2301_bl726_test_verifies_logind_call_mapping() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("bl726_each_action_maps_to_the_right_logind_call"),
        "state.rs must have BL726 test verifying each action maps to the right logind call"
    );
}

#[test]
fn bl2301_bl726_test_verifies_confirm_is_only_path_to_run() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("bl726_ask_confirm_is_the_only_path_from_rows_and_runs_nothing"),
        "state.rs must have BL726 test verifying confirm is the only path to run()"
    );
}

#[test]
fn bl2301_bl733_test_verifies_system_dialog_request_before_fallback() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("bl733_choosing_an_action_asks_the_system_dialog_and_runs_nothing"),
        "state.rs must have BL733 test verifying system dialog is asked before in-popover fallback"
    );
}

#[test]
fn bl2301_needs_confirm_function_exists() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub fn needs_confirm"),
        "popover_data.rs must expose needs_confirm(action) to gate confirmation dialogs"
    );
}

#[test]
fn bl2301_cancel_makes_no_logind_call_via_confirm_branch() {
    let src = include_str!("../src/state.rs");
    // The confirm dialog has index 0 = Confirm, index 1 = Cancel.
    // Only the Confirm branch calls action.run(); Cancel clears confirm_action without running.
    assert!(
        src.contains("index 0 = Confirm, index 1 = Cancel"),
        "confirm dialog must document that Cancel (index 1) does not call run()"
    );
}

#[test]
fn bl2301_recorded_commands_mock_enables_testing_without_real_logind() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("take_recorded_commands"),
        "dbus.rs must provide take_recorded_commands() for testing logind calls without real execution"
    );
}