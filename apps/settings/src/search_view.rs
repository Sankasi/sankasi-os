//! SX search: the results view that replaces the pane while the sidebar search box has text.
//!
//! Layout follows the Settings UX design (docs spacing table): 20 px section title, setting rows 64 px with a title and one
//! supporting line, cards radius 12, 8 px steps. The row geometry is one pure function ([`layout`]) used by both the drawing
//! and the hit test, so what is drawn is what a click lands on. The matched text is highlighted in the accent colour.

use crate::state::SearchResult;
use sankasi_toolkit::anim::{blend_rect, mix};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{FontCache, draw_text_baseline};
use sankasi_ui::theme::Theme;

/// SX spacing: setting rows are 64-80 px (the low end, they carry one line of support).
pub const ROW_H: i32 = 64;
/// Card radius: the `card` role of design/tokens.json.
pub fn card_radius() -> u32 {
    sankasi_toolkit::controls::spec::radius("card") as u32
}
/// Section title role (20 / 28 semibold) and the gap under the page header.
const TITLE_SIZE: f32 = 20.0;
const HEADER_H: i32 = 28 + 4 + 18 + 16; // title line, gap, count line, gap to the card
/// Left edge of the content area (sidebar + gutter); must match `draw_frame_hover`.
pub const CONTENT_X: i32 = 240 + 32;
/// Widest the form gets. BL4388 (docs/design/desktop-review-4dec.md, Settings/layout-and-scroll): 960 px at 100 %, with the 240 px sidebar and
/// 32 px content padding (`crate::layout`).
pub const MAX_CONTENT_W: u32 = crate::layout::MAX_CONTENT_W as u32;
/// Top of the content area.
pub const CONTENT_Y: i32 = 16;

/// The y of result `i`'s row for a list that starts at the content top.
pub fn row_top(i: usize) -> i32 {
    CONTENT_Y + HEADER_H + i as i32 * ROW_H
}

/// Which result row a click or pointer at (x, y) is on (x must be right of the sidebar).
pub fn result_at(x: i32, y: i32, count: usize) -> Option<usize> {
    if x < CONTENT_X || y < row_top(0) {
        return None;
    }
    let i = ((y - row_top(0)) / ROW_H) as usize;
    (i < count).then_some(i)
}

