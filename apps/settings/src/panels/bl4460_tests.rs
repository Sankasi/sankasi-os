//! BL4460 (core/settings-scrolling, P1): prevent long device labels from truncating
//! in the Sound pane's device rows. Source: design core review, build g846f12023f.
//!
//! The Sound device row's name column must be wide enough that realistic device
//! names ("Built-in Audio Digital Stereo (IEC958)", "TU106 High Definition Audio
//! Controller Digital Stereo (HDMI)") render without ellipsis at the shipped
//! 900 px window width.

use super::*;

/// BL4460: at the shipped 900 x 508 window size, every output device name in the
/// Sound pane renders without an ellipsis ("…"), proving the name column is wide
/// enough for realistic ALSA/PipeWire device descriptions.
#[test]
fn bl4460_long_device_names_render_without_ellipsis_at_900x508() {
    use crate::sound::{PortType, SoundDirection};
    let state = crate::sound::SoundState {
        volume_percent: 50,
        muted: false,
        default_output: Some("out1".into()),
        outputs: vec![
            crate::sound::SoundDevice {
                id: "out1".into(),
                name: "Built-in Audio Digital Stereo (IEC958)".into(),
                is_default: true,
                direction: SoundDirection::Output,
                latency_ms: 0,
                sample_rate: 48000,
                port_type: PortType::Speaker,
            },
            crate::sound::SoundDevice {
                id: "out2".into(),
                name: "TU106 High Definition Audio Controller Digital Stereo (HDMI)".into(),
                is_default: false,
                direction: SoundDirection::Output,
                latency_ms: 0,
                sample_rate: 48000,
                port_type: PortType::Hdmi,
            },
        ],
        default_input: None,
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    };
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    // Content area at 900 px: sidebar 240 + pad 32 each side → content starts at 272, width 596.
    let (cx, cw) = (272i32, 596u32);
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    draw_sound_state(&mut buf, &theme, &mut font, cx, 10, cw, &state);
    let labels: Vec<(String, String)> = SOUND_LAYOUT.with(|l| {
        l.borrow().iter().filter_map(|i| match i {
            SoundItem::Label(_id, primary, _secondary) => Some((primary.clone(), _secondary.clone().unwrap_or_default())),
            _ => None,
        }).collect()
    });
    assert!(labels.len() >= 2, "BL4460: expected at least 2 device labels, got {}: {:?}", labels.len(), labels);
    for (primary, secondary) in &labels {
        assert!(
            !primary.contains('…'),
            "BL4460: primary device name truncated with ellipsis: '{primary}'"
        );
        if !secondary.is_empty() {
            assert!(
                !secondary.contains('…'),
                "BL4460: secondary device description truncated with ellipsis: '{secondary}'"
            );
        }
    }
}

/// BL4460: the Sound pane's name column minimum width (SOUND_COL_NAME_MIN) is at
/// least 260 px, raised from 180 to accommodate realistic device names.
#[test]
fn bl4460_sound_col_name_min_is_at_least_260() {
    assert!(
        SOUND_COL_NAME_MIN >= 260,
        "BL4460: SOUND_COL_NAME_MIN must be >= 260 px to prevent device label truncation, got {}",
        SOUND_COL_NAME_MIN
    );
}