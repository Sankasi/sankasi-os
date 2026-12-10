//! BL3357: Help app topic tree keyboard navigation with expand/collapse animation.
//! Tests verify ArrowRight/ArrowLeft/Enter handling, expand_anim_fraction interpolation,
//! constants, and focus_cat state transitions.

use crate::{HelpState, CATEGORIES, EXPAND_ANIM_MS, KEY_ENTER, KEY_LEFT, KEY_RIGHT};
use std::time::{Duration, Instant};

/// BL3357: EXPAND_ANIM_MS is 220 ms (`base` token per look-and-feel.md §9).
#[test]
fn bl3357_expand_anim_ms_is_220() {
    assert_eq!(EXPAND_ANIM_MS, 220);
}

/// BL3357: KEY_RIGHT evdev constant is 106.
#[test]
fn bl3357_key_right_evdev() {
    assert_eq!(KEY_RIGHT, 106);
}

/// BL3357: KEY_LEFT evdev constant is 105.
#[test]
fn bl3357_key_left_evdev() {
    assert_eq!(KEY_LEFT, 105);
}

/// BL3357: KEY_ENTER evdev constant is 28.
#[test]
fn bl3357_key_enter_evdev() {
    assert_eq!(KEY_ENTER, 28);
}

/// BL3357: ArrowRight on fresh state focuses first category.
#[test]
fn bl3357_arrow_right_focuses_first_category() {
    let mut s = HelpState::new();
    assert!(s.key(KEY_RIGHT));
    assert_eq!(
        s.focus_cat,
        Some(0),
        "BL3357: first ArrowRight must focus category 0"
    );
}

/// BL3357: ArrowRight on focused-but-not-expanded category expands it with animation.
#[test]
fn bl3357_arrow_right_expands_focused_category() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT); // focus category 0
    assert!(s.key(KEY_RIGHT)); // expand category 0
    assert_eq!(
        s.expanded,
        Some(0),
        "BL3357: second ArrowRight must expand category 0"
    );
    assert!(
        s.expand_anim_start.is_some(),
        "BL3357: expand must start animation"
    );
    assert_eq!(s.expand_anim_cat, Some(0));
}

/// BL3357: ArrowRight on already-expanded category moves focus to next.
#[test]
fn bl3357_arrow_right_moves_focus_when_expanded() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT); // focus 0
    s.key(KEY_RIGHT); // expand 0
    s.key(KEY_RIGHT); // move to 1
    assert_eq!(
        s.focus_cat,
        Some(1),
        "BL3357: must move focus to next category"
    );
    assert_eq!(s.expanded, Some(0), "BL3357: category 0 stays expanded");
}

/// BL3357: ArrowLeft on expanded category collapses it with animation.
#[test]
fn bl3357_arrow_left_collapses_expanded() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT); // focus 0
    s.key(KEY_RIGHT); // expand 0
    assert!(s.key(KEY_LEFT)); // collapse 0
    assert_eq!(
        s.expanded, None,
        "BL3357: ArrowLeft must collapse expanded category"
    );
    assert!(
        s.expand_anim_start.is_some(),
        "BL3357: collapse must start animation"
    );
}

/// BL3357: ArrowLeft on non-expanded focused category moves focus up.
#[test]
fn bl3357_arrow_left_moves_focus_up() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT); // focus 0
    s.key(KEY_RIGHT); // expand 0
    s.key(KEY_RIGHT); // focus 1
    s.key(KEY_LEFT); // move back to 0 (category 1 not expanded)
    assert_eq!(s.focus_cat, Some(0), "BL3357: ArrowLeft must move focus up");
}

/// BL3357: Enter on expanded category selects first subtopic.
#[test]
fn bl3357_enter_selects_first_subtopic() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT); // focus 0
    s.key(KEY_RIGHT); // expand 0
    assert!(s.key(KEY_ENTER)); // select first subtopic
    assert_eq!(
        s.selected,
        Some((0, 0)),
        "BL3357: Enter must select first subtopic"
    );
}

/// BL3357: Enter on non-expanded focused category expands it first.
#[test]
fn bl3357_enter_expands_before_selecting() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT); // focus 0
    assert!(s.key(KEY_ENTER)); // expand 0 (not yet selected)
    assert_eq!(s.expanded, Some(0), "BL3357: Enter must expand first");
    assert_eq!(
        s.selected, None,
        "BL3357: Enter must not select on first press"
    );
}

/// BL3357: expand_anim_fraction returns 1.0 when no animation active.
#[test]
fn bl3357_anim_fraction_full_when_no_anim() {
    let s = HelpState::new();
    assert_eq!(
        s.expand_anim_fraction(),
        1.0,
        "BL3357: no anim must return 1.0"
    );
}

/// BL3357: expand_anim_fraction returns ~0 at animation start.
#[test]
fn bl3357_anim_fraction_zero_at_start() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT);
    s.key(KEY_RIGHT); // expand → starts animation
    let frac = s.expand_anim_fraction();
    assert!(frac < 0.05, "BL3357: at start must be ~0: got {}", frac);
}

/// BL3357: expand_anim_fraction returns 1.0 after animation completes.
#[test]
fn bl3357_anim_fraction_full_after_completion() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT);
    s.key(KEY_RIGHT); // expand
                      // Manually set anim start to past.
    s.expand_anim_start = Some(Instant::now() - Duration::from_millis(EXPAND_ANIM_MS as u64 + 10));
    assert_eq!(
        s.expand_anim_fraction(),
        1.0,
        "BL3357: must be 1.0 after completion"
    );
}

/// BL3357: expand_anim_fraction interpolates to ~0.5 at midpoint.
#[test]
fn bl3357_anim_fraction_half_at_midpoint() {
    let mut s = HelpState::new();
    s.key(KEY_RIGHT);
    s.key(KEY_RIGHT); // expand
    s.expand_anim_start = Some(Instant::now() - Duration::from_millis((EXPAND_ANIM_MS / 2) as u64));
    let frac = s.expand_anim_fraction();
    assert!(
        frac > 0.3 && frac < 0.7,
        "BL3357: halfway must be ~0.5: got {}",
        frac
    );
}

/// BL3357: navigating through all categories via keyboard reaches the last one.
/// ArrowRight focuses then expands; to move past an expanded category requires
/// a third ArrowRight press. With 5 categories we need: focus(0), expand(0),
/// move(1), expand(1), move(2), expand(2), move(3), expand(3), move(4).
#[test]
fn bl3357_navigate_to_last_category() {
    let mut s = HelpState::new();
    let n = CATEGORIES.len();
    // Each category needs 2 presses (focus + expand) except the last which only
    // needs focus. Total = (n-1)*2 + 1 = 2n - 1 presses.
    for _ in 0..(2 * n - 1) {
        s.key(KEY_RIGHT);
    }
    assert_eq!(s.focus_cat, Some(n - 1), "BL3357: must reach last category");
}
