/// BL1697: Display pane — Night Light schedule controls must use shared
/// disabled treatment (not focusable) when Night Light is off, and the
/// Orientation "Not available" row must explain why rotation is unavailable.
use super::*;
use crate::state::SettingsState;
use wayland_client::protocol::wl_output::Transform;

fn head() -> crate::wlr_outputs::WlrHead {
    crate::wlr_outputs::WlrHead {
        name: "BL1697-DP".into(),
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        scale: 1.0,
        enabled: true,
        position: (0, 0),
        transform: Transform::Normal,
    }
}

/// BL1697 §1: when Night Light is off, schedule-dependent controls (strength
/// slider, temperature slider, custom time steppers) must not appear in the
/// hit-target list — they are not clickable and not keyboard-focusable.
#[test]
fn bl1697_night_light_schedule_controls_disabled_when_nl_off() {
    crate::desktop_config::set_night_light(false).unwrap();
    crate::night_light_ui::apply_schedule("").unwrap();

    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).unwrap());

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1600);
    buf.clear(theme.bg);
    hits::clear();
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);

    let has = |f: &dyn Fn(&Act) -> bool| hits::all().iter().any(|h| f(&h.act));
    let strength = |a: &Act| matches!(a, Act::NlStrength { .. });
    let temperature = |a: &Act| matches!(a, Act::NlTemperature { .. });
    let stepper = |a: &Act| matches!(a, Act::NlTime { .. });
    let schedule = |a: &Act| matches!(a, Act::NlSchedule(_));

    // Schedule selector itself should still be present (to turn on a schedule),
    // but the dependent sliders and steppers must be absent.
    // BL1893 supersedes the BL1697 line that kept the selector live: with Night Light off the Manual / Schedule choice is disabled
    // with the rest (the switch turns everything on together)
    assert!(!has(&schedule),
        "BL1893: the schedule choice is disabled with the other dependent controls when NL is off");
    assert!(!has(&strength),
        "BL1697: strength slider must be disabled (absent from hits) when NL is off");
    assert!(!has(&temperature),
        "BL1697: temperature slider must be disabled (absent from hits) when NL is off");
    assert!(!has(&stepper),
        "BL1697: custom time steppers must be disabled (absent from hits) when NL is off");
}

/// BL1697 §2: the Orientation row must show an explanatory message below
/// the disabled dropdown, telling the user why rotation is unavailable.
#[test]
fn bl1697_orientation_row_explains_why_rotation_unavailable() {
    crate::desktop_config::with_live_heads_for_test(vec![head()], || {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 1600);
        buf.clear(theme.bg);
        hits::clear();
        draw_display(&mut buf, &theme, &mut font, 260, 20, 700);

        // The explanation is the group's helper row (BL1794): its lines as the pane laid them out. Sample their rectangles for ink.
        let lines: Vec<(i32, i32, i32, i32)> = crate::panels::DISPLAY_LOG.with(|l| l.borrow().iter().filter_map(|i| match i {
            crate::panels::DisplayItem::HelperLine(x, y, w, h, _) => Some((*x, *y, *w, *h)),
            _ => None,
        }).collect());
        assert!(!lines.is_empty(), "the explanation was drawn");
        let (stride, _) = buf.size_px();
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let mut text_pixels = 0u32;
        for (lx, ly, lw, lh) in lines {
            for dy in 0..lh {
                for dx in 0..lw {
                    let idx = (buf.px(ly + dy) as u32 * stride + buf.px(lx + dx) as u32) as usize;
                    if idx < buf.pixels().len() && buf.pixels()[idx] != bg {
                        text_pixels += 1;
                    }
                }
            }
        }
        assert!(text_pixels > 50,
            "BL1697: Orientation explanation text must render visible pixels \
             below the disabled dropdown (got {text_pixels} non-bg pixels)");
    });
}

/// BL1697 §3: when Night Light is turned on, the schedule-dependent controls
/// reappear in the hit-target list, confirming the disabled treatment is
/// conditional on NL state, not permanently removed.
#[test]
fn bl1697_night_light_schedule_controls_reappear_when_nl_on() {
    crate::desktop_config::set_night_light(true).unwrap();
    crate::night_light_ui::apply_schedule("sunset-to-sunrise").unwrap();

    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).unwrap());

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1600);
    buf.clear(theme.bg);
    hits::clear();
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);

    let has = |f: &dyn Fn(&Act) -> bool| hits::all().iter().any(|h| f(&h.act));
    let strength = |a: &Act| matches!(a, Act::NlStrength { .. });
    let temperature = |a: &Act| matches!(a, Act::NlTemperature { .. });

    assert!(has(&strength),
        "BL1697: strength slider must be enabled (present in hits) when NL is on");
    assert!(has(&temperature),
        "BL1697: temperature slider must be enabled (present in hits) when NL is on");
}