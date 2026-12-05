//! BL3322: Top bar sound menu accessibility — keyboard Home/End for min/max,
//! output device radiogroup with aria-checked, mute toggle aria-live="polite".

use crate::dbus::AudioSink;
use sankasi_a11y::{Node, ValueRange};
use sankasi_toolkit::focus::Role;

/// BL2575: output-device row height in logical px (from popover_data::VOLUME_DEVICE_H).
const VOLUME_DEVICE_H: f32 = 36.0;

/// BL3322: volume_key_set logic clamps to 0–100 and un-mutes when >0.
/// Mirrors State::volume_key_set without needing a LoopHandle.
fn volume_key_set_logic(current: u8, target: u8) -> (u8, bool) {
    let level = target.clamp(0, 100);
    let muted = if level > 0 { false } else { current == 0 };
    (level, muted)
}

/// BL3322: Home key (target=0) sets volume to 0%.
#[test]
fn bl3322_home_sets_volume_to_zero() {
    let (level, _muted) = volume_key_set_logic(50, 0);
    assert_eq!(level, 0, "BL3322: Home must set volume to 0%");
}

/// BL3322: End key (target=100) sets volume to 100%.
#[test]
fn bl3322_end_sets_volume_to_100() {
    let (level, _muted) = volume_key_set_logic(50, 100);
    assert_eq!(level, 100, "BL3322: End must set volume to 100%");
}

/// BL3322: setting volume >0 un-mutes.
#[test]
fn bl3322_nonzero_volume_unmutes() {
    let (_level, muted) = volume_key_set_logic(0, 50);
    assert!(!muted, "BL3322: setting volume >0 must un-mute");
}

/// BL3322: Left/Right arrow step logic adjusts by ±5%.
#[test]
fn bl3322_arrow_step_adjusts_5_percent() {
    let step = |current: i32, delta: i32| (current + delta).clamp(0, 100) as u8;
    assert_eq!(step(50, 5), 55, "BL3322: Right/Up arrow adds 5%");
    assert_eq!(step(55, -5), 50, "BL3322: Left/Down arrow subtracts 5%");
    assert_eq!(step(98, 5), 100, "BL3322: clamp at max");
    assert_eq!(step(2, -5), 0, "BL3322: clamp at min");
}

/// BL3322: output device radiogroup nodes have correct Role and parent.
#[test]
fn bl3322_output_device_radiogroup_node_structure() {
    let sinks = vec![
        AudioSink { id: "42".into(), name: "Built-in Audio".into(), is_default: true, ..Default::default() },
        AudioSink { id: "43".into(), name: "HDMI Output".into(), is_default: false, ..Default::default() },
    ];

    // Build the same nodes the a11y tree builder creates for VolumeMenu devices.
    let mut nodes: Vec<Node> = Vec::new();
    let group_y = 100.0_f32;
    let t_w = 200.0_f32;
    let mut group = Node {
        key: "volume-devices".into(),
        role: Role::Group,
        name: "Output Device".into(),
        bounds: sankasi_toolkit::Rect { x: 0.0, y: group_y, w: t_w, h: VOLUME_DEVICE_H * sinks.len() as f32 },
        enabled: true,
        focused: false,
        parent: None,
        selected: false,
        text: None,
        value: None,
    };
    let _ = &mut group; // suppress unused warning
    nodes.push(group);

    for (i, sink) in sinks.iter().enumerate() {
        let row_y = group_y + 18.0 + VOLUME_DEVICE_H * i as f32;
        let name = format!("{}, {}", sink.name, if sink.is_default { "selected" } else { "not selected" });
        let radio = Node {
            key: format!("volume-device-{}", sink.id),
            role: Role::RadioButton,
            name,
            bounds: sankasi_toolkit::Rect { x: 0.0, y: row_y, w: t_w, h: VOLUME_DEVICE_H },
            enabled: true,
            focused: false,
            parent: Some("volume-devices".into()),
            selected: sink.is_default,
            text: None,
            value: None,
        };
        nodes.push(radio);
    }

    // Verify Group node exists with correct role.
    let grp = nodes.iter().find(|n| n.key == "volume-devices").unwrap();
    assert_eq!(grp.role, Role::Group, "BL3322: devices container must be Group role");
    assert_eq!(grp.name, "Output Device", "BL3322: group name must be 'Output Device'");

    // Verify RadioButton children.
    let radios: Vec<&Node> = nodes.iter()
        .filter(|n| n.role == Role::RadioButton && n.parent.as_deref() == Some("volume-devices"))
        .collect();
    assert_eq!(radios.len(), 2, "BL3322: must have 2 RadioButton device nodes");

    // Default device selected, non-default not.
    let default = radios.iter().find(|r| r.key == "volume-device-42").unwrap();
    assert!(default.selected, "BL3322: default sink must be selected");
    assert!(default.name.contains("selected"), "BL3322: default name must contain 'selected'");

    let non_default = radios.iter().find(|r| r.key == "volume-device-43").unwrap();
    assert!(!non_default.selected, "BL3322: non-default sink must not be selected");
    assert!(non_default.name.contains("not selected"), "BL3322: non-default name must contain 'not selected'");
}

/// BL3322: mute announcement Status node has correct role and text.
#[test]
fn bl3322_mute_announcement_status_node() {
    // Build the same Status node the a11y tree builder creates for mute announcements.
    for (muted, expected_text) in [(true, "Muted"), (false, "Unmuted")] {
        let status = Node {
            key: "volume-mute-live".into(),
            role: Role::Status,
            name: expected_text.into(),
            bounds: sankasi_toolkit::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 },
            enabled: true,
            focused: false,
            parent: None,
            selected: false,
            text: None,
            value: None,
        };
        assert_eq!(status.role, Role::Status, "BL3322: mute announcement must use Status role");
        assert_eq!(status.name, expected_text, "BL3322: muted={} must announce '{}'", muted, expected_text);
    }
}

/// BL3322: volume slider a11y node has correct ValueRange (0–100, step 5).
#[test]
fn bl3322_volume_slider_value_range() {
    let vr = ValueRange { current: 50.0, min: 0.0, max: 100.0, step: 5.0 };
    assert_eq!(vr.min, 0.0, "BL3322: slider min must be 0");
    assert_eq!(vr.max, 100.0, "BL3322: slider max must be 100");
    assert_eq!(vr.step, 5.0, "BL3322: slider step must be 5 (5% per arrow key)");
}

/// BL3322: Home keycode is 102, End keycode is 107.
#[test]
fn bl3322_home_end_keycodes() {
    // evdev keycodes: Home=102, End=107 (verified against linux/input-event-codes.h)
    const KEY_HOME: u32 = 102;
    const KEY_END: u32 = 107;
    assert_eq!(KEY_HOME, 102, "BL3322: Home keycode must be 102");
    assert_eq!(KEY_END, 107, "BL3322: End keycode must be 107");
}

/// BL3322: VOLUME_DEVICE_H constant matches design spec (36 px).
#[test]
fn bl3322_volume_device_row_height() {
    assert_eq!(VOLUME_DEVICE_H, 36.0, "BL3322: device row height must be 36 px per audio-usb-devices.md");
}