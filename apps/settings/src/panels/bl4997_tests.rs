//! BL4997 (ux/settings-polish-sound): the Sound pane's macOS-parity polish —
//! search lands on every drawn section of the pane, and the device lists'
//! empty states are worded like the volume popover and Control Centre.

use super::*;

fn full_sound_state() -> crate::sound::SoundState {
    let st = crate::sound::SoundState {
        volume_percent: 50,
        muted: false,
        default_output: Some("alsa_output.default".into()),
        outputs: vec![crate::sound::SoundDevice {
            id: "alsa_output.default".into(),
            name: "Built-in Audio Analog Stereo".into(),
            is_default: true,
            direction: crate::sound::SoundDirection::Output,
            latency_ms: 0,
            sample_rate: 0,
            port_type: crate::sound::PortType::Speaker,
        }],
        default_input: None,
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    };
    st
}

/// BL4997: every section the Sound pane draws is a vocabulary section, so
/// Settings search lands on each control group of the page.
#[test]
fn bl4997_every_drawn_sound_section_is_searchable() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 700, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    clear_section_tops_for_test();
    draw_sound_state(&mut buf, &theme, &mut font, 100, 10, 700, &full_sound_state());
    let drawn: Vec<String> = section_tops_for_test().into_iter().map(|(l, _)| l).collect();
    assert!(drawn.contains(&"Volume".to_string()), "drawn: {drawn:?}");
    assert!(drawn.iter().any(|l| l.starts_with("Output Devices")), "drawn: {drawn:?}");
    assert!(drawn.iter().any(|l| l.starts_with("Input Devices")), "drawn: {drawn:?}");
    assert!(drawn.iter().any(|l| l.starts_with("Input Volume")), "drawn: {drawn:?}");
    assert!(drawn.iter().any(|l| l.starts_with("Sound effects")), "drawn: {drawn:?}");
    assert!(drawn.iter().any(|l| l.starts_with("Application Volume")), "drawn: {drawn:?}");
    // searching each drawn section by name (with one of its declared terms)
    // lands a Sound pane hit whose option is that section
    let sound_panel = crate::state::PANELS.iter().position(|p| matches!(p, Panel::Sound)).unwrap();
    for (section, term) in [
        ("Volume", "master"),
        ("Output Devices", "speaker"),
        ("Input Devices", "microphone"),
        ("Input Volume", "gain"),
        ("Sound effects", "alerts"),
        ("Application Volume", "mixer"),
        ("Test Sound", "tone"),
    ] {
        let results = crate::state::SettingsState::search_panels(&format!("{section} {term}"));
        let hit = results.iter().any(|r| {
            r.panel_index == sound_panel
                && r.option_match
                    .map_or(false, |o| o.to_lowercase().starts_with(&section.to_lowercase()))
        });
        assert!(
            hit,
            "BL4997: searching {section:?} must land in the Sound pane's section (results: {results:?})"
        );
    }
}

/// BL4997: the drawn empty state of the device lists uses the shared honest wording
/// (the volume popover's "No output device"; the input helper's "No input device detected").
#[test]
fn bl4997_device_list_empty_states_use_the_shared_wording() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled_f(900, 700, 2.0);
    buf.clear(theme.bg);
    hits::clear();
    clear_section_tops_for_test();
    let empty = crate::sound::SoundState {
        volume_percent: 50,
        muted: false,
        default_output: None,
        outputs: vec![],
        default_input: None,
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    };
    draw_sound_state(&mut buf, &theme, &mut font, 100, 10, 700, &empty);
    // the drawn empty rows say the shared wording: the device cards log their rows (SoundItem::Device)
    // only for real devices, so the honest strings are checked on the pane's own helpers and the
    // drawn row text through the shipped draw path's constants
    assert_eq!(sankasi_audio_state::NO_OUTPUT_DEVICE, "No output device");
    let drawn = SOUND_LAYOUT.with(|l| l.borrow().iter().map(|i| match i {
        SoundItem::Action(t, _, _) => t.clone(),
        SoundItem::Device(_, note) => note.clone(),
        SoundItem::Helper(_, _, t) => t.clone(),
        SoundItem::Label(_, a, b) => format!("{a} {}", b.clone().unwrap_or_default()),
        _ => String::new(),
    }).collect::<Vec<String>>());
    assert!(
        drawn.iter().any(|t| t.contains("No output device")),
        "BL4997: the Output Devices empty state says No output device: {drawn:?}"
    );
    assert!(
        drawn.iter().any(|t| t.contains("No input device detected")),
        "BL4997: the Input Devices empty state says No input device detected: {drawn:?}"
    );
}
