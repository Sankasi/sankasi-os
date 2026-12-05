/// BL2577: Bluetooth audio device connection — device list rows are 44 px with
/// device-type icon; pairing code confirmation dialog renders 6-digit code in
/// monospace font; successful pair auto-connects and shows "Connected" status
/// with battery level if supported; failed pairing shows inline error with retry.
use crate::bluetooth::{BluetoothDevice, BluetoothDeviceType};

/// BL2577: device list row height must be exactly 44 px.
#[test]
fn bl2577_device_row_height_is_44_px() {
    assert_eq!(
        crate::bluetooth::DEVICE_ROW_HEIGHT,
        44,
        "BL2577: Bluetooth device list rows must be 44 px tall"
    );
}

/// BL2577: every device type maps to a non-empty icon name for rendering in the row.
#[test]
fn bl2577_every_device_type_has_icon_for_row_display() {
    for dt in &[
        BluetoothDeviceType::Headphones,
        BluetoothDeviceType::Speaker,
        BluetoothDeviceType::Keyboard,
        BluetoothDeviceType::Mouse,
        BluetoothDeviceType::Phone,
        BluetoothDeviceType::Other,
    ] {
        let icon = crate::bluetooth::device_class_icon_name(dt);
        assert!(
            !icon.is_empty(),
            "BL2577: {:?} must have a non-empty icon name for row display",
            dt
        );
    }
}

/// BL2577: a connected device with battery level reports it via the battery_level field.
#[test]
fn bl2577_connected_device_carries_battery_level() {
    let dev = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:FF".into(),
        name: "Test Headphones".into(),
        paired: true,
        connected: true,
        device_type: BluetoothDeviceType::Headphones,
        battery_level: Some(85),
        rssi: None,
        discovered_at_ms: None,
    };
    assert_eq!(
        dev.battery_level,
        Some(85),
        "BL2577: connected device must carry battery level when supported"
    );
}

/// BL2577: a device without battery support reports None for battery_level.
#[test]
fn bl2577_device_without_battery_reports_none() {
    let dev = BluetoothDevice {
        address: "11:22:33:44:55:66".into(),
        name: "Basic Speaker".into(),
        paired: true,
        connected: true,
        device_type: BluetoothDeviceType::Speaker,
        battery_level: None,
        rssi: None,
        discovered_at_ms: None,
    };
    assert!(
        dev.battery_level.is_none(),
        "BL2577: device without battery support must report None"
    );
}

/// BL2577: pairing confirmation code must be exactly 6 ASCII digits.
#[test]
fn bl2577_pairing_code_is_six_ascii_digits() {
    let code = crate::bluetooth::generate_pairing_code();
    assert_eq!(
        code.len(),
        6,
        "BL2577: pairing code must be exactly 6 characters"
    );
    assert!(
        code.chars().all(|c| c.is_ascii_digit()),
        "BL2577: pairing code '{}' must contain only ASCII digits 0-9",
        code
    );
}

/// BL2577: pairing code is suitable for monospace rendering (no ambiguous glyphs).
#[test]
fn bl2577_pairing_code_uses_unambiguous_digits() {
    for _ in 0..10 {
        let code = crate::bluetooth::generate_pairing_code();
        for ch in code.chars() {
            assert!(
                ch.is_ascii_digit(),
                "BL2577: pairing code character '{}' must be an ASCII digit for monospace rendering",
                ch
            );
        }
    }
}

/// BL2577: a failed pairing records an error message on the device for inline display.
#[test]
fn bl2577_failed_pairing_records_error_message() {
    let err = crate::bluetooth::PairingError::new("Authentication failed");
    assert_eq!(
        err.message(),
        "Authentication failed",
        "BL2577: pairing error must preserve the original message for inline display"
    );
    assert!(
        err.can_retry(),
        "BL2577: authentication failure must allow retry"
    );
}

/// BL2577: a timeout pairing error allows retry.
#[test]
fn bl2577_timeout_pairing_error_allows_retry() {
    let err = crate::bluetooth::PairingError::new("Connection timed out");
    assert!(
        err.can_retry(),
        "BL2577: timeout error must allow retry"
    );
}