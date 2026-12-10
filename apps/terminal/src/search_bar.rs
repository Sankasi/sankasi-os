//! BL3495 / BL3499 / BL4115: the scrollback search bar as a 320 × 36 px overlay
//! panel anchored top-right inside the terminal surface using `material.popover`
//! glass. Opens and closes over `fast` (140 ms) slide-down motion per
//! look-and-feel.md §9. Highlights clear over `instant` (80 ms) on Escape.
//! Toggled via Ctrl+Shift+F. No gloss, glare or specular highlights.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::titlerow;
use crate::term::TerminalState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

/// BL4115: fixed overlay width per terminal-redesign.md spec.
pub const OVERLAY_W: i32 = 320;
/// BL4115: overlay height (36 px per spec).
pub const BAR_H: i32 = 36;
/// `fast` token: 140 ms slide-down animation per look-and-feel.md §9.
pub const BAR_MS: u64 = 140;
/// `instant` token: 80 ms highlight fade.
pub const HIGHLIGHT_FADE_MS: u64 = 80;
const BTN: i32 = 28;
/// BL4115: right-edge inset from window edge (12 px padding per spec §3).
const RIGHT_INSET: i32 = 12;
/// BL4115: top inset below the tab bar where the overlay anchors.
const TOP_INSET: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
    Field,
    Prev,
    Next,
    Case,
    Regex,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub bar: (i32, i32, i32, i32),
    pub field: (i32, i32, i32, i32),
    pub count_x: i32,
    pub prev: (i32, i32, i32, i32),
    pub next: (i32, i32, i32, i32),
    pub case: (i32, i32, i32, i32),
    pub regex: (i32, i32, i32, i32),
    pub close: (i32, i32, i32, i32),
}

/// BL4115: the search overlay is a fixed 320 × 36 px panel anchored top-right
/// inside the terminal surface. `win_w` is the full window width; `tab_bar_h`
/// is the height of the tab bar above. The overlay sits `TOP_INSET` below
/// the tab bar and `RIGHT_INSET` from the right edge.
pub fn layout(_x: i32, tab_bar_h: i32, win_w: i32) -> Layout {
    // BL5015: in a narrow window the bar clamps to the window's left inset instead of
    // drawing off-canvas; the field then shrinks to the space that is really there.
    let x = (win_w - RIGHT_INSET - OVERLAY_W).max(RIGHT_INSET);
    let y = tab_bar_h + TOP_INSET;
    let by = y + (BAR_H - BTN) / 2;
    let close = (x + OVERLAY_W - 8 - BTN, by, BTN, BTN);
    let regex = (close.0 - BTN, by, BTN, BTN);
    let case = (regex.0 - BTN, by, BTN, BTN);
    let next = (case.0 - 8 - BTN, by, BTN, BTN);
    let prev = (next.0 - BTN, by, BTN, BTN);
    let count_w = 90;
    let field_x = x + 8;
    let field_w = (prev.0 - count_w - 8 - field_x).max(40);
    Layout { bar: (x, y, OVERLAY_W, BAR_H), field: (field_x, y + 4, field_w, BAR_H - 8), count_x: field_x + field_w + 8, prev, next, case, regex, close }
}

fn inside(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

pub fn hit(l: &Layout, x: i32, y: i32) -> Option<Btn> {
    [(l.prev, Btn::Prev), (l.next, Btn::Next), (l.case, Btn::Case), (l.regex, Btn::Regex), (l.close, Btn::Close), (l.field, Btn::Field)]
        .into_iter()
        .find(|(r, _)| inside(*r, x, y))
        .map(|(_, b)| b)
}

/// "3 of 50 matches", "No matches" (a query with none), "" (nothing typed yet).
pub fn count_text(state: &TerminalState) -> String {
    if state.search_query.is_empty() {
        return String::new();
    }
    if state.search_total_matches == 0 {
        return "No matches".into();
    }
    format!("{} of {} matches", state.search_match_index.map(|i| i + 1).unwrap_or(0), state.search_total_matches)
}

/// 0..1: how much of the bar shows (rising over `fast` after it opens, falling over `fast` after it closes).
pub fn bar_alpha(state: &TerminalState, now: Instant, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return if state.search_active { 1.0 } else { 0.0 };
    }
    let t = |since: Instant| (now.saturating_duration_since(since).as_millis() as f32 / BAR_MS as f32).clamp(0.0, 1.0);
    if state.search_active {
        state.search_opened_at.map(t).unwrap_or(1.0)
    } else {
        state.search_closed_at().map(|s| 1.0 - t(s)).unwrap_or(0.0)
    }
}

