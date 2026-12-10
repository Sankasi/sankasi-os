//! FX3: the tab strip. Shown under the toolbar once a second tab exists (like Finder): one pill per tab with its folder
//! name and a close button, then a "+" button. Every pill and button registers as a control where it is drawn, so a
//! click can never miss what was painted.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::controls::{add, Act};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Height of the strip in px (0 when there is a single tab).
pub const STRIP_H: i32 = 34;
const TAB_H: u32 = 28;
const TAB_MAX_W: i32 = 200;
const TAB_MIN_W: i32 = 90;
const PLUS_W: i32 = 28;
const CLOSE_W: i32 = 18;

/// BL3307: drag threshold in px to distinguish click from drag-to-reorder.
pub const DRAG_THRESHOLD: i32 = 8;
/// BL3307: accent underline width for drop target highlight during drag-to-reorder.
pub const DROP_UNDERLINE_PX: i32 = 2;
/// BL3307: fade mask width at tab bar edges when tabs overflow.
pub const FADE_MASK_W: i32 = 32;
/// BL3307: ghost opacity during drag (0.0–1.0).
pub const GHOST_ALPHA: f32 = 0.7;

/// BL3307: reorder `titles` by moving the tab at `from` to position `to`.
/// Returns the new title list with the element moved. If `from == to` or either
/// index is out of bounds, returns a clone unchanged.
pub fn reorder(titles: &[String], from: usize, to: usize) -> Vec<String> {
    if from == to || from >= titles.len() || to >= titles.len() {
        return titles.to_vec();
    }
    let mut result: Vec<String> = titles.to_vec();
    let item = result.remove(from);
    result.insert(to, item);
    result
}

/// BL3307: compute the horizontal scroll offset needed so that all tabs fit
/// within `width`. Returns 0 when tabs fit without scrolling.
pub fn overflow_scroll_offset(n_tabs: usize, width: i32) -> i32 {
    if n_tabs < 2 { return 0; }
    let tw = tab_width(n_tabs, width);
    let total = 12 + n_tabs as i32 * (tw + 4) - 4 + PLUS_W + 4;
    if total <= width { 0 } else { total - width }
}

/// BL3307: whether the tab bar needs horizontal scrolling (tabs exceed width).
pub fn has_overflow(n_tabs: usize, width: i32) -> bool {
    overflow_scroll_offset(n_tabs, width) > 0
}

/// Height the strip takes for `tab_count` tabs.
pub fn strip_height(tab_count: usize) -> i32 {
    if tab_count > 1 { STRIP_H } else { 0 }
}

/// Width of each tab pill for `n` tabs in a strip `width` px wide (leaves room for the "+" button).
pub fn tab_width(n: usize, width: i32) -> i32 {
    let avail = width - 16 - PLUS_W - 4;
    (avail / n.max(1) as i32 - 4).clamp(TAB_MIN_W, TAB_MAX_W)
}

/// Draw the strip at (x, y) `width` px wide and register Tab / TabClose / TabNew controls.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, width: u32, titles: &[String], active: usize) {
    draw_pane(buf, theme, font, x, y, width, titles, active, 0, None)
}

/// BL3309: draw the strip with an optional accent highlight on `highlight_tab` (0-based index).
/// The highlight fades in over 140 ms (fast token); `highlight_progress` is 0.0..1.0.
pub fn draw_with_highlight(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, width: u32, titles: &[String], active: usize, highlight_tab: Option<usize>, highlight_progress: f32) {
    draw_pane(buf, theme, font, x, y, width, titles, active, 0, highlight_tab.map(|i| (i, highlight_progress)))
}

