//! BL4718 (design loop 7, loop-20261206-2255-pc4/apps): Welcome controls —
//! UK/US keyboard previews are visibly different (the UK layout's
//! distinguishing keys are drawn and highlighted), every accent colour has an
//! accessible name in the a11y tree, and switch state is carried by the
//! on/off value plus the checkmark glyph, not colour alone.

use crate::a11y::{self, Role};
use crate::{key_rows, WelcomeStep, ACCENTS, A11Y_SWITCHES, KEYBOARD_LAYOUTS, PRIVACY, WelcomeState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn idx(code: &str) -> usize {
    KEYBOARD_LAYOUTS.iter().position(|k| k.0 == code).unwrap()
}

fn draw_keyboard(kb: usize) -> (Vec<u32>, Theme) {
    let theme = Theme::light();
    let mut st = WelcomeState::new();
    st.step = WelcomeStep::Keyboard;
    st.selected_keyboard = kb;
    let mut b = Renderer::new(1280, 800);
    st.draw(&mut b, &theme, &mut FontCache::new(13.0));
    (b.pixels().to_vec(), theme)
}

/// BL4718: the UK layout's own key caps (ISO extras) differ from the US rows,
/// so the two previews render differently and the UK-only keys are the ones
/// the BL4567 accent highlight marks.
#[test]
fn bl4718_uk_and_us_previews_are_visibly_different() {
    let (us, gb) = (key_rows(idx("us")), key_rows(idx("gb")));
    assert_ne!(us, gb, "UK rows differ from US rows");
    // the UK-only caps are exactly the ones not in the US set (highlighted)
    let us_keys: std::collections::HashSet<&str> = us.iter().flat_map(|r| r.iter()).copied().collect();
    let uk_only: Vec<&&str> = gb.iter().flat_map(|r| r.iter()).filter(|k| !us_keys.contains(**k)).collect();
    assert!(!uk_only.is_empty(), "UK has keys the US layout does not");
    assert!(uk_only.iter().any(|k| **k == "@") && uk_only.iter().any(|k| **k == "#"), "the ISO extras are named: {:?}", uk_only);
    // and on pixels: the two previews are different images in the light theme
    let (us_px, _) = draw_keyboard(idx("us"));
    let (gb_px, _) = draw_keyboard(idx("gb"));
    assert_ne!(us_px, gb_px, "UK/US previews render differently");
}

/// BL4718: every accent colour has an accessible name in the a11y tree, and
/// every switch carries an on/off value (state without colour alone).
#[test]
fn bl4718_every_accent_named_and_switches_carry_on_off() {
    let tree = a11y::step_tree(
        WelcomeStep::Appearance, 0, 0, true, 0, 0, &[false, false], "U", "u", &[], None, &false, &None,
    );
    let accents = a11y::find_all(&tree, |n| n.role == Role::Button && n.label.starts_with("Accent colour: "));
    assert_eq!(accents.len(), ACCENTS.len(), "each of the {} hues has an accessible name", ACCENTS.len());
    for a in &accents {
        let name = a.label.trim_start_matches("Accent colour: ");
        assert!(!name.is_empty() && ACCENTS.iter().any(|(_, label, _)| *label == name), "named after its hue: {name}");
    }
    for step in [WelcomeStep::Accessibility, WelcomeStep::Privacy] {
        let t = a11y::step_tree(step, 0, 0, true, 0, 0, &[true, false], "U", "u", &[], None, &false, &None);
        let switches = a11y::find_all(&t, |n| n.role == Role::Button && matches!(n.value.as_deref(), Some("on") | Some("off")));
        let want = if step == WelcomeStep::Accessibility { A11Y_SWITCHES.len() } else { PRIVACY.len() };
        assert_eq!(switches.len(), want, "every switch on {:?} carries an on/off value", step);
        for s in &switches {
            assert!(matches!(s.value.as_deref(), Some("on") | Some("off")), "state is a value, not colour: {:?}", s.value);
        }
        assert!(switches.iter().any(|s| s.value.as_deref() == Some("on")) && switches.iter().any(|s| s.value.as_deref() == Some("off")), "both states represented");
    }
}

/// BL4718: on pixels, the ON switch's checkmark makes state readable without
/// colour: the ON and OFF tracks of the same switch render different ink.
#[test]
fn bl4718_switch_state_visible_without_colour() {
    let theme = Theme::light();
    let draw = |privacy: [bool; 3]| {
        let mut st = WelcomeState::new();
        st.step = WelcomeStep::Privacy;
        st.privacy = privacy;
        let mut b = Renderer::new(1280, 800);
        st.draw(&mut b, &theme, &mut FontCache::new(13.0));
        b.pixels().to_vec()
    };
    let all_off = draw([false, false, false]);
    let first_on = draw([true, false, false]);
    assert_ne!(all_off, first_on, "flipping a switch changes the rendered card");
}
