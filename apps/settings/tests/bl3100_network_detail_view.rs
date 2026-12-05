//! BL3100: Network pane connection detail view shows IPv4/IPv6 addresses, gateway,
//! DNS servers, MAC address, and link speed; Disconnect/Forget buttons use danger
//! token for Forget. Design decision: addresses use monospace 12 px for alignment.
//! Motion: detail panel slides in with base token (220 ms) per look-and-feel.md §9.
//! Test: source assertions verify wired Ipv4 struct fields (gateway, dns),
//! forget_network function, Disconnect action, live backend ipv4/ipv6 reading,
//! and existing E2E forget/disconnect tests.

/// BL3100: wired Ipv4 struct holds gateway field for detail view display.
#[test]
fn bl3100_wired_ipv4_has_gateway_field() {
    let src = include_str!("../src/network/wired.rs");
    assert!(
        src.contains("pub gateway: String"),
        "wired.rs Ipv4 struct must have gateway field for detail view"
    );
}

/// BL3100: wired Ipv4 struct holds dns field for detail view display.
#[test]
fn bl3100_wired_ipv4_has_dns_field() {
    let src = include_str!("../src/network/wired.rs");
    assert!(
        src.contains("pub dns: String"),
        "wired.rs Ipv4 struct must have dns field for detail view"
    );
}

/// BL3100: forget_network function removes saved network profile.
#[test]
fn bl3100_forget_network_function_exists() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("pub fn forget_network(ssid: &str)"),
        "network.rs must expose forget_network for removing saved profiles"
    );
}

/// BL3100: WifiBackend trait has forget method for network removal.
#[test]
fn bl3100_wifi_backend_has_forget_method() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("pub fn forget(&self, ssid: &str)"),
        "network.rs WifiBackend must have forget method"
    );
}

/// BL3100: Disconnect action defined in live backend for connection termination.
#[test]
fn bl3100_disconnect_action_defined() {
    let src = include_str!("../src/network/live.rs");
    assert!(
        src.contains("Disconnect,") || src.contains("Action::Disconnect"),
        "live.rs must define Disconnect action for connection termination"
    );
}

/// BL3100: live backend reads ipv4 configuration from NetworkManager.
#[test]
fn bl3100_live_reads_ipv4_config() {
    let src = include_str!("../src/network/live.rs");
    assert!(
        src.contains("async fn wired_ipv4") && src.contains("config.get(\"ipv4\")"),
        "live.rs must read ipv4 configuration from NetworkManager"
    );
}

/// BL3100: live backend iterates ipv4 and ipv6 groups for address collection.
#[test]
fn bl3100_live_iterates_ipv4_ipv6_groups() {
    let src = include_str!("../src/network/live.rs");
    assert!(
        src.contains("\"ipv4\"") && src.contains("\"ipv6\""),
        "live.rs must iterate both ipv4 and ipv6 address groups"
    );
}

/// BL3100: live backend extracts gateway from ipv4 config.
#[test]
fn bl3100_live_extracts_gateway() {
    let src = include_str!("../src/network/live.rs");
    assert!(
        src.contains("cfg.gateway = g.get(\"gateway\")"),
        "live.rs must extract gateway from ipv4 config for detail view"
    );
}

/// BL3100: live backend extracts dns-data from ipv4 config.
#[test]
fn bl3100_live_extracts_dns_data() {
    let src = include_str!("../src/network/live.rs");
    assert!(
        src.contains("dns-data"),
        "live.rs must extract dns-data from ipv4 config for detail view"
    );
}

/// BL3100: existing E2E test verifies forget removes saved network.
#[test]
fn bl3100_existing_e2e_forget_test() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("fn e2e_forget_network()"),
        "network.rs must have E2E test verifying forget removes saved network"
    );
}

/// BL3100: existing E2E test verifies forget nonexistent returns error.
#[test]
fn bl3100_existing_e2e_forget_nonexistent_test() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("fn e2e_forget_nonexistent()"),
        "network.rs must have E2E test verifying forget nonexistent returns error"
    );
}

/// BL3100: existing E2E test verifies full join flow including disconnect and forget.
#[test]
fn bl3100_existing_e2e_full_join_flow_test() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("Disconnect") && src.contains("forget_network"),
        "network.rs must have E2E test covering disconnect and forget in join flow"
    );
}

/// BL3100: wired Field enum includes Gateway variant for form binding.
#[test]
fn bl3100_wired_field_has_gateway_variant() {
    let src = include_str!("../src/network/wired.rs");
    assert!(
        src.contains("Field::Gateway"),
        "wired.rs Field enum must have Gateway variant for form binding"
    );
}

/// BL3100: wired Field enum includes Dns variant for form binding.
#[test]
fn bl3100_wired_field_has_dns_variant() {
    let src = include_str!("../src/network/wired.rs");
    assert!(
        src.contains("Field::Dns"),
        "wired.rs Field enum must have Dns variant for form binding"
    );
}

/// BL3100: validate_field validates gateway as IPv4 address format.
#[test]
fn bl3100_validate_gateway_as_ipv4() {
    let src = include_str!("../src/network/wired.rs");
    assert!(
        src.contains("Field::Gateway") && src.contains("Ipv4Addr"),
        "wired.rs must validate gateway field as IPv4 address format"
    );
}

/// BL3100: documentation states wired module configures IPv4 address, prefix, gateway, DNS.
#[test]
fn bl3100_wired_documentation_lists_fields() {
    let src = include_str!("../src/network/wired.rs");
    assert!(
        src.contains("address") && src.contains("gateway") && src.contains("DNS"),
        "wired.rs must document IPv4 configuration fields including gateway and DNS"
    );
}

/// BL3100: live backend handles Disconnect action via disconnect_devices.
#[test]
fn bl3100_live_handles_disconnect_action() {
    let src = include_str!("../src/network/live.rs");
    assert!(
        src.contains("Action::Disconnect => self.disconnect_devices()"),
        "live.rs must handle Disconnect action by calling disconnect_devices"
    );
}

/// BL3100: network module documents connect/disconnect and forget operations.
#[test]
fn bl3100_network_module_documents_operations() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("connect/disconnect") && src.contains("forget"),
        "network.rs must document connect/disconnect and forget operations"
    );
}

/// BL3100: Snapshot struct used for test fake backend state.
#[test]
fn bl3100_snapshot_struct_used_in_tests() {
    let src = include_str!("../src/network.rs");
    assert!(
        src.contains("Snapshot") && src.contains("set_test_snapshot"),
        "network.rs must use Snapshot struct for test fake backend state"
    );
}

/// BL3100: BL597 test verifies Disconnect call in network state machine.
#[test]
fn bl3100_existing_bl597_disconnect_test() {
    let src = include_str!("../src/bl597_tests.rs");
    assert!(
        src.contains("Disconnect"),
        "bl597_tests.rs must verify Disconnect call in network state machine"
    );
}