//! BL2399: with Night Light off in Manual the Display pane shows one summary row, "Night Light is off", with an Enable action in the
//! action-text role, instead of a group of veiled schedule, window, strength and temperature controls; turning it on brings the full
//! block back, and a schedule keeps its controls reachable.
use super::*;
use crate::state::SettingsState;

fn draw_display() -> Renderer {
    let mut state = SettingsState::new();
    state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).unwrap());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1280, 1700);
    buf.clear(theme.bg);
    hits::clear();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 976);
    buf
}

fn has(f: &dyn Fn(&Act) -> bool) -> bool {
    hits::all().iter().any(|h| f(&h.act))
}

fn block_height(theme: &Theme) -> i32 {
    let mut probe = Renderer::new(1000, 1000);
    night_light_probe_end(&mut probe, theme, &mut FontCache::new(13.0), 976)
}

#[test]
fn bl2399_night_light_off_is_one_summary_row_with_an_enable_action_in_text_action() {
    let theme = Theme::dark();
    crate::desktop_config::set_night_light(false).unwrap();
    crate::night_light_ui::apply_schedule("").unwrap();
    let off_h = block_height(&theme);
    let buf = draw_display();
    let texts: Vec<String> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "Night Light is off"), "the summary: {texts:?}");
    assert!(texts.iter().any(|t| t == "Enable"), "the action: {texts:?}");
    for veiled in ["Schedule", "Strength", "Colour temperature", "Preview", "Warmer"] {
        assert!(!texts.iter().any(|t| t == veiled), "{veiled} is not drawn while off: {texts:?}");
    }
    assert!(!has(&|a| matches!(a, Act::NlSchedule(_) | Act::NlStrength { .. } | Act::NlTemperature { .. } | Act::NlTime { .. })), "no dependent control");
    let enable = hits::all().into_iter().find(|h| h.act == Act::NightLight).expect("the Enable hit");
    assert!(enable.h >= 28, "a comfortable target: {}x{}", enable.w, enable.h);
    // the label is text_action (nearest ink within anti-aliasing of the token)
    let want = theme.text_action();
    let px = |x: i32, y: i32| { let p = buf.pixels()[(y as usize) * 1280 + x as usize]; [(p >> 16) as u8, (p >> 8) as u8, p as u8] };
    let nearest = (enable.x..enable.x + enable.w as i32).flat_map(|x| (enable.y..enable.y + enable.h as i32).map(move |y| (x, y)))
        .map(|(x, y)| { let c = px(x, y); (0..3).map(|i| (c[i] as i32 - want[i] as i32).abs()).max().unwrap() }).min().unwrap();
    assert!(nearest <= 12, "Enable is drawn in text_action: nearest ink differs by {nearest}");
    let lum = |c: [u8; 3]| { let f = |v: u8| { let v = v as f64 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) };
    let (a, b) = (lum(want), lum(theme.panel));
    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5, "text_action on the pane surface");

    // the block is a fraction of the full one
    crate::desktop_config::set_night_light(true).unwrap();
    let on_h = block_height(&theme);
    assert!(off_h <= 60 && on_h >= off_h + 200, "compact {off_h} px against {on_h} px with it on");

    // Enable turns it on and the whole block is back
    crate::desktop_config::set_night_light(false).unwrap();
    draw_display();
    let act = hits::all().into_iter().find(|h| h.act == Act::NightLight).unwrap().act;
    hits::perform(&act).unwrap();
    assert!(crate::desktop_config::load().night_light);
    draw_display();
    assert!(has(&|a| matches!(a, Act::NlStrength { .. })) && has(&|a| matches!(a, Act::NlTemperature { .. })), "the controls are back when on");
    crate::desktop_config::set_night_light(false).unwrap();
}

#[test]
fn bl2399_a_schedule_keeps_its_controls_even_while_it_is_not_warming() {
    crate::desktop_config::set_night_light(false).unwrap();
    crate::night_light_ui::apply_schedule("sunset-to-sunrise").unwrap();
    draw_display();
    let texts: Vec<String> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(!texts.iter().any(|t| t == "Night Light is off"), "a schedule decides: no summary: {texts:?}");
    assert!(texts.iter().any(|t| t == "Schedule"));
    crate::night_light_ui::apply_schedule("").unwrap();
}
