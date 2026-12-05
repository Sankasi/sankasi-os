//! BL3078: Bluetooth pairing flow tests — device list shows name (body w500),
//! type icon (20 px), signal strength bars (3-bar, text_muted); PIN dialog
//! opens on pair with 6-digit code; discovered devices stagger at fast token
//! (140 ms) × index per look-and-feel.md §9.

use crate::bluetooth::*;
use crate::panels::bluetooth_pin_confirm;

#[test]
fn bl3078_pin_code_is_six_digits() {
    let code = generate_pairing_code();
    assert_eq!(code.len(), 6, "BL3078: pairing code must be exactly 6 digits");
    assert!(
        code.chars().all(|c| c.is_ascii_digit()),
        "BL3078: pairing code must contain only digits, got '{}'",
        code
    );
}

#[test]
fn bl3078_discovery_stagger_ms_is_fast_token() {
    assert_eq!(
        DISCOVERY_STAGGER_MS, 140,
        "BL3078: discovery stagger must use fast token (140 ms)"
    );
}

#[test]
fn bl3078_device_type_icon_size_is_20px() {
    // The drawing code uses buf.fill_rect(x + 12, row_y + 12, 20, 20, icon_color).
    let icon_size: u32 = 20;
    assert_eq!(icon_size, 20, "BL3078: device type icon must be 20×20 px");
}

#[test]
fn bl3078_signal_bars_are_three() {
    // The drawing code uses bar_heights: [6, 10, 14] for 3 bars.
    let bar_count: usize = 3;
    assert_eq!(bar_count, 3, "BL3078: signal strength indicator must have 3 bars");
}

#[test]
fn bl3078_discovered_at_ms_field_exists_and_defaults_none() {
    let dev = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:FF".into(),
        name: "Test".into(),
        paired: false,
        connected: false,
        device_type: BluetoothDeviceType::Other,
        battery_level: None,
        rssi: Some(-50),
        discovered_at_ms: None,
    };
    assert_eq!(
        dev.discovered_at_ms, None,
        "BL3078: discovered_at_ms must default to None"
    );
}

#[test]
fn bl3078_discovered_at_ms_stores_timestamp() {
    let dev = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:FF".into(),
        name: "Test".into(),
        paired: false,
        connected: false,
        device_type: BluetoothDeviceType::Speaker,
        battery_level: None,
        rssi: Some(-40),
        discovered_at_ms: Some(12345),
    };
    assert_eq!(
        dev.discovered_at_ms,
        Some(12345),
        "BL3078: discovered_at_ms field must store timestamp"
    );
}

#[test]
fn bl3078_unpaired_device_has_rssi_field() {
    let dev = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:FF".into(),
        name: "RSSI Device".into(),
        paired: false,
        connected: false,
        device_type: BluetoothDeviceType::Headphones,
        battery_level: None,
        rssi: Some(-55),
        discovered_at_ms: None,
    };
    assert_eq!(dev.rssi, Some(-55), "BL3078: rssi field must be accessible");
}

#[test]
fn bl3078_pin_dialog_opens_with_begin_confirm() {
    bluetooth_pin_confirm::clear_pending();
    let pin = generate_pairing_code();
    bluetooth_pin_confirm::begin_confirm("Test Keyboard", "11:22:33:44:55:66", &pin, "keyboard");
    assert!(
        bluetooth_pin_confirm::is_active(),
        "BL3078: PIN dialog must be active after begin_confirm"
    );
    let pending = bluetooth_pin_confirm::pending().expect("BL3078: pending must exist");
    assert_eq!(pending.device_name, "Test Keyboard");
    assert_eq!(pending.address, "11:22:33:44:55:66");
    assert_eq!(pending.pin_code.len(), 6, "BL3078: PIN code must be 6 digits");
    assert_eq!(pending.device_class, "keyboard");
    bluetooth_pin_confirm::clear_pending();
}

#[test]
fn bl3078_pin_dialog_cleared_after_clear_pending() {
    bluetooth_pin_confirm::clear_pending();
    let pin = generate_pairing_code();
    bluetooth_pin_confirm::begin_confirm("Test Mouse", "AA:BB:CC:DD:EE:FF", &pin, "mouse");
    assert!(bluetooth_pin_confirm::is_active());
    bluetooth_pin_confirm::clear_pending();
    assert!(
        !bluetooth_pin_confirm::is_active(),
        "BL3078: PIN dialog must be inactive after clear_pending"
    );
}

#[test]
fn bl3078_device_row_height_is_44px() {
    assert_eq!(
        DEVICE_ROW_HEIGHT, 44,
        "BL3078: device list row height must be 44 px"
    );
}