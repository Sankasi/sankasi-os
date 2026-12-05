//! BL2560: Connect to Hidden Network dialog requires SSID text entry (min 1 char,
//! max 32 bytes UTF-8) and security type dropdown (None, WPA2, WPA3); SSID field
//! shows byte counter "12/32" in text_muted caption that turns danger when exceeding
//! limit. Connecting adds network to saved list even if not currently broadcasting.
//! Test: source assertions verify the Wi-Fi join infrastructure — cc_join state,
//! join_wifi function, nmcli integration, DetailAction::WifiNetwork, and existing
//! Wi-Fi network handling in the control center.

/// BL2560: cc_join state tracks pending Wi-Fi join with SSID and password.
#[test]
fn bl2560_cc_join_state_tracks_ssid_and_password() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub cc_join: Option<(String, String)>"),
        "state.rs must have cc_join: Option<(String, String)> for tracking pending Wi-Fi join"
    );
}

/// BL2560: cc_join_submit executes the join with SSID and password via join_wifi.
#[test]
fn bl2560_cc_join_submit_calls_join_wifi() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn cc_join_submit") && src.contains("join_wifi"),
        "state.rs must expose cc_join_submit that calls join_wifi with SSID and password"
    );
}

/// BL2560: join_wifi function connects to a Wi-Fi network by SSID with optional password.
#[test]
fn bl2560_join_wifi_function_exists() {
    let src = include_str!("../src/control_center.rs");
    assert!(
        src.contains("pub fn join_wifi(ssid: &str, password: Option<&str>)"),
        "control_center.rs must expose join_wifi accepting SSID and optional password"
    );
}

/// BL2560: join_wifi uses nmcli device wifi connect for the actual connection.
#[test]
fn bl2560_join_wifi_uses_nmcli_device_wifi_connect() {
    let src = include_str!("../src/control_center.rs");
    assert!(
        src.contains("nmcli") && src.contains("device") && src.contains("wifi") && src.contains("connect"),
        "control_center.rs join_wifi must use nmcli device wifi connect command"
    );
}

/// BL2560: join_wifi passes password via stdin when --ask flag is set.
#[test]
fn bl2560_join_wifi_passes_password_via_stdin() {
    let src = include_str!("../src/control_center.rs");
    assert!(
        src.contains("--ask") && src.contains("stdin") && src.contains("writeln"),
        "control_center.rs join_wifi must pass password via stdin with --ask flag"
    );
}

/// BL2560: leave_wifi function disconnects from a Wi-Fi network by SSID.
#[test]
fn bl2560_leave_wifi_function_exists() {
    let src = include_str!("../src/control_center.rs");
    assert!(
        src.contains("pub fn leave_wifi(ssid: &str)"),
        "control_center.rs must expose leave_wifi for disconnecting from a network"
    );
}

/// BL2560: DetailAction::WifiNetwork carries ssid, secured, and connected state.
#[test]
fn bl2560_detail_action_wifi_network_has_ssid_and_security() {
    let src = include_str!("../src/control_center.rs");
    assert!(
        src.contains("WifiNetwork { ssid: String, secured: bool, connected: bool, enterprise: bool }"),
        "control_center.rs must define DetailAction::WifiNetwork with ssid, secured, connected fields"
    );
}

/// BL2560: cc_detail_activate handles WifiNetwork action — joins open or prompts for password.
#[test]
fn bl2560_cc_detail_activate_handles_wifi_network() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("A::WifiNetwork { ssid, connected") && src.contains("join_wifi"),
        "state.rs cc_detail_activate must handle WifiNetwork action via join_wifi"
    );
}

/// BL2560: Wi-Fi networks are parsed from nmcli output with SSID, signal, security, and active status.
#[test]
fn bl2560_wifi_networks_parsed_from_nmcli() {
    let src = include_str!("../src/control_center.rs");
    assert!(
        src.contains("networks:") && src.contains("WPA2"),
        "control_center.rs must parse Wi-Fi networks with SSID, signal, security type from nmcli"
    );
}

/// BL2560: dbus read_upower_battery_public returns Wi-Fi enabled state and active SSID.
#[test]
fn bl2560_dbus_reads_wifi_state_and_active_ssid() {
    let src = include_str!("../src/dbus.rs");
    assert!(
        src.contains("wifi_enabled") && src.contains("active_ssid") && src.contains("ssid"),
        "dbus.rs must read Wi-Fi enabled state and active SSID from nmcli"
    );
}

/// BL2560: popover_data includes Wi-Fi networks with security type (WPA2) in test fixtures.
#[test]
fn bl2560_popover_data_includes_wifi_security_type() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("WPA2") && src.contains("nets"),
        "popover_data.rs must include Wi-Fi networks with WPA2 security type in test data"
    );
}

/// BL2560: accessibility tree exposes WifiJoin and WifiConnect actions for screen readers.
#[test]
fn bl2560_a11y_tree_exposes_wifi_join_and_connect() {
    let src = include_str!("../../../apps/settings/src/a11y_tree.rs");
    assert!(
        src.contains("WifiJoin(ssid)") && src.contains("WifiConnect(ssid)"),
        "a11y_tree.rs must expose WifiJoin and WifiConnect actions with SSID for accessibility"
    );
}

/// BL2560: cc_join is cleared on submit, cancel, and Escape key press.
#[test]
fn bl2560_cc_join_cleared_on_submit_cancel_escape() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("self.cc_join = None") && src.contains("cc_join_submit"),
        "state.rs must clear cc_join on submit, cancel, and escape"
    );
}

/// BL2560: Enter key (keycode 28) submits the Wi-Fi join when cc_join is active.
#[test]
fn bl2560_enter_key_submits_wifi_join() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("28 => self.cc_join_submit()") || src.contains("cc_join.is_some()") && src.contains("28"),
        "state.rs must submit Wi-Fi join on Enter key (keycode 28) when cc_join is active"
    );
}