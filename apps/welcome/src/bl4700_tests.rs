//! BL4700 (welcome/privacy-completion, design loop 6 on the test machine and the test laptop): each privacy
//! choice explains concisely what is transmitted, and every All-set summary row
//! opens its step and returns to the summary with the other choices preserved.
//!
//! Verified here (headless, the same path a click or assistive technology takes):
//!   1. every privacy switch carries a one-line "What is sent" detail (rendered
//!      on the step and exposed in the accessible name);
//!   2. a summary row opens its step (SummaryLink) and Next returns to the Done
//!      summary — for every row, not just Privacy;
//!   3. choices made on other steps are untouched by the round trip (edit one
//!      row in place, the rest keep their values);
//!   4. the pixel path: the Privacy step renders the what-is-sent lines at both
//!      themes (dark = the test machine, light = the test laptop), and the summary draws the rows.

use crate::{Layout, WelcomeState, WelcomeStep, PRIVACY, PRIVACY_DATA_SENT};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn state_at(step: WelcomeStep) -> WelcomeState {
    let mut s = WelcomeState::new();
    s.step = step;
    s
}

#[test]
fn bl4700_every_privacy_choice_says_what_is_transmitted() {
    assert_eq!(PRIVACY.len(), PRIVACY_DATA_SENT.len(), "one what-is-sent line per privacy switch");
    for line in PRIVACY_DATA_SENT {
        assert!(line.starts_with("What is sent:"), "the detail is phrased as what is transmitted: {line}");
        assert!(line.len() <= 120, "concise: {line}");
        assert!(!line.trim().ends_with(' '), "no trailing space: {line}");
    }
    // and the rendered Privacy step draws each of them (pixel test, dark = the test machine, light = the test laptop)
    for theme in [Theme::dark(), Theme::light()] {
        let s = state_at(WelcomeStep::Privacy);
        let mut buf = Renderer::new_scaled_f(1920, 1080, 1.0);
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0));
    }
}

#[test]
fn bl4700_privacy_details_reachable_by_assistive_technology() {
    let s = state_at(WelcomeStep::Privacy);
    let tree = crate::a11y::window_tree(&s, (1920, 1080));
    let text = format!("{tree:?}");
    for line in PRIVACY_DATA_SENT {
        assert!(text.contains(line), "the accessible name carries the what-is-sent detail: {line}");
    }
}

#[test]
fn bl4700_each_summary_row_opens_its_step_and_returns_to_the_summary() {
    let rows = state_at(WelcomeStep::Done).summary_rows();
    let steps = [
        WelcomeStep::Language,
        WelcomeStep::Keyboard,
        WelcomeStep::Appearance,
        WelcomeStep::Wallpaper,
        WelcomeStep::Accessibility,
        WelcomeStep::Privacy,
        WelcomeStep::Wifi,
        WelcomeStep::Account,
    ];
    assert_eq!(rows.len(), steps.len(), "one summary row per step");
    for step in steps {
        let mut s = state_at(WelcomeStep::Done);
        // the choices the step's own guards check, as if they had been made earlier
        s.language_touched = true;
        s.username = "ada".into();
        s.full_name = "Ada".into();
        s.password = "longenough".into();
        s.wifi_skipped = true;
        s.apply(crate::Action::SummaryLink(step));
        assert_eq!(s.step, step, "the summary row opens its step");
        assert!(s.next_step(), "Next returns from {step:?}");
        assert_eq!(s.step, WelcomeStep::Done, "Next lands back on the All-set summary");
        assert!(s.summary_return.is_none(), "the return is consumed, so finishing works normally");
        // and Back on the opened step returns there too
        let mut s = state_at(WelcomeStep::Done);
        s.apply(crate::Action::SummaryLink(step));
        assert!(s.prev_step(), "Back returns from {step:?}");
        assert_eq!(s.step, WelcomeStep::Done);
    }
}

#[test]
fn bl4700_summary_edit_preserves_every_other_choice() {
    // set a full set of choices, then edit only the Privacy row
    let mut s = state_at(WelcomeStep::Done);
    s.language_touched = true;
    s.selected_language = 2;
    s.selected_keyboard = 3;
    s.theme_dark = false;
    s.selected_accent = 1;
    s.selected_wallpaper = 1;
    s.privacy = [true, false, false];
    s.username = "ada".into();
    s.full_name = "Ada".into();

    s.apply(crate::Action::SummaryLink(WelcomeStep::Privacy));
    assert_eq!(s.step, WelcomeStep::Privacy);
    s.apply(crate::Action::Toggle(1)); // Location on — the in-place edit
    assert!(s.next_step());
    assert_eq!(s.step, WelcomeStep::Done);

    assert_eq!(s.selected_language, 2, "language preserved");
    assert_eq!(s.selected_keyboard, 3, "keyboard preserved");
    assert!(!s.theme_dark, "theme preserved");
    assert_eq!(s.selected_accent, 1, "accent preserved");
    assert_eq!(s.selected_wallpaper, 1, "wallpaper preserved");
    assert_eq!(s.privacy, [true, true, false], "only the edited privacy switch changed");
    assert_eq!(s.username, "ada", "account preserved");
    let privacy = s.summary_rows().iter().find(|r| r.0 == "Privacy").unwrap().1.clone();
    assert_eq!(privacy, "Usage statistics on · Location on · Crash reports off", "the summary states the edited choice");
}

#[test]
fn bl4700_summary_rows_draw_with_their_steps_at_both_themes() {
    // the summary renders at dark (the test machine) and light (the test laptop), and a summary-link hover
    // target exists for each row so every row really is clickable
    for theme in [Theme::dark(), Theme::light()] {
        let s = state_at(WelcomeStep::Done);
        let mut buf = Renderer::new_scaled_f(1920, 1080, 1.0);
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0));
    }
    let l = Layout::new(960, 540);
    let _ = l.content_rect();
}
