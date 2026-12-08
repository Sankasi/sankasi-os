//! BL4833 (loop8/installer-installer-shared-layout-and-controls, P2): the installer frame has one
//! keyboard walk over the step's own controls AND the footer's controls — the fields/list, then the
//! footer's primary button, then the quiet link — each stop wearing the shared focus ring, then wrap.
//! A field never wears a ring while the footer owns the keyboard, and Enter on the focused footer
//! control presses that control instead of advancing.

use super::*;
use crate::interact::{FocusZone, Outcome};
use crate::state::Step;

/// Tab walks Welcome's two fields, then the footer's primary button, then its quiet link, then wraps to the first field.
#[test]
fn bl4833_tab_walk_fields_then_button_then_link_then_wraps() {
    let mut s = InstallerState::new(true);
    s.step = Step::Welcome;
    assert_eq!(s.focus_zone, FocusZone::Content);
    assert!(s.footer_link_present());

    s.tab(1);
    assert_eq!((s.focus, s.focus_zone), (1, FocusZone::Content));
    s.tab(1);
    assert_eq!(s.focus_zone, FocusZone::Primary);
    s.tab(1);
    assert_eq!(s.focus_zone, FocusZone::Link);
    s.tab(1);
    assert_eq!((s.focus, s.focus_zone), (0, FocusZone::Content), "wrap to the first field");

    // Shift+Tab from the first field wraps back to the link when it is present.
    s.tab(-1);
    assert_eq!(s.focus_zone, FocusZone::Link);
    s.tab(-1);
    assert_eq!(s.focus_zone, FocusZone::Primary);
    s.tab(-1);
    assert_eq!((s.focus, s.focus_zone), (1, FocusZone::Content), "back into the last field");
}

/// On a list step (no fields walked by Tab) one Tab reaches the footer's primary button.
#[test]
fn bl4833_tab_from_list_step_reaches_the_footer() {
    let mut s = InstallerState::new(true);
    s.step = Step::DiskSelect;
    s.tab(1);
    assert_eq!(s.focus_zone, FocusZone::Primary);
    s.tab(1);
    assert_eq!(s.focus_zone, FocusZone::Link);
    s.tab(1);
    assert_eq!(s.focus_zone, FocusZone::Content);
}

/// The footer's controls may own the keyboard; a field must not wear a ring then.
#[test]
fn bl4833_content_focused_gates_the_field_ring() {
    let mut s = InstallerState::new(true);
    s.step = Step::Welcome;
    s.focus = 0;
    assert!(s.content_focused(0));
    s.tab(1);
    s.tab(1); // onto the footer's primary button
    assert_eq!(s.focus_zone, FocusZone::Primary);
    assert!(!s.content_focused(0), "a field must not wear a ring while the footer owns the keyboard");
}

/// Enter on the focused quiet link presses it: Back on a plain step.
#[test]
fn bl4833_enter_on_the_link_presses_back() {
    let mut s = InstallerState::new(true);
    s.step = Step::Privacy;
    s.tab(1); // Privacy's one switch -> primary button
    s.tab(1); // -> the quiet link
    assert_eq!(s.focus_zone, FocusZone::Link);
    let from = s.step;
    let outcome = s.press_footer_link();
    assert_eq!(outcome, Outcome::Moved);
    assert_ne!(s.step, from, "the link went Back");
    // the walk resets to the content on a step change
    assert_eq!(s.focus_zone, FocusZone::Content);
}

/// Enter on the focused quiet link on the offline Network step presses Continue offline.
#[test]
fn bl4833_enter_on_the_link_offline_presses_continue_offline() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    // no connection, not busy, not connecting: the footer's link is "Continue offline"
    assert!(!s.network.snapshot.connected());
    assert!(!s.network.busy && !s.network.connecting);
    s.tab(1);
    s.tab(1);
    assert_eq!(s.focus_zone, FocusZone::Link);
    let outcome = s.press_footer_link();
    assert_eq!(outcome, Outcome::Moved);
    assert_ne!(s.step, Step::Network, "Continue offline moved past the Network step");
}

/// The quiet link is not drawn on Intro, Progress or Done; the walk skips it there.
#[test]
fn bl4833_no_link_on_intro_progress_done() {
    let mut s = InstallerState::new(true);
    for step in [Step::Intro, Step::Progress, Step::Done] {
        s.step = step;
        s.focus_zone = FocusZone::Content;
        assert!(!s.footer_link_present(), "{step:?} has no quiet link");
        s.tab(1);
        assert_eq!(s.focus_zone, FocusZone::Primary);
        s.tab(1);
        assert_eq!(s.focus_zone, FocusZone::Content, "{step:?} wraps without a link");
    }
}