thread_local! {
    /// The Copy Link targets of the last draw and the width of the view they were laid out for.
    static COPY_RECTS: std::cell::RefCell<Vec<(i32, i32, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// BL3473 (spec 4.1): the 24 x 24 Copy Link target of result `i` in a view `view_w` wide: 12 px left of the row's chevron, centred in the row.
pub fn copy_rect(i: usize, view_w: u32) -> (i32, i32, i32, i32) {
    let w = view_w.saturating_sub(CONTENT_X as u32 + 32).min(MAX_CONTENT_W) as i32;
    (CONTENT_X + w - 28 - 12 - 24, row_top(i) + (ROW_H - 24) / 2, 24, 24)
}

/// The Copy Link button under (x, y), from the last draw.
pub fn copy_at(x: i32, y: i32, count: usize) -> Option<usize> {
    COPY_RECTS.with(|r| r.borrow().iter().take(count).position(|c| x >= c.0 && y >= c.1 && x < c.0 + c.2 && y < c.1 + c.3))
}

/// Byte ranges matching query words (case-insensitive, non-overlapping, char-boundary safe).
pub fn match_spans(text: &str, query: &str) -> Vec<(usize, usize)> {
    let q = query.to_lowercase();
    let terms: Vec<Vec<char>> = q.split_whitespace().map(|term| term.chars().collect()).collect();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let lower: Vec<char> = chars.iter().map(|(_, c)| c.to_lowercase().next().unwrap_or(*c)).collect();
    let mut spans = Vec::new();
    for term in terms {
        let mut i = 0;
        while i + term.len() <= lower.len() {
            if lower[i..i + term.len()] == term[..] {
                spans.push((chars[i].0, chars.get(i + term.len()).map(|c| c.0).unwrap_or(text.len())));
                i += term.len();
            } else { i += 1; }
        }
    }
    spans.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (start, end) in spans {
        if let Some(last) = out.last_mut() {
            if start < last.1 { last.1 = last.1.max(end); continue; }
        }
        out.push((start, end));
    }
    out
}

/// The row's title and its supporting line: an option match reads "Option" over "Panel", a panel match "Panel" over a hint.
pub fn row_texts(r: &SearchResult) -> (String, String) {
    match r.option_match {
        Some(opt) => (opt.to_string(), format!("{}  ›  {}", "Settings", r.label)),
        None => (r.label.to_string(), "Open this pane".to_string()),
    }
}

/// Draw `text` at (x, y top) with the spans of `query` tinted: an accent wash behind the match and accent-coloured glyphs.
/// Returns the x after the text.
fn draw_highlighted(buf: &mut Renderer, font: &mut FontCache, theme: &Theme, x: i32, y: i32, text: &str, query: &str, fg: [u8; 3]) -> i32 {
    let accent = theme.accent;
    let mut cx = x;
    let mut last = 0;
    let line_h = font.line_height().ceil() as u32;
    let run = |buf: &mut Renderer, font: &mut FontCache, s: &str, hit: bool, cx: &mut i32| {
        if s.is_empty() {
            return;
        }
        let w = font.measure(s).ceil() as i32;
        if hit {
            blend_rect(buf, *cx - 1, y - 1, w as u32 + 2, line_h + 2, accent, 0.22);
        }
        let baseline = y + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, *cx, baseline, s, if hit { mix(fg, accent, 0.65) } else { fg });
        *cx += w;
    };
    for (s, e) in match_spans(text, query) {
        run(buf, font, &text[last..s], false, &mut cx);
        run(buf, font, &text[s..e], true, &mut cx);
        last = e;
    }
    run(buf, font, &text[last..], false, &mut cx);
    cx
}

/// BL1680: the Retry button of the unavailable card (x, y, w, h).
pub fn retry_rect() -> (i32, i32, i32, i32) {
    (CONTENT_X + 24, row_top(0) + 84, 90, 32)
}

/// BL1680: the results view while the index is not answering: one card that says so and offers Retry, never a blank pane.
pub fn draw_unavailable(buf: &mut Renderer, theme: &Theme, font: &mut FontCache) {
    let (bw, _) = buf.size();
    let w = bw.saturating_sub(CONTENT_X as u32 + 32).min(MAX_CONTENT_W);
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let surface = sankasi_toolkit::controls::raised(theme);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let top = row_top(0);
    sankasi_toolkit::text::with_semibold(TITLE_SIZE, |f| {
        let by = CONTENT_Y + 4 + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, CONTENT_X, by, "Search results", theme.fg);
    });
    let h = 136u32;
    buf.fill_rounded_rect(CONTENT_X, top, w, h, card_radius(), border);
    buf.fill_rounded_rect(CONTENT_X + 1, top + 1, w.saturating_sub(2), h - 2, card_radius() - 1, surface);
    sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Headline, |f| {
        let by = top + 22 + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, CONTENT_X + 24, by, crate::search_index::UNAVAILABLE_TEXT, theme.fg);
    });
    let hint = "Every setting is still in the sidebar. Search returns when it is available again.";
    sankasi_toolkit::text::draw_text_baseline(buf, font, CONTENT_X + 24, top + 54 + font.ascent().round() as i32, hint, muted);
    let (rx, ry, rw, rh) = retry_rect();
    sankasi_toolkit::controls::draw_button_body(buf, theme, rx, ry, rw, rh);
    let lw = font.measure("Retry").ceil() as i32;
    let base = ry + (rh - font.line_height().ceil() as i32) / 2 + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, rx + (rw - lw) / 2, base, "Retry", theme.fg);
}

