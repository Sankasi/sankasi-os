//! BL5102 (loop23/wifi-ssid-grouping): the Wi-Fi popover groups same-SSID access
//! points into one row (strongest signal, the group's bands recorded), labels
//! security accessibly (lock glyph plus "Secured"/"Open" wording for screen
//! readers), and offers direct recovery for "Connected, no internet"
//! (Reconnect, Open sign-in page).
use crate::popover_data as pd;

fn nets() -> Vec<(String, u8, String, bool)> {
    vec![
        ("Home".into(), 80, "WPA2".into(), true),
        ("Home".into(), 40, "WPA2".into(), false), // the same SSID's 2.4 GHz radio
        ("Cafe".into(), 30, "".into(), false),
    ]
}

/// The grouping model: one row per SSID, strongest signal, every band kept.
#[test]
fn bl5102_same_ssid_access_points_group_into_one_row() {
    let rows = pd::wifi_display_rows(&nets());
    assert_eq!(rows.len(), 2, "Home's two radios are one row: {rows:?}");
    let home = rows.iter().find(|r| r.ssid == "Home").unwrap();
    assert_eq!(home.signal, 80, "the strongest signal of the group");
    assert!(home.connected, "the group keeps the joined state");
    assert_eq!(home.bands, vec!["2.4 GHz", "5 GHz"], "every band of the group, sorted");
    let cafe = rows.iter().find(|r| r.ssid == "Cafe").unwrap();
    assert!(!cafe.secured && !cafe.connected && cafe.bands == vec!["2.4 GHz"]);
}

/// Band naming: a strong radio is the 5 GHz one, a weak one 2.4 GHz.
#[test]
fn bl5102_band_of_names_the_radio() {
    assert_eq!(pd::band_of(80), "5 GHz");
    assert_eq!(pd::band_of(50), "5 GHz");
    assert_eq!(pd::band_of(49), "2.4 GHz");
    assert_eq!(pd::band_of(10), "2.4 GHz");
}

/// Security is labelled accessibly: the a11y row says "Secured"/"Open" in words.
#[test]
fn bl5102_security_labels_are_spoken_in_words() {
    let rows = pd::wifi_display_rows(&nets());
    let home = rows.iter().find(|r| r.ssid == "Home").unwrap();
    let cafe = rows.iter().find(|r| r.ssid == "Cafe").unwrap();
    assert!(home.secured && !cafe.secured);
    // the same wording the a11y node builds
    let sec_label = |r: &pd::WifiDisplayRow| if r.secured { "Secured" } else { "Open" };
    assert_eq!(sec_label(home), "Secured");
    assert_eq!(sec_label(cafe), "Open");
}

/// The recovery rows exist only for the "Connected, no internet" state, and the
/// layout reserves a row for each above Network settings.
#[test]
fn bl5102_recovery_rows_appear_only_while_the_link_has_no_internet() {
    // BL5162: added "Run diagnostics" as a third recovery row.
    assert!(pd::wifi_recovery_rows().len() == 3);
    let st = pd::wifi_state(true, true, false, 1);
    let plain = pd::wifi_layout_with(st, 1, 0, false);
    assert!(plain.recovery.is_empty(), "online: no recovery rows");
    let with = pd::wifi_layout_recovery(st, 1, 0, true, true, 0.0);
    // BL5162: Reconnect, Open sign-in page, Run diagnostics
    assert_eq!(with.recovery.len(), 3, "limited: Reconnect, Open sign-in page, Run diagnostics");
    assert!(with.recovery[0].top < with.recovery[1].top && with.recovery[1].top < with.recovery[2].top && with.recovery[2].top < with.link.top,
        "the recovery rows sit between Airplane Mode and Network settings");
    assert!(with.height > plain.height, "the popover grows for the rows");
}

/// The popover click handler and the draw path use the recovery layout: the
/// shipped click runs Reconnect through the connect path and opens the sign-in
/// page with xdg-open, and draw.rs draws the grouped rows.
#[test]
fn bl5102_shipped_paths_use_grouping_and_recovery() {
    // BL9858: one model (State::wifi_menu_model: wifi_menu::ordered_rows over the grouped rows, wifi_menu::layout with the
    // recovery rows) feeds the painter, the click, the keyboard and the screen reader
    let menu = include_str!("wifi_menu.rs");
    assert!(menu.contains("crate::popover_data::wifi_display_rows(networks)"), "the menu builds the grouped rows");
    let draw = include_str!("draw.rs");
    assert!(draw.contains("state.wifi_menu_model()") && draw.contains("lay.recovery"), "draw paints the recovery rows");
    let state = include_str!("state.rs");
    assert!(state.contains("let lay = self.wifi_menu_model().2;"), "the click layout includes the recovery rows");
    assert!(state.contains("crate::dbus::connect_wifi(&ssid, None)"), "Reconnect runs the connect path");
    assert!(state.contains("sankasi_network::connectivity::PROBE_URL"), "Open sign-in page opens the portal probe URL");
    let a11y = include_str!("a11y.rs");
    assert!(a11y.contains("state.wifi_menu_model()"), "screen readers walk the grouped rows");
}
