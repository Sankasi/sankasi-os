/// BL3361: Help app back/forward navigation with crossfade.
/// Tests cover history stack management, Alt+Left/Right key handling,
/// crossfade timing at 140 ms, and disabled back button at history start.
use crate::{HelpState, CROSSFADE_MS, HISTORY_MAX_DEPTH};

// Evdev keycodes matching lib.rs constants.
const KEY_LEFT: u32 = 105;
const KEY_RIGHT: u32 = 106;

/// Helper: navigate to a specific subtopic (cat, sub).
fn nav(state: &mut HelpState, cat: usize, sub: usize) {
    state.select_subtopic(cat, sub);
}

#[test]
fn bl3361_history_pushes_on_navigation() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    assert_eq!(s.history.len(), 0, "first selection has no prior to push");
    assert_eq!(s.history_pos, 0);

    nav(&mut s, 0, 1);
    assert_eq!(
        s.history.len(),
        1,
        "second selection pushes first onto history"
    );
    assert_eq!(s.history[0], (0, 0));
    assert_eq!(s.history_pos, 1);

    nav(&mut s, 1, 0);
    assert_eq!(s.history.len(), 2);
    assert_eq!(s.history[1], (0, 1));
    assert_eq!(s.history_pos, 2);
}

#[test]
fn bl3361_history_capped_at_50_entries() {
    let mut s = HelpState::new();
    // Navigate through 55 topics to exceed the cap.
    for i in 0..55 {
        nav(&mut s, i % 5, i % 3);
    }
    assert!(
        s.history.len() <= HISTORY_MAX_DEPTH,
        "BL3361: history must be capped at {}, got {}",
        HISTORY_MAX_DEPTH,
        s.history.len()
    );
}

#[test]
fn bl3361_alt_left_goes_back() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    nav(&mut s, 1, 0);
    assert_eq!(s.selected, Some((1, 0)));

    // Alt+Left should go back to (0, 1).
    assert!(
        s.key_with_mods(KEY_LEFT, false, true),
        "BL3361: Alt+Left must return true"
    );
    assert_eq!(
        s.selected,
        Some((0, 1)),
        "BL3361: must navigate back to previous topic"
    );
}

#[test]
fn bl3361_alt_left_five_times_traverses_history() {
    let mut s = HelpState::new();
    // Navigate 5 topics deep.
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    nav(&mut s, 1, 0);
    nav(&mut s, 1, 1);
    nav(&mut s, 2, 0);
    nav(&mut s, 2, 1);
    assert_eq!(s.selected, Some((2, 1)));

    // Press Alt+Left 5 times.
    for i in 0..5 {
        assert!(
            s.key_with_mods(KEY_LEFT, false, true),
            "BL3361: Alt+Left #{} must succeed",
            i + 1
        );
    }
    // Should be back at the first topic (0, 0).
    assert_eq!(
        s.selected,
        Some((0, 0)),
        "BL3361: 5x Alt+Left must return to first topic"
    );
}

#[test]
fn bl3361_alt_left_at_start_does_nothing() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    // At history start (pos 0), Alt+Left must not navigate.
    assert!(
        !s.key_with_mods(KEY_LEFT, false, true),
        "BL3361: Alt+Left at history start must return false"
    );
    assert_eq!(s.selected, Some((0, 0)), "selection must not change");
}

#[test]
fn bl3361_can_go_back_false_at_start() {
    let mut s = HelpState::new();
    assert!(
        !s.can_go_back(),
        "BL3361: can_go_back must be false with empty history"
    );

    nav(&mut s, 0, 0);
    assert!(
        !s.can_go_back(),
        "BL3361: can_go_back must be false after first selection (no prior)"
    );

    nav(&mut s, 0, 1);
    assert!(
        s.can_go_back(),
        "BL3361: can_go_back must be true after second selection"
    );
}

