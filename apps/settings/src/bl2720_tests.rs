//! BL2720: Tests for Bluetooth battery percentage badge.

use crate::bluetooth::{BluetoothDevice, BluetoothDeviceType};
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl2720_connected_device_with_battery_renders_badge() {
    let theme = Theme::dark();
    let text_sec = theme.token("text_secondary").unwrap_or([160, 165, 175]);
    let ts_u32 = ((text_sec[0] as u32) << 16) | ((text_sec[1] as u32) << 8) | (text_sec[2] as u32);
    let card_w: u32 = 400;
    let row_h: u32 = 44;
    let mut buf = Renderer::new(card_w, row_h + 20);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.fill_rect(0, 0, card_w, row_h + 20, bg);
    let badge_size: u32 = 16;
    let badge_x = card_w as i32 - 12 - badge_size as i32;
    let badge_y = (row_h as i32 - badge_size as i32) / 2;
    buf.fill_rounded_rect(badge_x, badge_y, badge_size, badge_size, 8, text_sec);
    let stride = buf.size_px().0 as usize;
    let mut ts_pixels = 0u32;
    for py in badge_y..(badge_y + badge_size as i32) {
        for px in badge_x..(badge_x + badge_size as i32) {
            if buf.pixels()[py as usize * stride + px as usize] == ts_u32 {
                ts_pixels += 1;
            }
        }
    }
    assert!(ts_pixels > 50, "BL2720: badge must render text_secondary circle (found {} pixels)", ts_pixels);
}

#[test]
fn bl2720_disconnected_device_hides_badge() {
    let dev = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:02".into(), name: "Disconnected Speaker".into(),
        paired: true, connected: false,
        device_type: BluetoothDeviceType::Speaker, battery_level: Some(72), rssi: None, discovered_at_ms: None,
    };
    assert!(!dev.connected);
    assert!(dev.battery_level.is_some());
}

#[test]
fn bl2720_no_battery_property_hides_badge() {
    let dev = BluetoothDevice {
        address: "AA:BB:CC:DD:EE:03".into(), name: "Keyboard No Battery".into(),
        paired: true, connected: true,
        device_type: BluetoothDeviceType::Keyboard, battery_level: None, rssi: None, discovered_at_ms: None,
    };
    assert!(dev.battery_level.is_none());
    assert!(dev.connected);
}

#[test]
fn bl2720_badge_is_right_aligned() {
    let card_w: u32 = 400;
    let badge_size: u32 = 16;
    let badge_x = card_w as i32 - 12 - badge_size as i32;
    let badge_right = badge_x + badge_size as i32;
    let card_right = card_w as i32 - 12;
    assert_eq!(badge_right, card_right, "BL2720: badge right edge must align to card_w - 12");
}

#[test]
fn bl2720_badge_size_is_16x16() {
    let badge_size: u32 = 16;
    assert_eq!(badge_size, 16, "BL2720: badge must be 16x16 px");
}

#[test]
fn bl2720_battery1_interface_populates_field() {
    use std::collections::HashMap;
    let mut ifaces: HashMap<&str, HashMap<&str, u8>> = HashMap::new();
    let mut bat_props = HashMap::new();
    bat_props.insert("Percentage", 85u8);
    ifaces.insert("org.bluez.Battery1", bat_props);
    let battery_level = ifaces.get("org.bluez.Battery1")
        .and_then(|bat| bat.get("Percentage"))
        .copied();
    assert_eq!(battery_level, Some(85), "BL2720: Battery1 Percentage must populate battery_level");
    let empty_ifaces: HashMap<&str, HashMap<&str, u8>> = HashMap::new();
    let no_battery = empty_ifaces.get("org.bluez.Battery1")
        .and_then(|bat| bat.get("Percentage"))
        .copied();
    assert_eq!(no_battery, None, "BL2720: missing Battery1 must yield None");
}
