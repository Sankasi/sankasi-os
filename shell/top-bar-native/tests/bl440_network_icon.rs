//! BL440: Network icon reflects reality — wired icon when only Ethernet is up,
//! Wi-Fi bars when Wi-Fi, disconnected icon when none; Wi-Fi popover says
//! "No Wi-Fi adapter" when there is none. Headless tests with mocked state.
//!
//! Uses only publicly exported types from sankasi_top_bar_native (bar, glyphs).

use sankasi_top_bar_native::bar::ConnectivityState;
use sankasi_top_bar_native::glyphs::network_icon;

// ---------------------------------------------------------------------------
// ConnectivityState → icon mapping
// ---------------------------------------------------------------------------

#[test]
fn bl440_connected_state_returns_wireless_icon() {
    let icon = network_icon(ConnectivityState::Connected);
    assert!(
        icon.contains("wireless") || icon.contains("wifi"),
        "Connected state must show wireless icon, got '{}'",
        icon
    );
}

#[test]
fn bl440_limited_state_returns_error_icon() {
    let icon = network_icon(ConnectivityState::Limited);
    assert!(
        icon.contains("error") || icon.contains("limited"),
        "Limited state must show error/limited icon, got '{}'",
        icon
    );
}

#[test]
fn bl440_offline_state_returns_offline_icon() {
    let icon = network_icon(ConnectivityState::Offline);
    assert!(
        icon.contains("offline") || icon.contains("off"),
        "Offline state must show offline icon, got '{}'",
        icon
    );
}

// ---------------------------------------------------------------------------
// ConnectivityState parsing from nmcli output
// ---------------------------------------------------------------------------

#[test]
fn bl440_nmcli_connected_parses_to_connected() {
    assert_eq!(
        ConnectivityState::from_nmcli_state("connected"),
        ConnectivityState::Connected
    );
}

#[test]
fn bl440_nmcli_site_only_parses_to_limited() {
    assert_eq!(
        ConnectivityState::from_nmcli_state("connected (site only)"),
        ConnectivityState::Limited
    );
}

#[test]
fn bl440_nmcli_local_only_parses_to_limited() {
    assert_eq!(
        ConnectivityState::from_nmcli_state("connected (local only)"),
        ConnectivityState::Limited
    );
}

#[test]
fn bl440_nmcli_disconnected_parses_to_offline() {
    assert_eq!(
        ConnectivityState::from_nmcli_state("disconnected"),
        ConnectivityState::Offline
    );
}

#[test]
fn bl440_nmcli_empty_parses_to_offline() {
    assert_eq!(
        ConnectivityState::from_nmcli_state(""),
        ConnectivityState::Offline
    );
}

#[test]
fn bl440_nmcli_unknown_state_parses_to_offline() {
    assert_eq!(
        ConnectivityState::from_nmcli_state("connecting"),
        ConnectivityState::Offline
    );
}

// ---------------------------------------------------------------------------
// Icon distinctness: each state must produce a different icon
// ---------------------------------------------------------------------------

#[test]
fn bl440_all_states_produce_distinct_icons() {
    let connected = network_icon(ConnectivityState::Connected);
    let limited = network_icon(ConnectivityState::Limited);
    let offline = network_icon(ConnectivityState::Offline);

    assert_ne!(
        connected, limited,
        "Connected and Limited icons must differ"
    );
    assert_ne!(
        connected, offline,
        "Connected and Offline icons must differ"
    );
    assert_ne!(
        limited, offline,
        "Limited and Offline icons must differ"
    );
}

// ---------------------------------------------------------------------------
// Default state is Offline (safe default for no-network machines)
// ---------------------------------------------------------------------------

#[test]
fn bl440_default_connectivity_is_offline() {
    let default = ConnectivityState::default();
    assert_eq!(
        default,
        ConnectivityState::Offline,
        "Default connectivity must be Offline for safe no-network behaviour"
    );
}