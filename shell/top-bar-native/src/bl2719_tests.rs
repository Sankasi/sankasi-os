//! BL2719: an enterprise (802.1X) network in the bar opens the WPA-Enterprise dialog (apps/wifi-enterprise), as Settings does: from a row of the
//! Wi-Fi popover and from a row of the Control Center's Wi-Fi list. Other networks are left as they were.
use crate::control_center::{build_detail, is_enterprise_security, open_enterprise_dialog, DetailAction, DetailData, Tile, ENTERPRISE_OPENED};
use crate::popover_data as pd;

fn nets() -> Vec<(String, u8, String, bool)> {
    vec![
        ("Home".into(), 80, "WPA2".into(), true),
        ("Cafe".into(), 30, "--".into(), false),
        ("Corp".into(), 70, "WPA2 802.1X".into(), false),
        ("Campus".into(), 55, "WPA1 WPA2 802.1X".into(), false),
        ("JoinedCorp".into(), 60, "WPA2 802.1X".into(), true),
    ]
}

#[test]
fn bl2719_the_security_string_says_whether_a_network_is_enterprise() {
    assert!(is_enterprise_security("WPA2 802.1X"));
    assert!(is_enterprise_security("WPA1 WPA2 802.1X"));
    assert!(!is_enterprise_security("WPA2"));
    assert!(!is_enterprise_security("--"));
    assert!(!is_enterprise_security(""));
}

#[test]
fn bl2719_the_control_centre_list_marks_enterprise_networks_and_the_dialog_opens_with_the_ssid() {
    let d = DetailData { outputs: vec![], networks: nets(), wifi_on: true, bt_devices: vec![], bt_on: false, night: Default::default(), audio_sinks: vec![] };
    let rows = build_detail(Tile::Wifi, &d);
    let by = |name: &str| rows.iter().find(|r| r.label == name).expect(name);
    assert!(matches!(by("Corp").action, DetailAction::WifiNetwork { enterprise: true, connected: false, .. }));
    assert!(by("Corp").sub.starts_with("Enterprise, "), "the row says so: {}", by("Corp").sub);
    assert!(matches!(by("Home").action, DetailAction::WifiNetwork { enterprise: false, .. }));
    assert!(matches!(by("Cafe").action, DetailAction::WifiNetwork { enterprise: false, secured: false, .. }));
    ENTERPRISE_OPENED.with(|o| o.borrow_mut().clear());
    open_enterprise_dialog("Corp").unwrap();
    assert_eq!(ENTERPRISE_OPENED.with(|o| o.borrow().clone()), vec![("sankasi-wifi-enterprise".to_string(), vec!["--ssid".to_string(), "Corp".to_string()])]);
}

#[test]
fn bl2719_a_click_on_an_enterprise_row_of_the_wifi_popover_names_its_network_and_other_rows_name_none() {
    let n = nets();
    // connected first: Home, JoinedCorp, then the available ones in scan order: Cafe, Corp, Campus
    assert_eq!(pd::wifi_display_order(&n), vec![0, 4, 1, 2, 3]);
    let st = pd::wifi_state(true, true, false, n.len());
    let lay = pd::wifi_layout_with(st, 2, 3, false);
    assert_eq!(lay.rows.len(), 5);
    let mid = |i: usize| lay.rows[i] + pd::ROW_H / 2.0;
    assert_eq!(pd::enterprise_row_at(&n, &lay.rows, mid(3)).as_deref(), Some("Corp"), "the fourth row is Corp");
    assert_eq!(pd::enterprise_row_at(&n, &lay.rows, mid(4)).as_deref(), Some("Campus"));
    assert_eq!(pd::enterprise_row_at(&n, &lay.rows, mid(2)), None, "an open network is not enterprise");
    assert_eq!(pd::enterprise_row_at(&n, &lay.rows, mid(0)), None, "a joined WPA2 network is left alone");
    assert_eq!(pd::enterprise_row_at(&n, &lay.rows, mid(1)), None, "a joined enterprise network is not joined again");
    assert_eq!(pd::enterprise_row_at(&n, &lay.rows, lay.rows[0] - 4.0), None, "between rows nothing");
    // the popover's own click handler asks exactly this function and opens the dialog it names
    let src = include_str!("state.rs");
    // BL9858: the Tahoe menu's row activation checks the row's security the same way and opens the dialog for 802.1X
    let act = &src[src.find("pub(crate) fn wifi_menu_activate(").expect("the menu's activation")..];
    let act = &act[..act.find("\n    }\n").unwrap()];
    assert!(act.contains("crate::control_center::is_enterprise_security(&sec)") && act.contains("crate::control_center::open_enterprise_dialog(&ssid)"), "the popup click opens the dialog");
}
