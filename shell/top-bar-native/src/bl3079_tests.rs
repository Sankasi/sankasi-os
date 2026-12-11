//! BL3079: Quick Settings Bluetooth panel — toggle switch 48×28 px, connected device
//! shows name + battery %, "More" link opens full Settings, toggle animates over
//! instant (80 ms), panel slide uses fast (140 ms).
use crate::control_center::*;
use crate::status_menu::{TOGGLE_H, TOGGLE_W};

/// BL3079 CORRECTED: the status toggle is the section 2.4 36 x 20 track in a 36 px row, not 48 x 28.
#[test]
fn bl3079_toggle_switch_is_the_spec_36x20() {
    assert_eq!(TOGGLE_W, 36.0, "look-and-feel 2.4: toggle width 36 px");
    assert_eq!(TOGGLE_H, 20.0, "look-and-feel 2.4: toggle height 20 px");
}

/// BL3079: connected device with battery shows "Connected · NN%" in subtitle.
#[test]
fn bl3079_connected_device_shows_name_and_battery() {
    let d = DetailData {
        bt_on: true,
        bt_devices: vec![BtDevice {
            mac: "AA:BB:CC:DD:EE:FF".into(),
            name: "WH-1000XM5".into(),
            connected: true,
            battery: Some(89),
        }],
        ..Default::default()
    };
    let rows = build_detail(Tile::Bluetooth, &d);
    let device_row = rows.iter().find(|r| r.label == "WH-1000XM5").expect("device row must exist");
    assert_eq!(
        device_row.sub, "Connected · 89%",
        "BL3079: connected device with battery must show 'Connected · NN%'"
    );
    assert!(device_row.current, "connected device must be marked current");
}

/// BL3079: connected device without battery shows just "Connected".
#[test]
fn bl3079_connected_device_without_battery_shows_connected_only() {
    let d = DetailData {
        bt_on: true,
        bt_devices: vec![BtDevice {
            mac: "11:22:33:44:55:66".into(),
            name: "Keyboard".into(),
            connected: true,
            battery: None,
        }],
        ..Default::default()
    };
    let rows = build_detail(Tile::Bluetooth, &d);
    let device_row = rows.iter().find(|r| r.label == "Keyboard").expect("device row must exist");
    assert_eq!(device_row.sub, "Connected", "no battery: subtitle must be just 'Connected'");
}

/// BL3079: paired-only device shows "Paired" subtitle.
#[test]
fn bl3079_paired_device_shows_paired_subtitle() {
    // BL5187: with nothing connected the first paired device reads "Paired · Not connected" (and a Reconnect row follows).
    // The plain "Paired" subtitle is what a paired-only device shows while another device is connected.
    let d = DetailData {
        bt_on: true,
        bt_devices: vec![
            BtDevice { mac: "11:22:33:44:55:66".into(), name: "Keyboard".into(), connected: true, battery: None },
            BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Old Speaker".into(), connected: false, battery: None },
        ],
        ..Default::default()
    };
    let rows = build_detail(Tile::Bluetooth, &d);
    let device_row = rows.iter().find(|r| r.label == "Old Speaker").expect("device row must exist");
    assert_eq!(device_row.sub, "Paired", "paired-only device must show 'Paired'");
    assert!(!device_row.current, "paired-only device must not be current");
}

/// BL3079: last row is "More" linking to Settings Bluetooth pane.
#[test]
fn bl3079_more_link_opens_settings_bluetooth() {
    let d = DetailData {
        bt_on: true,
        bt_devices: vec![BtDevice {
            mac: "AA:BB:CC:DD:EE:FF".into(),
            name: "Buds".into(),
            connected: true,
            battery: Some(50),
        }],
        ..Default::default()
    };
    let rows = build_detail(Tile::Bluetooth, &d);
    let last = rows.last().expect("detail must have at least one row");
    assert_eq!(last.label, "More", "BL3079: last row must be 'More'");
    assert_eq!(
        last.action,
        DetailAction::Settings("--bluetooth"),
        "BL3079: More must open Settings Bluetooth pane"
    );
}

/// BL3079: parse_bt_battery extracts percentage from bluetoothctl info output.
#[test]
fn bl3079_parse_bt_battery_extracts_percentage() {
    // Format: "Battery Percentage: 0x59 (89)"
    let info1 = "Device AA:BB:CC:DD:EE:FF\n\tName: WH-1000XM5\n\tBattery Percentage: 0x59 (89)\n";
    assert_eq!(parse_bt_battery(info1), Some(89));

    // Format: "Battery: 72%"
    let info2 = "Device AA:BB:CC:DD:EE:FF\n\tBattery: 72%\n";
    assert_eq!(parse_bt_battery(info2), Some(72));

    // No battery line
    let info3 = "Device AA:BB:CC:DD:EE:FF\n\tName: Keyboard\n\tConnected: yes\n";
    assert_eq!(parse_bt_battery(info3), None);

    // Edge: 0% and 100%
    assert_eq!(parse_bt_battery("\tBattery Percentage: 0x00 (0)"), Some(0));
    assert_eq!(parse_bt_battery("\tBattery: 100%"), Some(100));
}

/// BL3079: BtDevice struct carries the battery field.
#[test]
fn bl3079_bt_device_has_battery_field() {
    let dev = BtDevice {
        mac: "AA:BB:CC:DD:EE:FF".into(),
        name: "Test".into(),
        connected: true,
        battery: Some(42),
    };
    assert_eq!(dev.battery, Some(42));
    let dev_none = BtDevice {
        mac: "11:22:33:44:55:66".into(),
        name: "NoBat".into(),
        connected: false,
        battery: None,
    };
    assert_eq!(dev_none.battery, None);
}