#[test]
fn bl3361_alt_right_goes_forward_after_back() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    nav(&mut s, 1, 0);

    // Go back once.
    s.key_with_mods(KEY_LEFT, false, true);
    assert_eq!(s.selected, Some((0, 1)));

    // Alt+Right should go forward to (1, 0).
    assert!(
        s.key_with_mods(KEY_RIGHT, false, true),
        "BL3361: Alt+Right must return true after back"
    );
    assert_eq!(
        s.selected,
        Some((1, 0)),
        "BL3361: Alt+Right must restore forward topic"
    );
}

#[test]
fn bl3361_alt_right_at_tip_does_nothing() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    // At history tip, Alt+Right must not navigate.
    assert!(
        !s.key_with_mods(KEY_RIGHT, false, true),
        "BL3361: Alt+Right at tip must return false"
    );
    assert_eq!(s.selected, Some((0, 1)));
}

#[test]
fn bl3361_can_go_forward_false_at_tip() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    assert!(
        !s.can_go_forward(),
        "BL3361: can_go_forward must be false at history tip"
    );

    s.key_with_mods(KEY_LEFT, false, true);
    assert!(
        s.can_go_forward(),
        "BL3361: can_go_forward must be true after going back"
    );
}

#[test]
fn bl3361_crossfade_starts_on_navigation() {
    let mut s = HelpState::new();
    assert!(!s.is_crossfading(), "no crossfade before any navigation");

    nav(&mut s, 0, 0);
    assert!(
        s.is_crossfading(),
        "BL3361: crossfade must start on select_subtopic"
    );
}

#[test]
fn bl3361_crossfade_completes_by_140ms() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    assert!(s.is_crossfading());

    // Wait for crossfade duration.
    std::thread::sleep(std::time::Duration::from_millis(CROSSFADE_MS + 10));
    assert!(
        !s.is_crossfading(),
        "BL3361: crossfade must complete by {} ms",
        CROSSFADE_MS
    );
}

#[test]
fn bl3361_crossfade_progress_reaches_one() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    let p = s.crossfade_progress();
    assert!((0.0..=1.0).contains(&p), "progress must be in [0, 1]");

    std::thread::sleep(std::time::Duration::from_millis(CROSSFADE_MS + 10));
    assert!(
        (s.crossfade_progress() - 1.0).abs() < f32::EPSILON,
        "BL3361: progress must reach 1.0 after {} ms",
        CROSSFADE_MS
    );
}

#[test]
fn bl3361_plain_left_without_alt_does_not_go_back() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    // Plain Left (no Alt) should NOT trigger back navigation.
    let result = s.key_with_mods(KEY_LEFT, false, false);
    // It may or may not consume the key for sidebar nav, but must NOT go back.
    assert_eq!(
        s.selected,
        Some((0, 1)),
        "BL3361: plain Left must not trigger back navigation"
    );
    let _ = result; // suppress unused warning
}

#[test]
fn bl3361_new_navigation_truncates_forward_history() {
    let mut s = HelpState::new();
    nav(&mut s, 0, 0);
    nav(&mut s, 0, 1);
    nav(&mut s, 1, 0);
    // Go back to (0, 1).
    s.key_with_mods(KEY_LEFT, false, true);
    assert_eq!(s.selected, Some((0, 1)));
    // Navigate to a NEW topic — must truncate forward entry (1, 0).
    nav(&mut s, 2, 0);
    assert!(
        !s.can_go_forward(),
        "BL3361: new navigation must truncate forward history"
    );
    assert_eq!(s.selected, Some((2, 0)));
}

#[test]
fn bl3361_crossfade_constant_is_140ms() {
    assert_eq!(
        CROSSFADE_MS, 140,
        "BL3361: crossfade must use fast token (140 ms per look-and-feel §9)"
    );
}

#[test]
fn bl3361_history_max_depth_is_50() {
    assert_eq!(
        HISTORY_MAX_DEPTH, 50,
        "BL3361: history depth must be capped at 50 entries"
    );
}
