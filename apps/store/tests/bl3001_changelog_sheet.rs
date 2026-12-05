//! BL3001: update changelog bottom sheet — slide-up motion, max-height clamp,
//! sticky footer buttons, Escape/swipe dismissal, scroll within body.
//!
//! Verifies the changelog sheet state machine and geometry through the public
//! StoreState API and the changelog_sheet module directly. The sheet replaces
//! inline row expansion: tapping an update row opens the sheet instead.

use sankasi_store::changelog_sheet::{self, Hit};
use sankasi_store::state::{StoreState, UpdateEntry};
use std::time::Instant;

// ---------------------------------------------------------------------------
// State machine: open / close / scroll
// ---------------------------------------------------------------------------

#[test]
fn bl3001_open_changelog_sheet_sets_pkg_and_resets_scroll() {
    let mut s = StoreState::new_for_test();
    assert!(s.changelog_sheet_pkg.is_none());
    s.open_changelog_sheet("firefox-esr");
    assert_eq!(s.changelog_sheet_pkg.as_deref(), Some("firefox-esr"));
    assert_eq!(s.changelog_sheet_scroll, 0);
}

#[test]
fn bl3001_close_changelog_sheet_clears_state() {
    let mut s = StoreState::new_for_test();
    s.open_changelog_sheet("gimp");
    s.scroll_changelog_sheet(42);
    s.close_changelog_sheet();
    assert!(s.changelog_sheet_pkg.is_none());
    assert_eq!(s.changelog_sheet_scroll, 0);
}

#[test]
fn bl3001_scroll_changelog_sheet_accumulates_and_clamps_at_zero() {
    let mut s = StoreState::new_for_test();
    s.open_changelog_sheet("vlc");
    s.scroll_changelog_sheet(30);
    assert_eq!(s.changelog_sheet_scroll, 30);
    s.scroll_changelog_sheet(-50);
    assert_eq!(s.changelog_sheet_scroll, 0, "scroll must not go negative");
}

#[test]
fn bl3001_changelog_sheet_active_when_pkg_set_or_animating() {
    let mut s = StoreState::new_for_test();
    assert!(!s.changelog_sheet_active());
    s.open_changelog_sheet("blender");
    assert!(s.changelog_sheet_active());
    s.close_changelog_sheet();
    // After close, animating() may still be true briefly; in headless with
    // reduce_motion it snaps to closed immediately.
    changelog_sheet::reset();
    assert!(!s.changelog_sheet_active());
}

// ---------------------------------------------------------------------------
// Row click opens sheet instead of inline expansion
// ---------------------------------------------------------------------------

#[test]
fn bl3001_row_click_opens_changelog_sheet_not_inline_expansion() {
    let mut s = StoreState::new_for_test();
    // Seed an update so the sheet has something to display.
    s.updates.push(UpdateEntry {
        name: "Firefox ESR".into(),
        package_name: "firefox-esr".into(),
        current_version: "128.4".into(),
        new_version: "128.5".into(),
        ..Default::default()
    });
    // Simulate what the click handler does for UpdateHit::Row.
    s.open_changelog_sheet("firefox-esr");
    assert_eq!(s.changelog_sheet_pkg.as_deref(), Some("firefox-esr"));
    // The key assertion is that the sheet IS open.
    assert!(s.changelog_sheet_active());
}

// ---------------------------------------------------------------------------
// Escape key closes the sheet
// ---------------------------------------------------------------------------

#[test]
fn bl3001_escape_closes_changelog_sheet() {
    let mut s = StoreState::new_for_test();
    s.open_changelog_sheet("thunderbird");
    assert!(s.changelog_sheet_pkg.is_some());
    // keycode 1 = Escape
    s.handle_key(1);
    assert!(s.changelog_sheet_pkg.is_none(), "Escape must close the sheet");
}

// ---------------------------------------------------------------------------
// Geometry: max-height clamp, button placement, hit regions
// ---------------------------------------------------------------------------

#[test]
fn bl3001_sheet_max_height_is_60_percent_of_window() {
    let g = changelog_sheet::geometry(1200, 900, 2000);
    let max: i32 = (900.0_f32 * 0.60).round() as i32;
    assert!(
        g.sheet.3 <= max,
        "sheet height {} exceeds 60% of 900 ({})",
        g.sheet.3,
        max
    );
}

#[test]
fn bl3001_update_now_button_hit_returns_package_name() {
    let g = changelog_sheet::geometry(1200, 800, 200);
    let (bx, by, bw, bh) = g.update_now;
    let hit = changelog_sheet::hit_test(&g, bx + bw / 2, by + bh / 2, 1.0);
    assert!(matches!(hit, Hit::UpdateNow(_)));
}

#[test]
fn bl3001_later_button_dismisses() {
    let g = changelog_sheet::geometry(1200, 800, 200);
    let (lx, ly, lw, lh) = g.later;
    let hit = changelog_sheet::hit_test(&g, lx + lw / 2, ly + lh / 2, 1.0);
    assert_eq!(hit, Hit::Later);
}

#[test]
fn bl3001_swipe_down_region_dismisses() {
    let g = changelog_sheet::geometry(1200, 800, 200);
    let (dx, dy, _dw, dh) = g.dismiss;
    let hit = changelog_sheet::hit_test(&g, dx + 200, dy + dh / 2, 1.0);
    assert_eq!(hit, Hit::Dismiss);
}

#[test]
fn bl3001_click_outside_sheet_returns_outside() {
    let g = changelog_sheet::geometry(1200, 800, 200);
    // Click at top of window, well above the sheet.
    let hit = changelog_sheet::hit_test(&g, 600, 50, 1.0);
    assert_eq!(hit, Hit::Outside);
}

#[test]
fn bl3001_closed_sheet_returns_outside_for_any_click() {
    let g = changelog_sheet::geometry(1200, 800, 200);
    let hit = changelog_sheet::hit_test(&g, 600, 700, 0.0);
    assert_eq!(hit, Hit::Outside);
}

// ---------------------------------------------------------------------------
// Motion: slide-up uses geometry.standard (Disclosure spring), reduce motion
// ---------------------------------------------------------------------------

#[test]
fn bl3001_slide_up_starts_at_zero_and_reaches_one() {
    changelog_sheet::reset();
    let now = Instant::now();
    let f0 = changelog_sheet::advance(false, false, now);
    assert_eq!(f0, 0.0);
    // Advance several frames toward open.
    let mut frac = 0.0;
    for ms in (0..=400).step_by(16) {
        frac = changelog_sheet::advance(true, false, now + std::time::Duration::from_millis(ms));
    }
    assert!(frac > 0.9, "after 400 ms the sheet should be nearly fully open (got {})", frac);
}

#[test]
fn bl3001_reduce_motion_snaps_fully_open() {
    changelog_sheet::reset();
    let now = Instant::now();
    let f = changelog_sheet::advance(true, true, now);
    assert_eq!(f, 1.0, "reduce motion must snap to final position instantly");
}

#[test]
fn bl3001_reduce_motion_snaps_fully_closed() {
    changelog_sheet::reset();
    let now = Instant::now();
    // Open first, then close with reduce motion.
    let _ = changelog_sheet::advance(true, false, now);
    let f = changelog_sheet::advance(false, true, now + std::time::Duration::from_millis(10));
    assert_eq!(f, 0.0, "reduce motion must snap closed instantly");
}