pub fn animating(state: &TerminalState, now: Instant) -> bool {
    let since_ms = |s: Instant| now.saturating_duration_since(s).as_millis() as u64;
    state.search_opened_at.is_some_and(|s| state.search_active && since_ms(s) < BAR_MS)
        || state.search_closed_at().is_some_and(|s| !state.search_active && since_ms(s) < BAR_MS)
}

/// BL4115: draw the search overlay as a 320 × 36 px popover-glass panel
/// anchored top-right. Slide-down animation uses `fast` (140 ms) per
/// look-and-feel.md §9: the panel translates from above its final position
/// down to rest over the animation duration. No gloss, glare or specular.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &TerminalState, _x: i32, tab_bar_h: i32, win_w: i32, now: Instant) {
    let a = bar_alpha(state, now, theme.reduce_motion);
    if a <= 0.0 {
        return;
    }
    let l = layout(0, tab_bar_h, win_w);
    // BL4115: slide-down offset — panel starts fully above its rest position
    // and slides down over BAR_MS. At a=1.0 the offset is 0 (rest position).
    let slide_offset = ((1.0 - a) * BAR_H as f32).round() as i32;
    let draw_y = l.bar.1 - slide_offset;
    // material.popover glass: use surface_popover token, fallback to surface_glass_hover.
    let panel = theme.token("surface_popover")
        .or_else(|| theme.token("surface_glass_hover"))
        .or_else(|| theme.token("surface"))
        .unwrap_or(theme.panel);
    // Rounded rect with md radius (8 px) per spec.
    let radius = 8u32;
    buf.fill_rounded_rect(l.bar.0, draw_y, OVERLAY_W as u32, BAR_H as u32, radius, panel);
    // Subtle 1 px border at reduced opacity for edge definition (no gloss).
    let border = theme.token("border").unwrap_or(theme.line);
    let border_a = (a * 40.0).round() as u8; // ~15 % opacity
    buf.fill_rect_alpha(l.bar.0, draw_y, OVERLAY_W as u32, 1, border, border_a);
    buf.fill_rect_alpha(l.bar.0, draw_y + BAR_H - 1, OVERLAY_W as u32, 1, border, border_a);
    let tone = |c: [u8; 3]| sankasi_toolkit::anim::mix(panel, c, a);
    let fg = tone(theme.fg);
    let muted = tone(theme.token("muted").unwrap_or(theme.mut_));
    let accent = tone(theme.token("accent").unwrap_or(theme.accent));
    let baseline = sankasi_toolkit::text::baseline_for_row(font, draw_y, BAR_H as u32);
    // Entry field well with sm radius (6 px).
    let well = sankasi_toolkit::anim::mix(panel, theme.token("bg").unwrap_or(theme.bg), 0.5);
    let field_draw_y = l.field.1 - slide_offset;
    buf.fill_rounded_rect(l.field.0, field_draw_y, l.field.2 as u32, l.field.3 as u32, 6, sankasi_toolkit::anim::mix(panel, well, a));
    let (text, colour) = if state.search_query.is_empty() { ("Search…".to_string(), muted) } else { (state.search_query.clone(), fg) };
    // BL5015: the query is fitted to its well so a long search cannot run under the count or the buttons.
    let text = titlerow::fit_title(font, &text, (l.field.2 - 16) as f32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, l.field.0 + 8, baseline - slide_offset, &text, colour);
    if state.search_active {
        let cx = l.field.0 + 8 + if text == "Search…" { 0 } else { font.measure(&text).ceil() as i32 + 1 };
        buf.fill_rect_alpha(cx, field_draw_y + 5, 1, (l.field.3 - 10) as u32, theme.fg, (a * 255.0) as u8);
    }
    // BL5015: the match count is fitted to the space between the well and the prev button
    // so a long count cannot run under the buttons in a narrow window.
    let count = count_text(state);
    let count = titlerow::fit_title(font, &count, (l.prev.0 - 8 - l.count_x).max(40) as f32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, l.count_x, baseline - slide_offset, &count, muted);
    for (r, label, on) in [(l.prev, "\u{2039}", false), (l.next, "\u{203a}", false), (l.case, "Aa", state.search_case_sensitive), (l.regex, ".*", state.search_regex), (l.close, "\u{d7}", false)] {
        let ry = r.1 - slide_offset;
        if on {
            buf.fill_rounded_rect(r.0, ry, r.2 as u32, r.3 as u32, 6, sankasi_toolkit::anim::mix(panel, theme.token("accent").unwrap_or(theme.accent), 0.25 * a));
        }
        let w = font.measure(label).ceil() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, r.0 + (r.2 - w) / 2, baseline - slide_offset, label, if on { accent } else { fg });
    }
}

pub fn fade_remaining(since: Instant, now: Instant) -> Duration {
    Duration::from_millis(BAR_MS).saturating_sub(now.saturating_duration_since(since))
}
