//! BL4457 (design tz-spec, /srv/sankasi/design-review/installer-tz-20261205-0820/tz-spec.md): the Time zone screen: in the one 480 px column a
//! search field (40 px) and the list (384 px, scrolls inside): the zones of the chosen region first under the country's name, then every other zone by
//! geographic group; each row 48 px: the city over its country, the UTC offset right-aligned; the selected row has the `selected` fill and a 2 px accent
//! rule at its left. No map, no card, no dots.

use crate::{
    interact::{self, Hit},
    look,
    state::InstallerState,
    zone_list::{self, Row},
};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_baseline, FontCache},
};
use sankasi_ui::theme::Theme;

pub const SEARCH_H: i32 = 40;
pub const GAP: i32 = 12;
pub const LIST_H: i32 = 384;
pub const ROW_H: i32 = 48;
pub const HEADING_H: i32 = 24;
pub const OFFSET_W: i32 = 96;
pub const PLACEHOLDER: &str = "Search cities or time zones";
pub const NO_MATCH: (&str, &str) = ("No time zones found.", "Try another city, country, or time zone.");

fn row_h(r: &Row) -> i32 {
    match r {
        Row::Heading(_) => HEADING_H,
        Row::Zone(_) => ROW_H,
    }
}

/// Where the screen's parts sit: the search field and the list viewport (logical px).
pub fn layout(x: i32, y: i32, w: i32) -> ((i32, i32, u32, u32), (i32, i32, u32, u32)) {
    let col = w.min(look::COLUMN_W);
    let cx = x + (w - col) / 2;
    ((cx, y, col as u32, SEARCH_H as u32), (cx, y + SEARCH_H + GAP, col as u32, LIST_H as u32))
}

/// The first row to draw so that row `pos` is inside the viewport, given the current first row.
pub fn scroll_for(rows: &[Row], first: usize, pos: usize) -> usize {
    let first = first.min(rows.len().saturating_sub(1));
    if pos < first {
        // the heading above it comes into view with it
        return if pos > 0 && matches!(rows[pos - 1], Row::Heading(_)) { pos - 1 } else { pos };
    }
    let mut used = 0;
    for r in &rows[first..=pos.min(rows.len() - 1)] {
        used += row_h(r);
    }
    if used <= LIST_H {
        return first;
    }
    let mut start = pos;
    let mut used = row_h(&rows[pos]);
    while start > 0 && used + row_h(&rows[start - 1]) <= LIST_H {
        start -= 1;
        used += row_h(&rows[start]);
    }
    start
}

/// The rows (with their top y inside the viewport) that are drawn for the state: from `timezone_scroll` while they fit.
/// BL4811: a group heading whose zones all fall below the viewport is never drawn — the window never ends on a bare country label.
pub fn visible_rows(state: &InstallerState) -> Vec<(i32, Row)> {
    let rows = zone_list::rows(&state.timezone_search, &state.locale);
    let mut y = 0;
    let mut out = Vec::new();
    for r in rows.into_iter().skip(state.timezone_scroll) {
        let h = row_h(&r);
        if y + h > LIST_H {
            break;
        }
        out.push((y, r));
        y += h;
    }
    while out.last().is_some_and(|(_, r)| matches!(r, Row::Heading(_))) {
        out.pop();
    }
    out
}

fn text_at(buf: &mut Renderer, font: &mut FontCache, x: i32, top: i32, s: &str, c: [u8; 3]) {
    draw_text_baseline(buf, font, x, top + font.ascent().round() as i32, s, c);
}

pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, _h: i32, state: &InstallerState) {
    let ((sx, sy, sw, sh), (lx, ly, lw, _)) = layout(x, y, w);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let divider = theme.token("divider").or_else(|| theme.token("border")).unwrap_or(theme.line);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let selected_c = theme.token("selected").unwrap_or(divider);
    // the search field: `surface`, a 1 px divider, radius md, 12 px of padding
    look::blend_rounded(buf, sx, sy, sw, sh, 10, divider, 1.0);
    look::blend_rounded(buf, sx + 1, sy + 1, sw - 2, sh - 2, 9, surface, 1.0);
    let text_y = sy + (SEARCH_H - font.line_height().round() as i32) / 2;
    if state.timezone_search.is_empty() {
        text_at(buf, font, sx + 12, text_y, PLACEHOLDER, secondary);
        interact::record_label(PLACEHOLDER);
    } else {
        text_at(buf, font, sx + 12, text_y, &state.timezone_search, primary);
    }
    if state.content_focused(0) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, sx as f32, sy as f32, sw as f32, sh as f32, 10.0, theme);
    }
    interact::add_hit((sx, sy, sw, sh), Hit::Focus(0));
    let rows = visible_rows(state);
    if rows.is_empty() {
        let (a, b) = NO_MATCH;
        for (dy, line) in [(24, a), (54, b)] {
            let tw = font.measure(line) as i32;
            text_at(buf, font, lx + (lw as i32 - tw) / 2, ly + dy, line, secondary);
            interact::record_label(line);
        }
        return;
    }
    for (ry, row) in rows {
        let top = ly + ry;
        match row {
            Row::Heading(name) => {
                look::with_fonts(|f| {
                    let b = top + (HEADING_H - f.caption.line_height().round() as i32) / 2 + f.caption.ascent().round() as i32;
                    draw_text_baseline(buf, &mut f.caption, lx + 12, b, &name, secondary);
                });
                interact::record_label(&name);
            }
            Row::Zone(z) => {
                let on = state.user.timezone == z.id;
                if on {
                    look::blend_rounded(buf, lx, top, lw, ROW_H as u32, 0, selected_c, 1.0);
                    look::blend_rounded(buf, lx, top, 2, ROW_H as u32, 0, theme.accent, 1.0);
                }
                let offset = zone_list::offset_label(&z.id);
                look::with_fonts(|f| {
                    let b1 = top + 4 + f.headline.ascent().round() as i32;
                    // BL4470: selected row shows a checkmark before the city name.
                    let text_x = if on {
                        let check = "\u{2713}";
// BL4661: text_link, never accent, for this glyph (BL2239 audit).
 draw_text_baseline(buf, &mut f.headline, lx + 12, b1, check, theme.token("text_link").unwrap_or(secondary));
                        lx + 12 + f.headline.measure(check) as i32 + 6
                    } else {
                        lx + 12
                    };
                    draw_text_baseline(buf, &mut f.headline, text_x, b1, &z.city, primary);
                    let b2 = top + 26 + f.caption.ascent().round() as i32;
                    // BL4470: selected row shows the full IANA identifier and current local time
                    // instead of just the country name, so the chosen zone is obvious before Next.
                    if on {
                        let id_and_time = format!("{} \u{00B7} {}", z.id, zone_list::local_time_label(&z.id));
                        draw_text_baseline(buf, &mut f.caption, lx + 12, b2, &id_and_time, secondary);
                    } else {
                        draw_text_baseline(buf, &mut f.caption, lx + 12, b2, &z.country, secondary);
                    }
                    let ow = f.caption.measure(&offset) as i32;
                    let b3 = top + (ROW_H - f.caption.line_height().round() as i32) / 2 + f.caption.ascent().round() as i32;
                    draw_text_baseline(buf, &mut f.caption, lx + lw as i32 - 12 - ow.min(OFFSET_W), b3, &offset, secondary);
                });
                interact::record_label(&z.city);
                interact::add_hit((lx, top, lw, ROW_H as u32), Hit::Timezone(z.id));
            }
        }
    }
}
