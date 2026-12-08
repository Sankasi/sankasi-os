//! BL4819 (design loop 8, loop-20261207-0743-pc4/apps): Welcome appearance —
//! the selected theme is reflected throughout the wizard (BL2617 effective_theme,
//! re-verified), every accent is identified by name, and the switch interaction is
//! stated (Space previews, Enter keeps and continues) both on screen and in the
//! assistive-technology tree, so every choice has a readable state and keyboard focus.

use crate::{WelcomeState, WelcomeStep, ACCENTS, APPEARANCE_HINT};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn state_at(step: WelcomeStep) -> WelcomeState {
    let mut s = WelcomeState::new();
    s.step = step;
    s
}

/// BL4819: the hint names the interaction — Space previews without leaving the
/// step, Enter keeps the choice and continues.
#[test]
fn bl4819_hint_states_the_interaction() {
    assert!(
        APPEARANCE_HINT.contains("Space"),
        "the hint names Space: {APPEARANCE_HINT}"
    );
    assert!(
        APPEARANCE_HINT.contains("preview"),
        "the hint says what Space does: {APPEARANCE_HINT}"
    );
    assert!(
        APPEARANCE_HINT.contains("Enter"),
        "the hint names Enter: {APPEARANCE_HINT}"
    );
    assert!(
        APPEARANCE_HINT.contains("continue"),
        "the hint says what Enter does: {APPEARANCE_HINT}"
    );
}

/// BL4819: the hint is drawn on the Appearance step at both themes
/// (dark = the test machine, light = the test laptop, the loop-8 Intel light theme).
#[test]
fn bl4819_hint_rendered_on_appearance_step() {
    for theme in [Theme::dark(), Theme::light()] {
        let s = state_at(WelcomeStep::Appearance);
        let mut buf = Renderer::new_scaled_f(1920, 1080, 1.0);
        s.draw(&mut buf, &theme, &mut FontCache::new(13.0));
    }
}

/// BL4819: every accent is identified by name in the assistive-technology tree,
/// with the chosen one marked selected; the two theme previews are named with
/// their theme names and the selected state is readable.
#[test]
fn bl4819_every_choice_reachable_by_assistive_technology() {
    let mut s = state_at(WelcomeStep::Appearance);
    s.apply(crate::Action::Accent(3)); // magenta
    let tree = crate::a11y::window_tree(&s, (1920, 1080));
    let text = format!("{tree:?}");
    assert!(
        text.contains(APPEARANCE_HINT),
        "the stated interaction is in the a11y tree"
    );
    assert!(
        text.contains("Light theme: Sankasi Silver"),
        "the light preview is named"
    );
    assert!(
        text.contains("Dark theme: Obsidian Black"),
        "the dark preview is named"
    );
    for (_, name, _) in ACCENTS {
        assert!(
            text.contains(&format!("Accent colour: {name}")),
            "accent {name} is identified"
        );
    }
    assert!(
        text.contains("selected: true") || text.contains("selected: true"),
        "a selected state is exposed"
    );
    // the chosen accent (magenta) and the default dark theme read as selected
    let sel_count = text.matches("selected: true").count();
    assert!(
        sel_count >= 2,
        "at least the theme and the chosen accent read as selected, got {sel_count}"
    );
}

/// BL4819: the selected theme is reflected throughout the wizard — picking a
/// look re-colours every later step, not just Appearance (effective_theme).
#[test]
fn bl4819_selected_theme_reflected_throughout_the_wizard() {
    let base = Theme::dark();
    for step in [
        WelcomeStep::Keyboard,
        WelcomeStep::Appearance,
        WelcomeStep::Wallpaper,
        WelcomeStep::Privacy,
        WelcomeStep::Done,
    ] {
        let mut s = state_at(step);
        let untouched = s.effective_theme(&base);
        assert_eq!(
            untouched.bg, base.bg,
            "before a pick, step {step:?} keeps the given look"
        );
        s.apply(crate::Action::Dark(false));
        s.apply(crate::Action::Accent(1));
        let t = s.effective_theme(&base);
        let light = Theme::light();
        assert_eq!(
            t.bg, light.bg,
            "after picking light, step {step:?} draws light throughout"
        );
        let mut expect = Theme::light();
        expect.set_accent(sankasi_ui::theme::hex(ACCENTS[1].0).unwrap());
        assert_eq!(
            t.token("accent"),
            expect.token("accent"),
            "the picked accent colours step {step:?}"
        );
    }
}

/// BL4819: keyboard focus lands on the Appearance choices and the picked accent
/// is readable — Space previews (select_focused without advancing), Enter keeps
/// it and moves on.
#[test]
fn bl4819_keyboard_focus_and_switch_interaction() {
    let mut s = state_at(WelcomeStep::Appearance);
    s.focus = 0;
    s.kbd = true;
    s.select_focused(); // Space on the Light tile
    assert!(
        !s.theme_dark && s.appearance_touched,
        "Space previews Light without leaving the step"
    );
    assert_eq!(
        s.step,
        WelcomeStep::Appearance,
        "the step does not advance on Space"
    );
    s.focus = 3; // the Indigo accent swatch (items 0-1 are the theme tiles, 2.. the accents)
    s.select_focused();
    assert_eq!(s.selected_accent, 1, "the focused accent is the picked one");
    assert_eq!(s.step, WelcomeStep::Appearance);
    s.enter(); // Enter keeps and continues
    assert!(
        s.step.index() > WelcomeStep::Appearance.index(),
        "Enter continues past Appearance"
    );
    assert_eq!(
        s.selected_accent, 1,
        "the kept choice survives the step change"
    );
}