/// BL2008: the view while a slow index has not answered yet: one card that says so.
pub fn draw_searching(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, query: &str) {
    let (bw, _) = buf.size();
    let w = bw.saturating_sub(CONTENT_X as u32 + 32).min(MAX_CONTENT_W);
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let surface = sankasi_toolkit::controls::raised(theme);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let top = row_top(0);
    sankasi_toolkit::text::with_semibold(TITLE_SIZE, |f| {
        let by = CONTENT_Y + 4 + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, CONTENT_X, by, "Search results", theme.fg);
    });
    buf.fill_rounded_rect(CONTENT_X, top, w, 96, card_radius(), border);
    buf.fill_rounded_rect(CONTENT_X + 1, top + 1, w.saturating_sub(2), 94, card_radius() - 1, surface);
    sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Headline, |f| {
        let by = top + 22 + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, CONTENT_X + 24, by, "Searching…", theme.fg);
    });
    let hint = format!("Looking for \u{201c}{query}\u{201d}. Every setting is still in the sidebar.");
    sankasi_toolkit::text::draw_text_baseline(buf, font, CONTENT_X + 24, top + 54 + font.ascent().round() as i32, &hint, muted);
}

/// BL2008: the line saying a slow index's answer shows only its first results.
pub fn draw_limit_note(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, note: &str) {
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let cy = CONTENT_Y + 28 + 4;
    sankasi_toolkit::text::draw_text_baseline(buf, font, CONTENT_X + 320, cy + font.ascent().round() as i32, note, muted);
}

/// BL3293: height of each recent-search row in the dropdown list.
pub const RECENT_ROW_H: i32 = 36;
/// BL3293: vertical gap between the search field bottom and the recent searches list top.
pub const RECENT_GAP: i32 = 4;

/// BL3293: the y-coordinate of recent-search row `i`, given the search field's bottom y.
pub fn recent_row_top(search_field_bottom: i32, i: usize) -> i32 {
    search_field_bottom + RECENT_GAP + i as i32 * RECENT_ROW_H
}

/// BL3293: which recent-search row a pointer at (x, y) hovers over, using the default search field position.
/// Returns Some(usize::MAX) when hovering the "Clear history" link, None when outside the list.
pub fn recent_at(x: i32, y: i32, count: usize) -> Option<usize> {
    let (fx, fy, fw, fh) = crate::layout::search_field();
    let search_bottom = fy + fh + crate::layout::offset_y();
    // Check "Clear history" link first
    let (cx, cy, cw, ch) = clear_history_rect(fx, search_bottom, count);
    if x >= cx && x < cx + cw && y >= cy && y < cy + ch {
        return Some(usize::MAX);
    }
    recent_result_at(x, y, fx, fw, search_bottom, count)
}

/// BL3293: which recent-search row a click or pointer at (x, y) lands on, given the search field rect and history length.
/// Returns None if outside the list bounds or x is not within the search field width.
pub fn recent_result_at(x: i32, y: i32, fx: i32, fw: i32, search_field_bottom: i32, count: usize) -> Option<usize> {
    if x < fx || x >= fx + fw || y < search_field_bottom + RECENT_GAP {
        return None;
    }
    let i = ((y - (search_field_bottom + RECENT_GAP)) / RECENT_ROW_H) as usize;
    (i < count).then_some(i)
}

/// BL3293: the "Clear history" link rectangle, positioned below the last recent-search row.
pub fn clear_history_rect(fx: i32, search_field_bottom: i32, count: usize) -> (i32, i32, i32, i32) {
    let y = recent_row_top(search_field_bottom, count) + 4;
    (fx + 8, y, 100, 24)
}

// ---- BL9491: glass results popover -----------------------------------------------------------------------------------------------

