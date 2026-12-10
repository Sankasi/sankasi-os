//! BL3489: Help app Network Troubleshooting topic tests.
//!
//! Verifies error code formatting, deep links, copy-to-clipboard button markers,
//! motion tokens, and font size constants per look-and-feel.md §7 and §9.

use super::*;

/// BL3489: Network Troubleshooting subtopic exists in the Troubleshooting category.
#[test]
fn bl3489_network_troubleshooting_topic_exists() {
    let troubleshooting = CATEGORIES
        .iter()
        .find(|c| c.name == "Troubleshooting")
        .expect("BL3489: Troubleshooting category must exist");
    let network = troubleshooting
        .subtopics
        .iter()
        .find(|s| s.title == "Network Troubleshooting");
    assert!(
        network.is_some(),
        "BL3489: Network Troubleshooting subtopic must exist"
    );
}

/// BL3489: Network Troubleshooting content addresses Wi-Fi not connecting.
#[test]
fn bl3489_content_addresses_wifi() {
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("Wi-Fi Not Connecting"),
        "BL3489: content must address Wi-Fi issues"
    );
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("Wi-Fi"),
        "BL3489: content must mention Wi-Fi"
    );
}

/// BL3489: Network Troubleshooting content addresses Ethernet undetected.
#[test]
fn bl3489_content_addresses_ethernet() {
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("Ethernet Undetected"),
        "BL3489: content must address Ethernet issues"
    );
}

/// BL3489: Network Troubleshooting content addresses VPN failures.
#[test]
fn bl3489_content_addresses_vpn() {
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("VPN Failures"),
        "BL3489: content must address VPN issues"
    );
}

/// BL3489: deep link points to settings://pane/network.
#[test]
fn bl3489_deep_link_is_settings_network() {
    assert_eq!(
        NETWORK_SETTINGS_DEEP_LINK, "settings://pane/network",
        "BL3489: deep link must be settings://pane/network"
    );
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("settings://pane/network"),
        "BL3489: content must contain the deep link"
    );
}

/// BL3489: error code font size is 12 px (caption per look-and-feel.md §7).
#[test]
fn bl3489_error_code_font_size_is_12px() {
    assert!(
        (ERROR_CODE_FONT_SIZE - 12.0).abs() < f32::EPSILON,
        "BL3489: error code font must be 12 px caption, got {}",
        ERROR_CODE_FONT_SIZE
    );
}

/// BL3489: copy button press feedback uses instant token (80 ms per look-and-feel.md §9).
#[test]
fn bl3489_copy_button_feedback_is_instant_80ms() {
    assert_eq!(
        COPY_BUTTON_FEEDBACK_MS, 80,
        "BL3489: copy button feedback must use instant token (80 ms)"
    );
}

/// BL3489: content contains error code markers for rendering.
#[test]
fn bl3489_content_has_error_code_markers() {
    let code_count = NETWORK_TROUBLESHOOTING_CONTENT.matches("[CODE:").count();
    assert!(
        code_count >= 6,
        "BL3489: content must have at least 6 error codes, found {}",
        code_count
    );
}

/// BL3489: content contains copy button markers next to error codes.
#[test]
fn bl3489_content_has_copy_buttons() {
    let copy_count = NETWORK_TROUBLESHOOTING_CONTENT.matches("[COPY]").count();
    assert!(
        copy_count >= 6,
        "BL3489: content must have copy buttons next to error codes, found {}",
        copy_count
    );
}

/// BL3489: error codes include NM-prefixed NetworkManager codes.
#[test]
fn bl3489_error_codes_are_network_manager_format() {
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("NM-802.11"),
        "BL3489: must include Wi-Fi association/auth error codes"
    );
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("NM-DHCP"),
        "BL3489: must include DHCP error code"
    );
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("NM-DEVICE"),
        "BL3489: must include device management error code"
    );
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.contains("NM-VPN"),
        "BL3489: must include VPN error codes"
    );
}

/// BL3489: Network Troubleshooting is searchable via the help index.
#[test]
fn bl3489_network_troubleshooting_is_searchable() {
    let index = build_search_index();
    let results = search_index(&index, "Wi-Fi");
    assert!(
        !results.is_empty(),
        "BL3489: searching 'Wi-Fi' must find Network Troubleshooting"
    );
    assert!(
        results.iter().any(|r| r.title == "Network Troubleshooting"),
        "BL3489: search results must include Network Troubleshooting topic"
    );
}

/// BL3489: Network Troubleshooting content is non-empty and substantial.
#[test]
fn bl3489_content_is_substantial() {
    assert!(
        NETWORK_TROUBLESHOOTING_CONTENT.len() > 500,
        "BL3489: content must be substantial (≥500 chars), got {}",
        NETWORK_TROUBLESHOOTING_CONTENT.len()
    );
}
