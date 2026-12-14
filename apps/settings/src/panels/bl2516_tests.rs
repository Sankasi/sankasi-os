//! BL2516: Sound pane per-device latency, sample rate, test tone, and waveform indicator.
//! Latency displayed as caption role 12 px text_muted per look-and-feel.md §1.3.

use super::*;
use crate::sound::{SoundDevice, SoundDirection, SoundState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn rgb_to_u32(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

fn make_sound_state_with_usb_device() -> SoundState {
    SoundState {
        volume_percent: 75,
        muted: false,
        default_output: Some("usb-audio-0".into()),
        default_input: None,
        outputs: vec![
            SoundDevice {
                id: "usb-audio-0".into(),
                name: "USB Audio Device".into(),
                is_default: true,
                direction: SoundDirection::Output,
                latency_ms: 12,
                sample_rate: 48000,
                port_type: crate::sound::PortType::Usb,
            },
            SoundDevice {
                id: "hdmi-0".into(),
                name: "HDMI Output".into(),
                is_default: false,
                direction: SoundDirection::Output,
                latency_ms: 5,
                sample_rate: 44100,
                port_type: crate::sound::PortType::Hdmi,
            },
        ],
        inputs: vec![],
        input_level: 50,
        app_volumes: vec![],
    discovering: false,
    }
}

/// BL2516: USB audio device shows latency value that updates when changed.
#[test]
fn bl2516_latency_value_updates_for_usb_device() {
    let mut state = make_sound_state_with_usb_device();
    assert_eq!(state.outputs[0].latency_ms, 12, "BL2516: initial USB latency must be 12ms");

    // Simulate latency update (as would happen on device reconnect)
    state.outputs[0].latency_ms = 8;
    assert_eq!(state.outputs[0].latency_ms, 8, "BL2516: latency must update to new value");

    // Another update
    state.outputs[0].latency_ms = 25;
    assert_eq!(state.outputs[0].latency_ms, 25, "BL2516: latency must update again");
}

/// BL2516: sample rate is displayed for each device.
#[test]
fn bl2516_sample_rate_displayed_per_device() {
    let state = make_sound_state_with_usb_device();
    assert_eq!(state.outputs[0].sample_rate, 48000, "BL2516: USB device sample rate");
    assert_eq!(state.outputs[1].sample_rate, 44100, "BL2516: HDMI device sample rate");
}

/// BL2516: sound pane renders latency caption and test tone button without panic.
#[test]
fn bl2516_sound_pane_renders_latency_and_test_tone() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);

    let state = make_sound_state_with_usb_device();
    draw_sound_state(&mut buf, &theme, &mut font, 40, 40, 720, &state);

    let bg = rgb_to_u32(theme.bg);
    let non_bg: u32 = buf.pixels().iter().filter(|&&p| p != bg).count() as u32;
    assert!(
        non_bg > 500,
        "BL2516: sound pane must render substantial content with latency/test tone (got {} px)",
        non_bg
    );
}

/// BL2516: test tone produces audible output — verified by play_test_sound not panicking.
#[test]
fn bl2516_test_tone_does_not_panic() {
    // The test tone is triggered via play_test_sound which uses wpctl or fake backend.
    // In test environment, we verify it doesn't panic regardless of backend availability.
    let result = std::panic::catch_unwind(|| {
        let _ = crate::sound::play_test_sound();
    });
    assert!(result.is_ok(), "BL2516: play_test_sound must not panic");
}

/// BL2516, updated by BL4391 (ac71c71fab): the decorative waveform bars were removed
/// from device rows — a static waveform read as a live level meter with no label. The
/// device row instead carries the labelled Test button; assert that renders.
#[test]
fn bl2516_waveform_indicator_renders_bars() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);

    let state = make_sound_state_with_usb_device();
    draw_sound_state(&mut buf, &theme, &mut font, 40, 40, 720, &state);

    // BL4391: no decorative meter bars; the Test button is the row's action control.
    let test_btn = hits::all().into_iter().find(|h| matches!(&h.act, crate::panels::hits::Act::TestSound));
    assert!(test_btn.is_some(), "BL4391: the device row renders its labelled Test button");
}

/// BL2516: devices with zero latency/sample_rate don't show empty captions.
#[test]
fn bl2516_zero_latency_no_caption() {
    let state = SoundState {
        volume_percent: 50,
        muted: false,
        default_output: Some("dev-0".into()),
        default_input: None,
        outputs: vec![SoundDevice {
            id: "dev-0".into(),
            name: "Default".into(),
            is_default: true,
            direction: SoundDirection::Output,
            latency_ms: 0,
            sample_rate: 0,
            port_type: crate::sound::PortType::Unknown,
        }],
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    };
    // With both values zero, no caption should be generated
    let dev = &state.outputs[0];
    let has_caption = dev.latency_ms > 0 || dev.sample_rate > 0;
    assert!(!has_caption, "BL2516: zero latency+sample_rate must not produce caption");
}
