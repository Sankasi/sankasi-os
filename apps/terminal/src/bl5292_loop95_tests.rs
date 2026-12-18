//! BL5292 (defect/11-terminal, P0) loop #95, review 2026-12-16-2145 (11-terminal, 2/5): "Folder/path text begins underneath the
//! traffic lights and is obscured by them. Session identity and dimensions need their own reserved slot after the control cluster."
//!
//! The single-session title row (BL9984) blitted its folder artwork at x = 12 and drew the cwd/shell/dimensions title at x = 36,
//! both inside the compositor's round-button cluster (the row keeps 72 px clear of it for the tabs and controls). These tests
//! check the acceptance on pixels: nothing of the session identity is painted in the traffic-light zone, the identity owns the
//! slot after it in both looks and on either side the buttons stand, and a title too long for the slot is cut with an ellipsis
//! instead of running past it.

use super::*;
use crate::config::TermConfig;
use crate::tabs;
use sankasi_toolkit::titlebar::{self, Buttons, Side};
use sankasi_toolkit::titlebar_toolbar::EDGE;
use sankasi_ui::theme::Theme;

const W: u32 = 900;

/// One tab running in `/home/ciyora/projects/sankasi-os/apps/terminal`, as the row paints it.
fn one_session(width: u32) -> (TabManager, String) {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, width, 600);
    tabs.new_tab(&config);
    let cwd = "/home/ciyora/projects/sankasi-os/apps/terminal".to_string();
    tabs.active_tab_mut().cwd = cwd.clone();
    (tabs, cwd)
}

fn bar(theme: &Theme, width: u32) -> (Renderer, String) {
    let (tabs, cwd) = one_session(width);
    let fill = theme.token("surface").unwrap_or(theme.panel);
    let mut buf = Renderer::new(width, tabs::ROW_H);
    titlerow::draw_single_session_bar(&mut buf, theme, &tabs, fill);
    (buf, cwd)
}

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32) as usize * w as usize + x as usize])
}

/// The painted pixels of a band that differ from the strip fill (the artwork, the title glyphs), as their x range.
fn ink_span(buf: &Renderer, x0: i32, x1: i32, fill: [u8; 3]) -> Option<(i32, i32)> {
    let (_, h) = buf.size();
    let mut lo = None;
    let mut hi = None;
    for y in 0..h as i32 {
        for x in x0..x1 {
            if at(buf, x, y) != fill {
                lo = Some(lo.unwrap_or(x).min(x));
                hi = Some(hi.unwrap_or(x).max(x));
            }
        }
    }
    lo.map(|lo| (lo, hi.unwrap_or(lo)))
}

/// The acceptance: nothing of the folder path or its dimensions is painted under the traffic lights, in either look and with the
/// buttons on either side. The old painter painted the folder artwork from x = 12 and the title from x = 36, inside that zone.
#[test]
fn bl5292_the_session_slot_starts_after_the_traffic_lights_in_both_looks_and_on_either_side() {
    for theme in [Theme::dark(), Theme::light()] {
        let fill = theme.token("surface").unwrap_or(theme.panel);
        for side in [Side::Left, Side::Right] {
            tabs::set_unified(true, tabs::UNIFIED_INSET_HINT);
            // the painter reads the side the compositor's buttons stand on from the row's buttons
            crate::bl9958_row::set_buttons_side(side);
            let buttons = crate::bl9958_row::buttons();
            assert_eq!((buttons.side, buttons.inset), (side, tabs::UNIFIED_INSET_HINT));
            let (slot_x, slot_w) = titlerow::session_slot(buttons, W, EDGE);
            let (buf, cwd) = bar(&theme, W);
            let zone = match side {
                Side::Left => (0, buttons.inset as i32),
                Side::Right => (W as i32 - buttons.inset as i32, W as i32),
            };
            assert_eq!(ink_span(&buf, zone.0, zone.1, fill), None, "the {} look paints something under the {} traffic lights",
                if theme.dark { "dark" } else { "light" }, if side == Side::Left { "left" } else { "right" });
            let (sx, sw) = (slot_x as i32, slot_w as i32);
            assert!(sx >= zone.1 || sx + sw <= zone.0, "the slot ({slot_x}, {slot_w}) overlaps the {} buttons at {}",
                if side == Side::Left { "left" } else { "right" }, zone.0);
            let (lo, hi) = ink_span(&buf, slot_x, slot_x + slot_w as i32, fill).expect("the session identity is painted in its slot");
            assert!(lo >= slot_x && hi < slot_x + slot_w as i32, "the identity ({lo}..{hi}) leaves its slot {slot_x}..{}", slot_x + slot_w as i32);
            assert!(hi - lo > 100, "the cwd, shell and dimensions are all in the slot: ink {lo}..{hi}");
            assert!(cwd.len() > 20, "the cwd is long enough to overlap the buttons when it starts at 12 px");
        }
    }
}