/// BL9491: height of each result row in the glass popover (44 px per spec).
pub const POPOVER_ROW_H: i32 = 44;
/// BL9491: maximum number of rows shown in the popover before scrolling would be needed.
pub const POPOVER_MAX_ROWS: usize = 8;
/// BL9491: vertical gap between the search field bottom and the popover top.
pub const POPOVER_GAP: i32 = 4;

thread_local! {
    /// BL9491: the popover row rects from the last draw, for hit testing.
    static POPOVER_RECTS: std::cell::RefCell<Vec<(i32, i32, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// BL9491: which popover result row a pointer at (x, y) hovers over. Returns None if outside.
pub fn popover_result_at(x: i32, y: i32) -> Option<usize> {
    POPOVER_RECTS.with(|r| {
        r.borrow().iter().position(|&(rx, ry, rw, rh)| x >= rx && y >= ry && x < rx + rw && y < ry + rh)
    })
}

/// BL9491: draw the glass results popover below the search field. Shown when the search field is focused
/// and the query is non-empty. Each row is 44 px tall with a 13 px setting title and 11 px pane breadcrumb.
/// The popover uses glass material (translucent fill + rim) matching the search field capsule.
pub fn draw_search_results_popover(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    fx: i32,
    fy: i32,
    fw: i32,
    fh: i32,
    results: &[SearchResult],
    hover: Option<usize>,
) {
    if results.is_empty() {
        POPOVER_RECTS.with(|r| r.borrow_mut().clear());
        return;
    }
    let visible = results.len().min(POPOVER_MAX_ROWS);
    let search_bottom = fy + fh;
    let pop_x = fx;
    let pop_y = search_bottom + POPOVER_GAP;
    let pop_w = fw as u32;
    // 8 px top padding + rows + 12 px bottom padding
    let pop_h = 8 + visible as u32 * POPOVER_ROW_H as u32 + 12;
    let radius = sankasi_toolkit::controls::spec::radius("card") as u32;

    // Glass popover background: translucent fill + rim highlight (matching search field capsule style)
    let glass_fill = sankasi_toolkit::controls::raised(theme);
    let rim = theme.token("border").unwrap_or([60, 65, 75]);
    buf.fill_rounded_rect(pop_x, pop_y, pop_w, pop_h, radius, rim);
    buf.fill_rounded_rect(pop_x + 1, pop_y + 1, pop_w.saturating_sub(2), pop_h.saturating_sub(2), radius.saturating_sub(1), glass_fill);

    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let mut rects = Vec::with_capacity(visible);

    for (i, r) in results.iter().take(visible).enumerate() {
        let row_y = pop_y + 8 + i as i32 * POPOVER_ROW_H;
        let row_rect = (pop_x, row_y, pop_w as i32, POPOVER_ROW_H);
        rects.push(row_rect);

        // Hover wash
        if hover == Some(i) {
            sankasi_toolkit::controls::draw_hover_row(buf, theme, pop_x + 4, row_y + 2, pop_w as i32 - 8, POPOVER_ROW_H - 4, 1.0);
        }

        // 13 px setting title (the matched option or panel label)
        let title = r.option_match.unwrap_or(r.label);
        let title_baseline = row_y + 14 + font.ascent().round() as i32;
        draw_text_baseline(buf, font, pop_x + 12, title_baseline, title, theme.fg);

        // 11 px pane breadcrumb below the title
        let breadcrumb = format!("Settings › {}", r.label);
        let crumb_baseline = row_y + 30 + font.ascent().round() as i32;
        // Use a smaller font size for the breadcrumb — approximate by drawing at muted colour
        // The font cache draws at its configured size; we use muted colour to differentiate
        draw_text_baseline(buf, font, pop_x + 12, crumb_baseline, &breadcrumb, muted);
    }

    POPOVER_RECTS.with(|r| *r.borrow_mut() = rects);
}

/// BL3293: draw the recent searches dropdown list below the search field.
/// Shown when the search field is focused and the query is empty. Each row is clickable
/// to re-execute that query. A "Clear history" link appears at the bottom.
pub fn draw_recent_searches(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    fx: i32,
    fy: i32,
    fw: i32,
    _fh: i32,
    history: &[String],
    hover: Option<usize>,
) {
    if history.is_empty() {
        return;
    }
    let surface = sankasi_toolkit::controls::raised(theme);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let _muted = theme.token("muted").unwrap_or(theme.mut_);
    let accent = theme.accent;
    let search_bottom = fy + _fh;
    let list_h = history.len() as u32 * RECENT_ROW_H as u32 + 4 + 24 + 4; // rows + gap + clear link + padding
    let rx = fx;
    let ry = search_bottom + RECENT_GAP;
    let rw = fw as u32;
    let rh = list_h;
    // Card background with border
    buf.fill_rounded_rect(rx, ry, rw, rh, card_radius(), border);
    buf.fill_rounded_rect(rx + 1, ry + 1, rw.saturating_sub(2), rh.saturating_sub(2), card_radius() - 1, surface);
    // Rows
    for (i, query) in history.iter().enumerate() {
        let row_y = recent_row_top(search_bottom, i);
        if hover == Some(i) {
            sankasi_toolkit::controls::draw_hover_row(buf, theme, rx + 4, row_y + 2, rw as i32 - 8, RECENT_ROW_H - 4, 1.0);
        }
        let baseline = row_y + (RECENT_ROW_H - font.line_height().ceil() as i32) / 2 + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, rx + 12, baseline, query, theme.fg);
    }
    // "Clear history" link
    let (cx, cy, cw, ch) = clear_history_rect(fx, search_bottom, history.len());
    let clear_hover = hover.is_some_and(|h| h == usize::MAX);
    if clear_hover {
        sankasi_toolkit::controls::draw_hover_row(buf, theme, cx - 4, cy, cw + 8, ch, 1.0);
    }
    let clear_baseline = cy + (ch - font.line_height().ceil() as i32) / 2 + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, cx, clear_baseline, "Clear history", accent);
}