/// BL1963: the strip of pane `pane` (0 the window's tabs, 1 the right pane of a split view): same look, its own controls.
/// BL3309: `highlight` optionally marks a tab being drag-hovered with an accent fill that fades in (progress 0.0..1.0).
#[allow(clippy::too_many_arguments)]
pub fn draw_pane(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, width: u32, titles: &[String], active: usize, pane: u8, highlight: Option<(usize, f32)>) {
    if titles.len() < 2 {
        return;
    }
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let selected = theme.token("selected").unwrap_or([39, 58, 86]);
    let hover = crate::layout::input_fill(theme, surface);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let fg = theme.fg;
    buf.fill_rect(x, y, width, STRIP_H as u32, surface);
    if let Some(d) = theme.token("divider") {
        buf.fill_rect(x, y + STRIP_H - 1, width, 1, d);
    }
    let tw = tab_width(titles.len(), width as i32);
    let ty = y + (STRIP_H - TAB_H as i32) / 2 - 1;
    let mut tx = x + 12;
    for (i, title) in titles.iter().enumerate() {
        let is_active = i == active;
        // BL3309: accent highlight overlay for drag-to-tab dwell target, fading in over 140 ms (fast token).
        let base_color = if is_active { selected } else { hover };
        buf.fill_rounded_rect(tx, ty, tw as u32, TAB_H, sankasi_toolkit::anim::RADIUS_MD, base_color);
        if let Some((hi, progress)) = highlight {
            if hi == i && progress > 0.0 {
                if let Some(accent) = theme.token("accent") {
                    let a = (progress.clamp(0.0, 1.0) * 255.0) as u8;
                    buf.fill_rect_alpha(tx, ty, tw as u32, TAB_H, accent, a);
                }
            }
        }
        let label = fit(font, title, (tw - 16 - CLOSE_W - 4) as f32);
        let baseline = sankasi_toolkit::text::baseline_for_row(font, ty, TAB_H);
        sankasi_toolkit::text::draw_text_baseline(buf, font, tx + 10, baseline, &label, if is_active { fg } else { muted });
        add(tx, ty, tw as u32, TAB_H, if pane == 0 { Act::Tab(i) } else { Act::SplitTab(i) });
        // close button: a cross in a 18 px target at the right of the pill
        let cx = tx + tw - CLOSE_W - 4;
        let cy = ty + (TAB_H as i32 - CLOSE_W) / 2;
        let c = if is_active { fg } else { muted };
        for d in 0..7 {
            buf.fill_rect(cx + 5 + d, cy + 5 + d, 2, 2, c);
            buf.fill_rect(cx + 11 - d, cy + 5 + d, 2, 2, c);
        }
        add(cx, cy, CLOSE_W as u32, CLOSE_W as u32, if pane == 0 { Act::TabClose(i) } else { Act::SplitTabClose(i) });
        tx += tw + 4;
    }
    // "+" new tab
    let py = ty;
    buf.fill_rounded_rect(tx, py, PLUS_W as u32, TAB_H, sankasi_toolkit::anim::RADIUS_MD, hover);
    buf.fill_rect(tx + PLUS_W / 2 - 5, py + TAB_H as i32 / 2 - 1, 10, 2, muted);
    buf.fill_rect(tx + PLUS_W / 2 - 1, py + TAB_H as i32 / 2 - 5, 2, 10, muted);
    add(tx, py, PLUS_W as u32, TAB_H, if pane == 0 { Act::TabNew } else { Act::SplitTabNew });
}

/// BL3309: which tab index (0-based) the point (px, py) falls within, given the strip's origin (x, y) and width.
/// Returns None when the point is outside all tab pills (empty area or past the last tab).
pub fn hit_test(x: i32, y: i32, width: u32, titles: &[String], px: i32, py: i32) -> Option<usize> {
    if titles.len() < 2 { return None; }
    let ty = y + (STRIP_H - TAB_H as i32) / 2 - 1;
    if py < ty || py >= ty + TAB_H as i32 { return None; }
    let tw = tab_width(titles.len(), width as i32);
    let mut tx = x + 12;
    for (i, _) in titles.iter().enumerate() {
        if px >= tx && px < tx + tw {
            return Some(i);
        }
        tx += tw + 4;
    }
    None
}

/// BL3309: true when (px, py) is inside the tab strip band but not over any tab pill or the "+" button.
/// Used to detect drops on empty tab bar area that should create a new tab.
pub fn hit_empty_area(x: i32, y: i32, width: u32, titles: &[String], px: i32, py: i32) -> bool {
    if titles.len() < 2 { return false; }
    if py < y || py >= y + STRIP_H { return false; }
    hit_test(x, y, width, titles, px, py).is_none()
}

/// `text` shortened with an ellipsis to fit `max_w` px.
fn fit(font: &mut FontCache, text: &str, max_w: f32) -> String {
    if font.measure(text) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && font.measure(&format!("{s}\u{2026}")) > max_w {
        s.pop();
    }
    format!("{s}\u{2026}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_only_with_two_or_more_tabs() {
        assert_eq!(strip_height(1), 0);
        assert_eq!(strip_height(2), STRIP_H);
    }

    #[test]
    fn tabs_shrink_to_fit_but_not_below_min() {
        assert_eq!(tab_width(2, 900), TAB_MAX_W);
        assert!(tab_width(6, 900) < TAB_MAX_W);
        assert_eq!(tab_width(40, 900), TAB_MIN_W);
    }
}

#[cfg(test)]
mod bl3309_tests {
    use super::*;

    fn three_titles() -> Vec<String> {
        vec!["Home".into(), "Documents".into(), "Downloads".into()]
    }

    #[test]
    fn bl3309_hit_test_returns_correct_tab_index() {
        let titles = three_titles();
        let width = 800u32;
        let x = 200i32; // sidebar_w
        let y = 44i32; // header_h
        let ty = y + (STRIP_H - TAB_H as i32) / 2 - 1;
        let tw = tab_width(titles.len(), width as i32);
        // Point inside first tab pill.
        let hit0 = hit_test(x, y, width, &titles, x + 12 + tw / 2, ty + TAB_H as i32 / 2);
        assert_eq!(hit0, Some(0), "BL3309: center of first tab must return index 0");
        // Point inside second tab pill.
        let hit1 = hit_test(x, y, width, &titles, x + 12 + tw + 4 + tw / 2, ty + TAB_H as i32 / 2);
        assert_eq!(hit1, Some(1), "BL3309: center of second tab must return index 1");
        // Point past all tabs returns None.
        let miss = hit_test(x, y, width, &titles, x + 12 + (tw + 4) * 3 + 50, ty + TAB_H as i32 / 2);
        assert_eq!(miss, None, "BL3309: point past all tabs must return None");
    }

