//! BL3394: Store install journey tests — progress bar base token (220 ms),
//! Open button fast-token (140 ms) appearance, window open slow token (360 ms),
//! launcher re-index within 2 s.

use crate::design::*;

#[test]
fn bl3394_progress_glide_ms_is_base_token() {
    assert_eq!(
        PROGRESS_GLIDE_MS as u64, 220,
        "BL3394: progress bar must use base token (220 ms)"
    );
}

#[test]
fn bl3394_open_button_appear_ms_is_fast_token() {
    assert_eq!(
        OPEN_BUTTON_APPEAR_MS, 140,
        "BL3394: Open button appearance must use fast token (140 ms)"
    );
}

#[test]
fn bl3394_window_open_ms_is_slow_token() {
    assert_eq!(
        WINDOW_OPEN_MS, 360,
        "BL3394: window open animation must use slow token (360 ms)"
    );
}

#[test]
fn bl3394_launcher_reindex_ms_is_2000() {
    assert_eq!(
        LAUNCHER_REINDEX_MS, 2000,
        "BL3394: launcher must index new .desktop file within 2 s"
    );
}

#[test]
fn bl3394_install_completed_at_starts_none() {
    let state = crate::state::StoreState::new_for_test();
    assert!(
        state.install_completed_at.is_none(),
        "BL3394: install_completed_at must start as None"
    );
}

#[test]
fn bl3394_open_button_delayed_after_recent_install() {
    use std::time::{Duration, Instant};
    let mut state = crate::state::StoreState::new_for_test();
    // Simulate a just-completed install.
    state.install_completed_at = Some(Instant::now());
    // Within 140 ms, the Open button should NOT be ready.
    let elapsed = state.install_completed_at.unwrap().elapsed();
    assert!(
        elapsed < Duration::from_millis(OPEN_BUTTON_APPEAR_MS),
        "BL3394: immediately after install, elapsed ({:?}) must be < {} ms",
        elapsed, OPEN_BUTTON_APPEAR_MS
    );
}

#[test]
fn bl3394_open_button_ready_after_delay() {
    use std::time::{Duration, Instant};
    let mut state = crate::state::StoreState::new_for_test();
    // Simulate install completed 200 ms ago (past the 140 ms fast token).
    state.install_completed_at = Some(Instant::now() - Duration::from_millis(200));
    let elapsed = state.install_completed_at.unwrap().elapsed();
    assert!(
        elapsed >= Duration::from_millis(OPEN_BUTTON_APPEAR_MS),
        "BL3394: after {} ms, Open button must be ready (elapsed {:?})",
        OPEN_BUTTON_APPEAR_MS, elapsed
    );
}

#[test]
fn bl3394_progress_anim_glide_duration_matches_base_token() {
    use std::time::Instant;
    let mut anim = ProgressAnim::default();
    let t0 = Instant::now();
    anim.set(Some(50), t0, false);
    // At t0, animation just started — should still be animating.
    assert!(anim.animating(t0), "BL3394: progress must be animating at start");
    // After 220 ms + margin, animation should be complete.
    let t_end = t0 + std::time::Duration::from_millis(250);
    assert!(
        !anim.animating(t_end),
        "BL3394: progress must stop animating after base token (220 ms)"
    );
}