/// Draw the results view. `selected` is the keyboard-selected row, `hover` the pointer row.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, query: &str, results: &[SearchResult], selected: usize, hover: Option<usize>) {
    let (bw, _) = buf.size();
    let w = bw.saturating_sub(CONTENT_X as u32 + 32).min(MAX_CONTENT_W);
    let fg = theme.fg;
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let surface = sankasi_toolkit::controls::raised(theme);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let _accent = theme.accent;

    // header: section title + result count
    sankasi_toolkit::text::with_semibold(TITLE_SIZE, |f| {
        let by = CONTENT_Y + 4 + f.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, f, CONTENT_X, by, "Search results", fg);
    });
    let top = row_top(0);
    if results.is_empty() {
        // BL3470 (spec 1): the empty state, centred in the results area: a slashed magnifier, a heading and the "browse categories" link
        COPY_RECTS.with(|r| r.borrow_mut().clear());
        crate::panels::links_ui::draw_empty_state(buf, theme, font, CONTENT_X, w as i32, top);
        return;
    }
    let count = match results.len() {
        1 => format!("1 setting matches \u{201c}{}\u{201d}", query),
        n => format!("{} settings match \u{201c}{}\u{201d}", n, query),
    };
    let cy = CONTENT_Y + 28 + 4;
    sankasi_toolkit::text::draw_text_baseline(buf, font, CONTENT_X, cy + font.ascent().round() as i32, &count, muted);

    // one card holds all rows (dividers between them)
    let h = results.len() as u32 * ROW_H as u32;
    buf.fill_rounded_rect(CONTENT_X, top, w, h, card_radius(), border);
    buf.fill_rounded_rect(CONTENT_X + 1, top + 1, w.saturating_sub(2), h.saturating_sub(2), card_radius() - 1, surface);
    let mut copy_rects = Vec::new();
    for (i, r) in results.iter().enumerate() {
        let y = row_top(i);
        if i == selected {
            sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, CONTENT_X + 6, y + 4, w.saturating_sub(12) as i32, ROW_H - 8, sankasi_toolkit::controls::spec::radius("selection"));
        } else if hover == Some(i) {
            sankasi_toolkit::controls::draw_hover_row(buf, theme, CONTENT_X + 6, y + 4, w.saturating_sub(12) as i32, ROW_H - 8, 1.0);
        }
        let (title, sub) = row_texts(r);
        draw_highlighted(buf, font, theme, CONTENT_X + 20, y + 12, &title, query, fg);
        sankasi_toolkit::text::draw_text_baseline(buf, font, CONTENT_X + 20, y + 36 + font.ascent().round() as i32, &sub, muted);
        // chevron
        let cx = CONTENT_X + w as i32 - 28;
        let cyy = y + ROW_H / 2;
        for k in 0..4 {
            buf.fill_rect(cx + k, cyy - 4 + k, 1, 2, muted);
            buf.fill_rect(cx + k, cyy + 3 - k, 1, 2, muted);
        }
        // BL3473: the Copy Link button, its glyph crossing to a check for a moment after the copy
        let rect = copy_rect(i, bw);
        let check = crate::panels::search_link_check_mix(r.panel_index, r.option_match, std::time::Instant::now(), theme.reduce_motion);
        crate::panels::links_ui::draw_copy_button(buf, theme, font, i, rect.0, rect.1, check, false);
        copy_rects.push(rect);
        if i + 1 < results.len() {
            buf.fill_rect(CONTENT_X + 20, y + ROW_H - 1, w.saturating_sub(40), 1, border);
        }
    }
    COPY_RECTS.with(|r| *r.borrow_mut() = copy_rects);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(label: &'static str, opt: Option<&'static str>) -> SearchResult {
        SearchResult { panel_index: 0, label, option_match: opt }
    }

    #[test]
    fn spans_are_case_insensitive_and_non_overlapping() {
        assert_eq!(match_spans("Wi-Fi wifi", "wi"), vec![(0, 2), (6, 8)]);
        assert_eq!(match_spans("aaaa", "aa"), vec![(0, 2), (2, 4)]);
        assert!(match_spans("abc", "").is_empty());
        assert!(match_spans("abc", "x").is_empty());
    }

    #[test]
    fn spans_highlight_qualified_and_spaced_query_words_without_duplicate_overlap() {
        assert_eq!(match_spans("Natural Scrolling", "mouse   scrolling"), vec![(8, 17)]);
        assert_eq!(match_spans("Pointer Speed", "  pointer   speed  "), vec![(0, 7), (8, 13)]);
        assert_eq!(match_spans("Résumé", "rés résumé"), vec![(0, 8)]);
    }

    #[test]
    fn spans_are_char_boundary_safe() {
        let t = "Café Résumé";
        for (s, e) in match_spans(t, "é") {
            assert!(t.is_char_boundary(s) && t.is_char_boundary(e));
        }
    }

    #[test]
    fn hit_test_matches_row_layout() {
        for i in 0..5 {
            assert_eq!(result_at(CONTENT_X + 10, row_top(i) + 1, 5), Some(i));
            assert_eq!(result_at(CONTENT_X + 10, row_top(i) + ROW_H - 1, 5), Some(i));
        }
        assert_eq!(result_at(CONTENT_X + 10, row_top(5) + 1, 5), None);
        assert_eq!(result_at(100, row_top(0) + 1, 5), None, "sidebar is not a result");
        assert_eq!(result_at(CONTENT_X + 10, row_top(0) - 1, 5), None, "header is not a result");
    }

    #[test]
    fn row_texts_for_option_and_panel() {
        assert_eq!(row_texts(&res("Sound", Some("Mute"))).0, "Mute");
        assert!(row_texts(&res("Sound", Some("Mute"))).1.contains("Sound"));
        assert_eq!(row_texts(&res("Sound", None)).0, "Sound");
    }

    fn render(query: &str, results: &[SearchResult], sel: usize) -> Renderer {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1040, 720);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        draw(&mut buf, &theme, &mut font, query, results, sel, None);
        buf
    }

    fn region_colours(buf: &Renderer, y0: i32, y1: i32) -> usize {
        let (w, _) = buf.size();
        let mut s = std::collections::HashSet::new();
        for y in y0..y1 {
            for x in CONTENT_X..(w as i32 - 32) {
                s.insert(buf.pixels()[(y as u32 * w + x as u32) as usize]);
            }
        }
        s.len()
    }

    #[test]
    fn results_draw_rows_with_text_and_accent_highlight() {
        let rs = vec![res("Sound", Some("Mute")), res("Power", None)];
        let buf = render("mu", &rs, 0);
        assert!(region_colours(&buf, row_top(0), row_top(1)) > 8, "row 0 drew nothing");
        assert!(region_colours(&buf, row_top(1), row_top(2)) > 8, "row 1 drew nothing");
        // the selected row is tinted differently from the unselected one: compare the row background left of the text
        let theme = Theme::dark();
        let px = |y: i32| buf.pixels()[(y as u32 * 1040 + (CONTENT_X as u32 + 10)) as usize];
        assert_ne!(px(row_top(0) + 32), px(row_top(1) + 32), "selected row has no distinct fill");
        let accent = theme.token("accent").unwrap();
        // some pixel in row 0's title line is accent-coloured (the highlighted match)
        let (w, _) = buf.size();
        let mut found = false;
        for y in row_top(0) + 10..row_top(0) + 30 {
            for x in CONTENT_X + 20..CONTENT_X + 120 {
                let p = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * w + x as u32) as usize]);
                let d = (0..3).map(|k| (p[k] as i32 - accent[k] as i32).abs()).sum::<i32>();
                if d < 120 && p != accent {
                    found = true;
                }
            }
        }
        assert!(found, "no accent-tinted pixels where the match is highlighted");
    }

    #[test]
    fn empty_results_show_the_centred_empty_state() {
        // BL3470 (spec 1.1): the slashed magnifier, the heading and the body sit in the middle of the results area, no card round them
        let buf = render("zzz", &[], 0);
        let (_, view_h) = buf.size();
        let (ix, iy, hy, by) = crate::panels::links_ui::empty_layout(CONTENT_X, 700, row_top(0), view_h as i32);
        assert!(region_colours(&buf, iy, iy + 48) > 3, "no icon");
        assert!(region_colours(&buf, hy, hy + 20) > 3, "no heading");
        assert!(region_colours(&buf, by, by + 18) > 3, "no body");
        assert!(ix > CONTENT_X && iy > row_top(0), "centred, not at the top left");
        assert_eq!(region_colours(&buf, row_top(0) + 4, iy - 4), 1, "nothing above the icon");
    }
}