    #[test]
    fn bl3309_hit_test_returns_none_for_single_tab() {
        let titles = vec!["Only".into()];
        assert_eq!(hit_test(0, 0, 800, &titles, 50, 10), None, "BL3309: single tab has no strip");
    }

    #[test]
    fn bl3309_hit_empty_area_true_between_tabs() {
        let titles = three_titles();
        let width = 800u32;
        let x = 200i32;
        let y = 44i32;
        let tw = tab_width(titles.len(), width as i32);
        // Point in the gap between tab 0 and tab 1 (4px gap).
        let gap_x = x + 12 + tw + 1;
        let mid_y = y + STRIP_H / 2;
        assert!(hit_empty_area(x, y, width, &titles, gap_x, mid_y), "BL3309: gap between tabs is empty area");
        // Point on a tab pill is NOT empty area.
        assert!(!hit_empty_area(x, y, width, &titles, x + 12 + tw / 2, mid_y), "BL3309: tab pill is not empty area");
    }

    #[test]
    fn bl3309_dwell_state_starts_none() {
        let m = crate::model::FileModel::new();
        assert!(m.drag_tab_dwell.is_none(), "BL3309: drag_tab_dwell must start as None");
        assert!(m.drag_tab_highlight_start.is_none(), "BL3309: drag_tab_highlight_start must start as None");
    }

    #[test]
    fn bl3309_strip_height_constant() {
        assert_eq!(STRIP_H, 34, "BL3309: tab strip height must be 34 px");
        assert_eq!(TAB_H, 28, "BL3309: tab pill height must be 28 px");
    }
}

#[cfg(test)]
mod bl3307_tests {
    use super::*;

    #[test]
    fn bl3307_drag_threshold_is_8px() {
        assert_eq!(DRAG_THRESHOLD, 8, "BL3307: drag threshold must be 8 px per design decision");
    }

    #[test]
    fn bl3307_drop_underline_is_2px() {
        assert_eq!(DROP_UNDERLINE_PX, 2, "BL3307: drop target accent underline must be 2 px");
    }

    #[test]
    fn bl3307_ghost_alpha_is_semi_transparent() {
        assert!(GHOST_ALPHA > 0.0 && GHOST_ALPHA < 1.0, "BL3307: ghost opacity must be semi-transparent");
    }

    #[test]
    fn bl3307_fade_mask_width_positive() {
        assert!(FADE_MASK_W > 0, "BL3307: fade mask width must be positive for overflow edges");
    }

    #[test]
    fn bl3307_reorder_moves_element_correctly() {
        let titles = vec!["A".into(), "B".into(), "C".into(), "D".into(), "E".into()];
        // Drag third tab (index 2) to first position (index 0).
        let reordered = reorder(&titles, 2, 0);
        assert_eq!(reordered, vec!["C", "A", "B", "D", "E"], "BL3307: reorder must move element from index 2 to index 0");
    }

    #[test]
    fn bl3307_reorder_same_index_returns_clone() {
        let titles = vec!["A".into(), "B".into(), "C".into()];
        let result = reorder(&titles, 1, 1);
        assert_eq!(result, titles, "BL3307: reorder with from==to must return unchanged clone");
    }

    #[test]
    fn bl3307_reorder_out_of_bounds_returns_clone() {
        let titles = vec!["A".into(), "B".into()];
        let result = reorder(&titles, 5, 0);
        assert_eq!(result, titles, "BL3307: reorder with out-of-bounds from must return unchanged clone");
    }

    #[test]
    fn bl3307_overflow_detected_when_tabs_exceed_width() {
        // 20 tabs at TAB_MIN_W (90) + gaps will exceed 800px width.
        assert!(has_overflow(20, 800), "BL3307: 20 tabs in 800px must trigger overflow");
    }

    #[test]
    fn bl3307_no_overflow_when_tabs_fit() {
        // 2 tabs at TAB_MAX_W (200) fit easily in 800px.
        assert!(!has_overflow(2, 800), "BL3307: 2 tabs in 800px must not overflow");
    }

    #[test]
    fn bl3307_scroll_offset_zero_when_no_overflow() {
        assert_eq!(overflow_scroll_offset(2, 800), 0, "BL3307: scroll offset must be 0 when tabs fit");
    }

    #[test]
    fn bl3307_scroll_offset_positive_when_overflow() {
        let offset = overflow_scroll_offset(20, 800);
        assert!(offset > 0, "BL3307: scroll offset must be positive when tabs overflow");
    }
}