/// The slot is the row's content after the buttons and short of the window by the app's margin, whatever the buttons ask for.
#[test]
fn bl5292_the_slot_is_the_row_content_after_the_cluster_and_never_below_the_hint() {
    let left = Buttons { side: Side::Left, inset: 72, row_height: tabs::ROW_H };
    assert_eq!(titlerow::session_slot(left, W, EDGE), (72, W - 72 - EDGE));
    let right = Buttons { side: Side::Right, inset: 72, row_height: tabs::ROW_H };
    assert_eq!(titlerow::session_slot(right, W, EDGE), (EDGE as i32, W - EDGE - 72));
    // a compositor that asks for less still gets the row's floor (the same one the row's items are laid against)
    let greedy = Buttons { side: Side::Left, inset: 20, row_height: tabs::ROW_H };
    assert_eq!(titlerow::session_slot(greedy, W, EDGE).0, tabs::UNIFIED_INSET_HINT as i32);
    // the painted row agrees: the painter's slot is the one above
    tabs::set_unified(true, tabs::UNIFIED_INSET_HINT);
    assert_eq!(titlerow::session_slot(crate::bl9958_row::buttons(), W, EDGE), (72, W - 72 - EDGE));
    assert!(titlebar::on_buttons(crate::bl9958_row::buttons(), W, 11, 14), "11 px is on the buttons");
}

/// A title longer than the slot is cut with a trailing ellipsis that itself fits; a title that fits is untouched.
#[test]
fn bl5292_a_title_too_long_for_the_slot_is_cut_with_an_ellipsis() {
    let mut font = FontCache::with_weight(13.0, 500);
    let of = |s: &str| font.measure(s);
    let long = "/home/ciyora/projects/sankasi-os/apps/terminal — zsh — 240×60";
    let short = titlerow::clip_title(long, of(long) + 1.0, of);
    assert_eq!(short, long, "a title that fits is drawn as it is");
    for room in [80.0f32, 200.0, 300.0] {
        let cut = titlerow::clip_title(long, room, of);
        assert!(cut.len() < long.len(), "{room} px keeps the whole title");
        assert!(cut.ends_with('…'), "the cut title is marked: {cut}");
        assert!(of(&cut) <= room + 0.5, "the cut title fits {room} px: {} px in {:?}", of(&cut), cut);
        assert!(!cut.trim_end().ends_with('/') && !cut.contains("  "), "the cut is on a clean boundary: {cut}");
    }
    assert_eq!(titlerow::clip_title(long, 0.0, of), "", "no room, no title");
    // the painter's own slot at 900 px holds the whole title of a 900 px window
    let (tabs, cwd) = one_session(W);
    let title = tabs.active().unwrap().macos_title();
    let (_, slot_w) = titlerow::session_slot(Buttons { side: Side::Left, inset: 72, row_height: tabs::ROW_H }, W, EDGE);
    let room = slot_w.saturating_sub(titlerow::SESSION_ICON + titlerow::SESSION_ICON_GAP) as f32;
    assert_eq!(titlerow::clip_title(&title, room, |s| font.measure(s)), title, "the cwd {cwd} fits its slot at 900 px");
}