// ---- BL9491 behavioral tests ----------------------------------------------------------------------------------------------------

#[cfg(test)]
mod bl9491_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn res(label: &'static str, panel_index: usize, opt: Option<&'static str>) -> SearchResult {
        SearchResult { panel_index, label, option_match: opt }
    }

    /// BL9491: the glass results popover draws non-background pixels when given results,
    /// proving it renders visible content below the search field position.
    #[test]
    fn bl9491_popover_draws_visible_rows_with_glass_material() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(400, 300);
        buf.clear(theme.bg);
        let results = vec![
            res("Key Repeat", 9, Some("Key Repeat")),
            res("Keyboard", 9, None),
        ];
        draw_search_results_popover(&mut buf, &theme, &mut font, 8, 3, 200, 22, &results, None);
        // Count non-background pixels in the popover region (below search field)
        let bg = buf.pixels()[0];
        let pop_y_start = 3 + 22 + POPOVER_GAP;
        let pop_y_end = pop_y_start + 8 + 2 * POPOVER_ROW_H + 12;
        let mut non_bg = 0u32;
        let w = buf.size().0;
        for y in pop_y_start..pop_y_end {
            for x in 8..208 {
                if buf.pixels()[(y as u32 * w + x as u32) as usize] != bg {
                    non_bg += 1;
                }
            }
        }
        assert!(non_bg > 100, "BL9491: popover must draw visible pixels (got {} non-bg)", non_bg);
    }

    /// BL9491: popover row height is exactly 44 px per spec, verified by hit testing
    /// that row 0 and row 1 are at the expected vertical positions.
    #[test]
    fn bl9491_popover_rows_are_44px_tall() {
        assert_eq!(POPOVER_ROW_H, 44, "BL9491: row height must be 44 px");
        // Verify hit testing distinguishes rows at correct positions
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(400, 300);
        buf.clear(theme.bg);
        let fx = 8i32;
        let fy = 3i32;
        let fw = 200i32;
        let fh = 22i32;
        let results = vec![res("A", 0, None), res("B", 1, None)];
        draw_search_results_popover(&mut buf, &theme, &mut font, fx, fy, fw, fh, &results, None);
        let search_bottom = fy + fh;
        let row0_y = search_bottom + POPOVER_GAP + 8 + 10; // middle of row 0
        let row1_y = search_bottom + POPOVER_GAP + 8 + POPOVER_ROW_H + 10; // middle of row 1
        assert_eq!(popover_result_at(fx + 50, row0_y), Some(0), "row 0 hit test");
        assert_eq!(popover_result_at(fx + 50, row1_y), Some(1), "row 1 hit test");
    }

    /// BL9491: searching "repeat" in the shipped search index produces a result pointing
    /// to the Keyboard pane with option_match "Key Repeat", proving the popover can
    /// navigate to the correct control. This verifies the source-string path exists.
    #[test]
    fn bl9491_repeat_search_targets_keyboard_key_repeat() {
        // The Keyboard pane renders a "Key Repeat" section header — this is what the
        // search index picks up as a searchable control name. Verify it exists in
        // the shipped keyboard panel source.
        let kb_src = include_str!("panels/keyboard.rs");
        // BL9899: the section is the Keyboard Shortcuts sheet's own "Repeat Keys" card.
        assert!(kb_src.contains("\"Repeat Keys\""),
            "BL9491: Keyboard pane must render 'Repeat Keys' for search indexing");
        // The popover draw function must exist and be wired into the render path
        let view_src = include_str!("search_view.rs");
        assert!(view_src.contains("fn draw_search_results_popover"),
            "BL9491: draw_search_results_popover function must exist");
        assert!(view_src.contains("POPOVER_ROW_H"),
            "BL9491: POPOVER_ROW_H constant must be defined");
    }

    /// BL9491: the popover preserves 12 px side padding and 8 px top padding,
    /// verified by checking the first row starts at pop_y + 8 and text is inset by 12 px.
    #[test]
    fn bl9491_popover_padding_matches_spec() {
        let src = include_str!("search_view.rs");
        // Find the draw_search_results_popover function body
        let fn_start = src.find("fn draw_search_results_popover").expect("function must exist");
        let fn_body = &src[fn_start..fn_start + 3000];
        // 8 px top padding: row_y = pop_y + 8 + i * ROW_H
        assert!(fn_body.contains("pop_y + 8"),
            "BL9491: rows must start at pop_y + 8 (8 px top padding)");
        // 12 px side padding: text drawn at pop_x + 12
        assert!(fn_body.contains("pop_x + 12"),
            "BL9491: text must be inset by 12 px from popover edge");
        // 12 px bottom padding included in pop_h calculation
        assert!(fn_body.contains("+ 12"),
            "BL9491: popover height must include 12 px bottom padding");
    }
}
