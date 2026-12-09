//! BL4991 (ux/app-polish-welcome): Welcome keyboard shortcuts for the main
//! actions — Tab walks the step's items and then the footer's Back, Skip setup
//! and Next/Finish buttons, and Enter activates the focused footer button
//! exactly like a click on it; the focused footer button carries the two-colour
//! keyboard focus ring.

use super::*;

/// BL4991: Tab moves focus from the last step item into the footer's Back,
/// then Skip setup, then Next, and Enter on each does what its click does.
#[test]
fn bl4991_tab_reaches_the_footer_buttons_and_enter_activates_them() {
    let mut s = WelcomeState::new();
    // step 1 (Language): Back is disabled, Skip setup opens its confirmation.
    assert_eq!(s.step.index(), 0, "the wizard starts on the first step");
    let items = s.option_count();
    s.focus = items - 1;

    s.focus_next();
    assert_eq!(s.focus, FOCUS_BACK, "Tab past the last item lands on Back");
    s.focus_next();
    assert_eq!(s.focus, FOCUS_SKIP, "Tab then lands on Skip setup");
    s.focus_next();
    assert_eq!(s.focus, FOCUS_NEXT, "Tab then lands on Next");
    s.focus_next();
    assert_eq!(s.focus, 0, "Tab past Next wraps to the first item");

    s.focus = FOCUS_NEXT;
    let before = s.step;
    assert_eq!(s.enter(), Click::Redraw, "Enter on Next advances");
    assert_eq!(s.step.index(), before.index() + 1, "Enter on Next moved one step forward");

    // Enter on Skip setup opens the confirmation; a second Enter confirms it.
    s.focus = FOCUS_SKIP;
    assert_eq!(s.enter(), Click::Redraw, "Enter on Skip setup opens its confirmation");
    assert!(s.skip_confirm, "the Skip All confirmation popover is visible");
    s.focus = FOCUS_SKIP;
    assert_eq!(s.enter(), Click::SkipAll, "Enter again confirms the skip");
}

/// BL4991: Back behaves like its click: Enter on the focused Back button goes
/// back one step, and on step 1 (where Back is disabled) it does nothing.
#[test]
fn bl4991_enter_on_back_goes_back_and_is_inert_on_the_first_step() {
    let mut s = WelcomeState::new();
    s.focus = FOCUS_NEXT;
    s.enter(); // to the Keyboard step
    assert_eq!(s.step, WelcomeStep::Keyboard);
    s.focus = FOCUS_BACK;
    assert_eq!(s.enter(), Click::Redraw, "Enter on Back goes back");
    assert_eq!(s.step.index(), 0, "Back returned to the Language step");

    s.focus = FOCUS_BACK;
    assert_eq!(s.enter(), Click::None, "Enter on Back is inert where Back is disabled");
    assert_eq!(s.step.index(), 0, "the step does not change");
}

/// BL4991: Enter on the focused Next at Done finishes the wizard, like the
/// Finish button's click.
#[test]
fn bl4991_enter_on_next_at_done_finishes() {
    let mut s = WelcomeState::new();
    s.step = WelcomeStep::Done;
    s.focus = FOCUS_NEXT;
    assert_eq!(s.enter(), Click::Finish, "Enter on the focused Finish closes the wizard");
}

/// BL4991: the focused Next button is painted with the two-colour keyboard
/// focus ring around it (light theme, keyboard last).
#[test]
fn bl4991_focused_next_carries_the_focus_ring() {
    let mut s = WelcomeState::new();
    s.kbd = true;
    s.focus = FOCUS_NEXT;
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut r = Renderer::new(1024, 768);
    r.clear(theme.bg);
    s.draw(&mut r, &theme, &mut font);

    let l = Layout::new(1024, 768);
    let (nx, ny, nw, nh) = l.next_rect();
    let ring_outer = theme.token("focus_ring_outer").unwrap_or([255, 255, 255]);
    let probe = rgb_to_u32(ring_outer);
    // the ring's outer colour sits on the button's edge (1 px inside the ring)
    let px = ((ny as u32 - 1) * 1024 + (nx as u32 + 2)) as usize;
    assert_eq!(r.pixels()[px], probe, "the focused Next button shows the focus ring");

    // and an unfocused frame does not
    s.kbd = false;
    let mut r2 = Renderer::new(1024, 768);
    r2.clear(theme.bg);
    s.draw(&mut r2, &theme, &mut font);
    assert_ne!(r2.pixels()[px], probe, "no ring without keyboard focus");
}

use sankasi_toolkit::render::rgb_to_u32;
use sankasi_toolkit::render::Renderer as R;
#[allow(unused_imports)]
use sankasi_ui::theme::Theme;
#[allow(unused_imports)]
use sankasi_toolkit::text::FontCache;
