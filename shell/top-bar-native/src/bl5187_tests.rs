//! BL5187: Control Centre recovery actions — accurate status with immediate
//! Wi-Fi retry, Bluetooth reconnect and audio output switch inside glass controls.
use crate::control_center::{build_detail, BtDevice, DetailAction, DetailData, OutputInfo, Tile};

#[test]
fn bl5187_wifi_retry_row_appears_when_on_but_no_networks() {
    let d = DetailData {
        wifi_on: true,
        networks: vec![], // radio on, no networks found
        ..Default::default()
    };
    let rows = build_detail(Tile::Wifi, &d);
    assert!(
        rows.iter().any(|r| matches!(r.action, DetailAction::WifiRetry)),
        "BL5187: Wi-Fi detail must offer a Retry connection row when on but no networks found"
    );
    let retry = rows.iter().find(|r| matches!(r.action, DetailAction::WifiRetry)).unwrap();
    assert_eq!(retry.label, "Retry connection");
}

#[test]
fn bl5187_wifi_retry_row_absent_when_networks_exist() {
    let d = DetailData {
        wifi_on: true,
        networks: vec![("Home".into(), 80, "WPA2".into(), true)],
        ..Default::default()
    };
    let rows = build_detail(Tile::Wifi, &d);
    assert!(
        !rows.iter().any(|r| matches!(r.action, DetailAction::WifiRetry)),
        "BL5187: Wi-Fi retry must not appear when networks are listed"
    );
}

#[test]
fn bl5187_bt_reconnect_row_appears_when_on_but_nothing_connected() {
    let d = DetailData {
        bt_on: true,
        bt_devices: vec![
            BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Buds".into(), connected: false, battery: None },
            BtDevice { mac: "11:22:33:44:55:66".into(), name: "Speaker".into(), connected: false, battery: None },
        ],
        ..Default::default()
    };
    let rows = build_detail(Tile::Bluetooth, &d);
    let reconnect = rows.iter().find(|r| matches!(r.action, DetailAction::BtReconnect { .. }));
    assert!(
        reconnect.is_some(),
        "BL5187: Bluetooth detail must offer a Reconnect row when on but nothing connected"
    );
    if let Some(r) = reconnect {
        if let DetailAction::BtReconnect { mac, name } = &r.action {
            assert_eq!(mac, "AA:BB:CC:DD:EE:FF", "reconnect targets the first paired device");
            assert_eq!(name, "Buds");
        }
    }
}

#[test]
fn bl5187_bt_reconnect_row_absent_when_device_connected() {
    let d = DetailData {
        bt_on: true,
        bt_devices: vec![
            BtDevice { mac: "AA:BB:CC:DD:EE:FF".into(), name: "Buds".into(), connected: true, battery: Some(80) },
        ],
        ..Default::default()
    };
    let rows = build_detail(Tile::Bluetooth, &d);
    assert!(
        !rows.iter().any(|r| matches!(r.action, DetailAction::BtReconnect { .. })),
        "BL5187: Bluetooth reconnect must not appear when a device is already connected"
    );
}

#[test]
fn bl5187_audio_output_switch_rows_appear_with_multiple_sinks() {
    let sink = |id: &str, name: &str, def: bool| crate::dbus::AudioSink {
        id: id.into(),
        name: name.into(),
        is_default: def,
        kind: crate::audio_devices::Kind::Speaker,
        latency_ms: None,
        rate_hz: None,
        usb: false,
        builtin: !def,
    };
    let d = DetailData {
        outputs: vec![OutputInfo { name: "DP-1".into(), primary: true, ..Default::default() }],
        audio_sinks: vec![sink("42", "Built-in Audio", true), sink("43", "USB Headphones", false)],
        ..Default::default()
    };
    let rows = build_detail(Tile::Display, &d);
    let switches: Vec<_> = rows
        .iter()
        .filter(|r| matches!(r.action, DetailAction::AudioOutputSwitch { .. }))
        .collect();
    assert_eq!(switches.len(), 2, "BL5187: each available sink gets a switch row");
    assert!(
        switches.iter().any(|r| r.current
            && matches!(&r.action, DetailAction::AudioOutputSwitch { id, .. } if id == "42")),
        "BL5187: the current default sink must be marked as current"
    );
}

#[test]
fn bl5187_audio_output_switch_rows_absent_with_single_sink() {
    let d = DetailData {
        outputs: vec![OutputInfo { name: "DP-1".into(), primary: true, ..Default::default() }],
        audio_sinks: vec![crate::dbus::AudioSink {
            id: "42".into(),
            name: "Built-in Audio".into(),
            is_default: true,
            kind: crate::audio_devices::Kind::Speaker,
            latency_ms: None,
            rate_hz: None,
            usb: false,
            builtin: true,
        }],
        ..Default::default()
    };
    let rows = build_detail(Tile::Display, &d);
    assert!(
        !rows.iter().any(|r| matches!(r.action, DetailAction::AudioOutputSwitch { .. })),
        "BL5187: output switch rows must not appear with only one sink (nothing to switch to)"
    );
}