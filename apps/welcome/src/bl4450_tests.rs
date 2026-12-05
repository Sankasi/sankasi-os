//! BL4450 (welcome consistency, design apps review 05:03): accessibility is reachable from every step and returns where it was opened;
//! the summary states every choice and the network and privacy outcomes outright and fits the panel at the session's 1080p scale 2; the
//! tour draws the steps at the session's scale, as the person sees them.

use crate::backends::WifiNetwork;
use crate::{Layout, WelcomeState, WelcomeStep};
use sankasi_ui::theme::Theme;

fn state_at(step: WelcomeStep) -> WelcomeState {
    let mut s = WelcomeState::new();
    s.step = step;
    s
}

#[test]
fn bl4450_the_accessibility_shortcut_is_on_every_step_from_the_first_and_returns_where_it_was_opened() {
    for (w, h) in [(1920u32, 1080u32), (960, 540)] {
        let l = Layout::new(w, h);
        let r = l.a11y_shortcut_rect();
        // above the panel, inside the window, clear of the centred logo, wordmark and progress
        assert!(r.0 >= 0 && r.0 + r.2 as i32 <= w as i32 && r.1 >= 0 && r.1 + r.3 as i32 <= l.card_y, "{w}x{h}: {r:?} above the panel");
        assert!(r.0 > w as i32 / 2 + 120, "{w}x{h}: clear of the centred header");
    }
    for step in WelcomeStep::ALL {
        let s = state_at(step);
        assert_eq!(s.a11y_shortcut_shown(), step != WelcomeStep::Accessibility && step != WelcomeStep::Done, "{step:?}");
    }
    // from step one: a click opens Accessibility, Next comes back to Language
    let (w, h) = (960u32, 540u32);
    let mut s = state_at(WelcomeStep::Language);
    let r = Layout::new(w, h).a11y_shortcut_rect();
    s.click((r.0 + 10) as f64, (r.1 + 10) as f64, w, h);
    assert_eq!(s.step, WelcomeStep::Accessibility, "the shortcut opens the Accessibility step");
    assert!(s.next_step());
    assert_eq!(s.step, WelcomeStep::Language, "Next returns to the step it was opened from");
    // from Privacy: Back returns there too, and the normal flow is unchanged afterwards
    let mut s = state_at(WelcomeStep::Privacy);
    assert!(s.open_accessibility());
    assert!(s.prev_step());
    assert_eq!(s.step, WelcomeStep::Privacy);
    assert_eq!(s.a11y_return, None);
    // assistive technology reaches it as a named button
    let mut s = state_at(WelcomeStep::Keyboard);
    let tree = crate::a11y::window_tree(&s, (w, h));
    assert!(format!("{tree:?}").contains("Accessibility settings"), "a named button for screen readers");
    assert!(crate::a11y::activate(&mut s, "open-accessibility"));
    assert_eq!(s.step, WelcomeStep::Accessibility);
}

#[test]
fn bl4450_the_summary_says_every_choice_and_the_network_and_privacy_outcomes() {
    let mut s = state_at(WelcomeStep::Done);
    s.privacy = [false, false, true];
    s.wifi_skipped = true;
    let rows = s.summary_rows();
    let get = |k: &str| rows.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_else(|| panic!("no {k} row: {rows:?}"));
    for k in ["Language", "Keyboard", "Appearance", "Wallpaper", "Accessibility", "Privacy", "Network", "Account"] {
        let _ = get(k);
    }
    assert_eq!(get("Privacy"), "Usage statistics off \u{b7} Location off \u{b7} Crash reports on", "every privacy choice, on or off");
    assert_eq!(get("Network"), "Not connected (skipped)");
    s.wifi_skipped = false;
    s.wifi_networks = vec![WifiNetwork { ssid: "Home".into(), signal_strength: 80, secured: true }];
    s.wifi_selected = Some(0);
    s.wifi_ipv4_assigned = true;
    assert_eq!(s.summary_rows().iter().find(|r| r.0 == "Network").unwrap().1, "Connected to Home");
}

#[test]
fn bl4450_the_summary_fits_the_panel_at_1080p_scale_2_and_at_1920x1080() {
    let n = state_at(WelcomeStep::Done).summary_rows().len();
    for (w, h) in [(960u32, 540u32), (1920, 1080), (1280, 800)] {
        let ch = Layout::new(w, h).content_rect().3;
        let (top, row_h, _) = WelcomeState::summary_layout(ch, n);
        assert!(top + n as i32 * row_h + 2 <= ch as i32, "{w}x{h}: the {n} rows end inside the {ch} px content area");
        assert!(row_h >= 28, "{w}x{h}: rows stay readable: {row_h}");
    }
    // and it draws there without trouble
    let s = state_at(WelcomeStep::Done);
    let mut buf = sankasi_toolkit::render::Renderer::new_scaled_f(960, 540, 2.0);
    s.draw(&mut buf, &Theme::dark(), &mut sankasi_toolkit::text::FontCache::new(13.0));
}

#[test]
fn bl4450_the_tour_draws_the_steps_at_the_sessions_scale() {
    let dir = tempfile::tempdir().unwrap();
    let files = crate::tour_scaled(dir.path(), 1920, 1080, 2.0, &Theme::dark()).unwrap();
    assert_eq!(files.len(), WelcomeStep::COUNT);
    for f in &files {
        assert_eq!(image::image_dimensions(f).unwrap(), (1920, 1080), "{f:?}: the physical size asked for");
    }
}
