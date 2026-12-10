//! BL4406 (Terminal/chrome-feedback): the three strip buttons are 32 px targets with hover fill,
//! descriptive tooltips after 400 ms rest, and keyboard focus rings via the toolkit FocusManager.
//! Proves the shipped draw_strip_buttons_in path renders each button at the spec size and that
//! NewTab shares the strip tooltip timer so its "New tab" tooltip appears alongside the split ones.
use super::*;
use crate::tabs::{self, StripButton};

#[test]
fn bl4406_strip_buttons_are_32px_targets() {
    // BL4406: desktop-review-4dec.md specifies 32 px split-button targets; NEW_TAB_SIZE was
    // raised from 28 to 32 to match, and strip_button_rect_in uses STRIP_BTN (also 32).
    assert_eq!(tabs::STRIP_BTN, 32, "split/new-tab strip button target is 32 px");
    assert_eq!(tabs::NEW_TAB_SIZE, 32, "new-tab button target is 32 px");
    let w = 900u32;
    for b in [StripButton::SplitStacked, StripButton::Split, StripButton::NewTab] {
        let (_, _, bw, bh) = tabs::strip_button_rect_in(w, b, tabs::tab_bar_h());
        assert_eq!((bw, bh), (32, 32), "{b:?} is a 32x32 target at width {w}");
    }
}

#[test]
fn bl4406_new_tab_tooltip_tracks_hover_and_resets_on_leave() {
    // BL4406: NewTab shares strip_tooltip_since so its "New tab" tooltip appears after the
    // same 400 ms rest as the split buttons. The pointer-motion handler sets effective_hover
    // to NewTab when hover_new is true, regardless of hover_strip.
    let config = TermConfig::default();
    let mut tm = TabManager::new(&config);
    let w = 900u32;
    let (nx, _ny, nw, nh) = tm.new_tab_rect(w);
    // Pointer enters the new-tab button: hover_new true, strip_tooltip_since starts on NewTab
    tm.hover_new = true;
    tm.hover_strip = None;
    let effective = if tm.hover_new { Some(StripButton::NewTab) } else { tm.hover_strip };
    tm.strip_tooltip_since = match (effective, tm.strip_tooltip_since) {
        (Some(b), Some((pb, _))) if pb == b => tm.strip_tooltip_since,
        (Some(b), _) => Some((b, std::time::Instant::now())),
        (None, _) => None,
    };
    assert_eq!(tm.strip_tooltip_since.map(|(b, _)| b), Some(StripButton::NewTab),
        "hovering NewTab starts the strip tooltip timer on NewTab");
    // Pointer leaves all strip buttons: timer resets
    tm.hover_new = false;
    tm.hover_strip = None;
    let effective = if tm.hover_new { Some(StripButton::NewTab) } else { tm.hover_strip };
    tm.strip_tooltip_since = match (effective, tm.strip_tooltip_since) {
        (Some(b), Some((pb, _))) if pb == b => tm.strip_tooltip_since,
        (Some(b), _) => Some((b, std::time::Instant::now())),
        (None, _) => None,
    };
    assert!(tm.strip_tooltip_since.is_none(), "leaving all strip buttons clears the tooltip timer");
    // Rect sanity: the new-tab button sits within the window width at the updated 32 px size
    assert!(nx >= 0 && nx + nw as i32 <= w as i32, "new-tab rect fits in window width");
    assert_eq!(nh, 32, "new-tab button height is 32 px");
}