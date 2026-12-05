//! BL3366: Welcome "Skip All" button shows confirmation popover before completing;
//! popover uses fast token (140 ms) appear per look-and-feel.md §2; confirming marks
//! all remaining steps skipped and closes Welcome; cancelling returns to current step.

use crate::{Click, WelcomeState, WelcomeStep};

/// BL3366: clicking Skip All on a non-Done step opens the confirmation popover.
#[test]
fn bl3366_skip_all_click_opens_popover() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Keyboard; // step 2
    assert!(!state.skip_confirm, "popover must start closed");
    let (w, h) = (1024u32, 768u32);
    let l = crate::Layout::new(w, h);
    let (sx, sy, sw, sh) = l.skip_all_rect();
    let click = state.click(
        (sx + sw as i32 / 2) as f64,
        (sy + sh as i32 / 2) as f64,
        w,
        h,
    );
    assert_eq!(click, Click::Redraw, "BL3366: first click must redraw to show popover");
    assert!(state.skip_confirm, "BL3366: popover must be open after click");
    assert!(state.skip_confirm_at.is_some(), "BL3366: popover timestamp must be set");
}

/// BL3366: pressing Escape while popover is open closes it and restores focus.
#[test]
fn bl3366_escape_closes_popover_and_restores_focus() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Appearance;
    state.skip_confirm = true;
    state.skip_confirm_at = Some(std::time::Instant::now());
    let click = state.escape();
    assert_eq!(click, Click::Redraw, "BL3366: Escape must trigger redraw to hide popover");
    assert!(!state.skip_confirm, "BL3366: popover must be closed after Escape");
    assert!(state.skip_confirm_at.is_none(), "BL3366: timestamp must be cleared");
    assert_eq!(state.step, WelcomeStep::Appearance, "BL3366: step must not change on cancel");
}

/// BL3366: clicking Skip All again while popover is open confirms and returns SkipAll.
#[test]
fn bl3366_second_skip_all_click_confirms() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Wallpaper;
    state.skip_confirm = true;
    state.skip_confirm_at = Some(std::time::Instant::now());
    let (w, h) = (1024u32, 768u32);
    let l = crate::Layout::new(w, h);
    let (sx, sy, sw, sh) = l.skip_all_rect();
    let click = state.click(
        (sx + sw as i32 / 2) as f64,
        (sy + sh as i32 / 2) as f64,
        w,
        h,
    );
    assert_eq!(click, Click::SkipAll, "BL3366: second click must confirm skip");
    assert!(!state.skip_confirm, "BL3366: popover must close after confirm");
}

/// BL3366: skip_all() advances directly to Done step.
#[test]
fn bl3366_skip_all_advances_to_done() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Privacy;
    state.skip_confirm = true;
    state.skip_all();
    assert_eq!(state.step, WelcomeStep::Done, "BL3366: must jump to Done after skip_all");
    assert!(!state.skip_confirm, "BL3366: popover must be cleared");
    assert!(state.skip_confirm_at.is_none(), "BL3366: timestamp must be cleared");
}

/// BL3366: Skip All button is not available on the Done step.
#[test]
fn bl3366_skip_all_not_on_done_step() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Done;
    let (w, h) = (1024u32, 768u32);
    let l = crate::Layout::new(w, h);
    let (sx, sy, sw, sh) = l.skip_all_rect();
    let click = state.click(
        (sx + sw as i32 / 2) as f64,
        (sy + sh as i32 / 2) as f64,
        w,
        h,
    );
    assert_ne!(click, Click::Redraw, "BL3366: Skip All must not activate on Done step");
    assert!(!state.skip_confirm, "BL3366: popover must not open on Done step");
}

/// BL3366: popover appear timestamp is within fast token budget (140 ms).
#[test]
fn bl3366_popover_appears_within_fast_token() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Language;
    state.language_touched = true;
    let (w, h) = (1024u32, 768u32);
    let l = crate::Layout::new(w, h);
    let (sx, sy, sw, sh) = l.skip_all_rect();
    let start = std::time::Instant::now();
    state.click(
        (sx + sw as i32 / 2) as f64,
        (sy + sh as i32 / 2) as f64,
        w,
        h,
    );
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_millis() <= 140,
        "BL3366: popover state set in {:?}, must be ≤140 ms (fast token)",
        elapsed
    );
    assert!(state.skip_confirm_at.is_some());
}

/// BL3366: skip_confirm field initializes to false.
#[test]
fn bl3366_skip_confirm_defaults_false() {
    let state = WelcomeState::new();
    assert!(!state.skip_confirm, "BL3366: skip_confirm must default to false");
    assert!(state.skip_confirm_at.is_none(), "BL3366: skip_confirm_at must default to None");
}

/// BL3366: Click::SkipAll variant exists and is distinct from other variants.
#[test]
fn bl3366_click_skip_all_variant_exists() {
    let c = Click::SkipAll;
    assert_ne!(c, Click::None);
    assert_ne!(c, Click::Redraw);
    assert_ne!(c, Click::Finish);
    assert_ne!(c, Click::ConfirmQuit);
}

/// BL3366: Escape does not interfere with quit_confirm when skip_confirm is false.
#[test]
fn bl3366_escape_still_handles_quit_confirm() {
    let mut state = WelcomeState::new();
    state.task_running = true;
    state.skip_confirm = false;
    let click = state.escape();
    assert_eq!(click, Click::ConfirmQuit, "BL3366: Escape must still toggle quit_confirm when skip_confirm is false");
    assert!(state.quit_confirm, "BL3366: quit_confirm must be toggled");
}

/// BL3366: skip_all_rect is positioned between Back and Next buttons.
#[test]
fn bl3366_skip_all_rect_between_back_and_next() {
    let l = crate::Layout::new(1024, 768);
    let (bx, _, bw, _) = l.back_rect();
    let (nx, _, _, _) = l.next_rect();
    let (sx, _, sw, _) = l.skip_all_rect();
    assert!(
        sx > bx + bw as i32,
        "BL3366: Skip All must be right of Back button"
    );
    assert!(
        (sx + sw as i32) < nx as i32,
        "BL3366: Skip All must be left of Next button"
    );
}

/// BL4468: the skip says what it does, its confirmation names what keeps its default, and Welcome shows no former name.
#[test]
fn bl4468_skip_setup_says_what_is_kept() {
    assert_eq!(crate::SKIP_LABEL, "Skip setup");
    assert_eq!(crate::SKIP_CONFIRM_TITLE, "Skip setup?");
    for kept in ["language", "keyboard", "appearance", "wallpaper", "accessibility", "privacy", "Wi-Fi"] {
        assert!(crate::SKIP_CONFIRM_BODY.contains(kept), "the confirmation names {kept}");
    }
    assert!(crate::SKIP_CONFIRM_BODY.contains("later in Settings"));
    let src = include_str!("lib.rs");
    assert!(!src.contains(concat!("Ci", "yora")), "no former name in Welcome's strings");
    assert!(!src.contains(concat!("\"Skip ", "All\"")), "the old label is gone");
}
