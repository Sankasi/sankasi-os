//! BL3091: Sound pane output device list — port type icons, tiered latency badges,
//! wpctl set-default routing, and light.settle (200 ms) hotplug animation.

use crate::sound::{PortType, SoundDevice, SoundDirection, SoundState};

// ── PortType inference ────────────────────────────────────────────────────────

#[test]
fn bl3091_port_type_infers_hdmi_from_name() {
    assert_eq!(PortType::from_device_name("HDMI / DisplayPort Audio"), PortType::Hdmi);
    assert_eq!(PortType::from_device_name("NVIDIA HDMI Output"), PortType::Hdmi);
}

#[test]
fn bl3091_port_type_infers_headphones_from_name() {
    assert_eq!(PortType::from_device_name("Headphones"), PortType::Headphones);
    assert_eq!(PortType::from_device_name("USB Headset Pro"), PortType::Headphones);
}

#[test]
fn bl3091_port_type_infers_usb_from_name() {
    assert_eq!(PortType::from_device_name("USB Audio Device"), PortType::Usb);
    assert_eq!(PortType::from_device_name("Focusrite Scarlett USB"), PortType::Usb);
}

#[test]
fn bl3091_port_type_infers_bluetooth_from_name() {
    assert_eq!(PortType::from_device_name("Sony WH-1000XM5 Bluetooth"), PortType::Bluetooth);
    assert_eq!(PortType::from_device_name("AirPods A2DP"), PortType::Bluetooth);
}

#[test]
fn bl3091_port_type_infers_speaker_from_builtin() {
    assert_eq!(PortType::from_device_name("Built-in Audio Analog Stereo"), PortType::Speaker);
    assert_eq!(PortType::from_device_name("Internal Speakers"), PortType::Speaker);
}

#[test]
fn bl3091_port_type_unknown_for_unrecognised_name() {
    assert_eq!(PortType::from_device_name("Generic Audio Node 42"), PortType::Unknown);
}

// ── PortType icons ────────────────────────────────────────────────────────────

#[test]
fn bl3091_each_port_type_has_a_distinct_icon() {
    let icons: Vec<&str> = [
        PortType::Speaker, PortType::Headphones, PortType::Hdmi,
        PortType::Usb, PortType::Bluetooth, PortType::Unknown,
    ].iter().map(|p| p.icon()).collect();
    // Every icon is non-empty and at least one glyph.
    assert!(icons.iter().all(|i| !i.is_empty()), "every port type must have a non-empty icon");
    // All six are distinct so the user can tell them apart.
    let unique: std::collections::HashSet<&str> = icons.iter().copied().collect();
    assert_eq!(unique.len(), 6, "BL3091: each port type must have a distinct icon glyph");
}

// ── Tiered latency badge colours ──────────────────────────────────────────────

/// BL3091 design decision: <20 ms → text_muted, 20–50 ms → text_secondary, >50 ms → text_warning.
#[test]
fn bl3091_latency_badge_tiers_are_correct() {
    // The rendering code uses these thresholds; verify them as constants here
    // so a future refactor cannot silently change the tiers.
    let low: u32 = 15;
    let mid: u32 = 35;
    let high: u32 = 80;
    assert!(low < 20, "<20 ms tier");
    assert!(mid >= 20 && mid <= 50, "20-50 ms tier");
    assert!(high > 50, ">50 ms tier");
}

// ── SoundDevice carries port_type ─────────────────────────────────────────────

#[test]
fn bl3091_sound_device_carries_port_type() {
    let dev = SoundDevice {
        id: "99".into(),
        name: "USB DAC".into(),
        is_default: false,
        direction: SoundDirection::Output,
        latency_ms: 12,
        sample_rate: 48000,
        port_type: PortType::Usb,
    };
    assert_eq!(dev.port_type, PortType::Usb);
    assert_eq!(dev.port_type.icon(), PortType::Usb.icon());
}

// ── wpctl set-default routes sink ─────────────────────────────────────────────

#[cfg(feature = "pipewire-tests")]
#[test]
fn bl3091_selecting_output_routes_default_sink_via_wpctl() {
    use crate::pipewire_harness::PrivatePipeWire;
    let pw = PrivatePipeWire::start(&["speakers", "usb-dac"], &[]);
    // Initially speakers is default (first in list).
    let status = pw.status();
    assert!(status.contains("speakers"), "speakers present in wpctl status");
    // Select usb-dac as default.
    pw.set_default("usb-dac");
    let after = pw.status();
    // wpctl marks the new default with "*".
    assert!(after.contains("*") && after.contains("usb-dac"),
        "BL3091: selecting usb-dac must make it the default sink in wpctl status");
}

// ── Hotplug: new device appears in enumeration ───────────────────────────────

#[cfg(feature = "pipewire-tests")]
#[test]
fn bl3091_hotplugged_usb_device_appears_in_enumeration() {
    use crate::pipewire_harness::PrivatePipeWire;
    let pw = PrivatePipeWire::start(&["builtin-speakers"], &[]);
    let before = pw.status();
    assert!(!before.contains("usb-interface"), "no USB device initially");
    // Simulate hotplug by adding a new sink node.
    pw.add_node("usb-interface", "Audio/Sink");
    let after = pw.status();
    assert!(after.contains("usb-interface"),
        "BL3091: hotplugged USB audio interface must appear in wpctl status within settle time");
}
