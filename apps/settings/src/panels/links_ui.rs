//! BL3470 to BL3474: the visuals of docs/design/settings-search-links-reset.md. The shared toast (the invalid-link error and the 30 s
//! reset undo), the Copy Link glyph with its 80 ms cross-fade to a check, the Reduce Motion preview, the pane footer's Reset to Defaults
//! button, and the pure timing and geometry functions they all use (so the tests measure the same numbers the drawing uses).
//! Geometry is the spec's, in logical px; colours are theme tokens; motion is `instant` 80 ms, `fast` 140 ms and `base` 220 ms on the
//! standard ease, never a spring; Reduce Motion shows every final state at once.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::spec3_ui::{animated, border, danger, ease, role_text, role_w, text_muted, text_secondary, tok};
use super::*;
use crate::ui_glyphs::{draw_glyph, Glyph};
use sankasi_toolkit::typography::Role;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

pub const INSTANT: Duration = Duration::from_millis(80);
pub const FAST: Duration = Duration::from_millis(140);
pub const ERROR_HOLD: Duration = Duration::from_secs(4);
pub const UNDO_HOLD: Duration = Duration::from_secs(30);
pub const CHECK_HOLD: Duration = Duration::from_millis(1500);
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(400);

// ---- the pointer (app-frame coordinates), for the hover of what is drawn outside the hit registry -------------------------------------

thread_local! {
    static POINTER: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static TOOLTIP: Cell<Option<(usize, Instant)>> = const { Cell::new(None) };
    static BROWSE_REQUEST: Cell<bool> = const { Cell::new(false) };
    static EMPTY_FOCUS: Cell<bool> = const { Cell::new(false) };
    static EMPTY_RECT: Cell<Option<(i32, i32, i32, i32)>> = const { Cell::new(None) };
    static SUGGEST_RECTS: RefCell<Vec<(i32, i32, i32, i32)>> = const { RefCell::new(Vec::new()) };
}

// ---- BL5051: the empty state's suggestion chips -----------------------------------------------------------------------------------------

/// BL5051: the common terms offered as suggestion chips when a query matches nothing.
pub const SUGGESTIONS: [&str; 3] = ["Display", "Sound", "Network"];

/// Suggestion chip `i`'s rectangle as last drawn (the empty state must be on screen).
pub fn suggestion_rect(i: usize) -> Option<(i32, i32, i32, i32)> {
    SUGGEST_RECTS.with(|s| s.borrow().get(i).copied())
}
/// Which suggestion chip a click at (x, y) landed on.
pub fn suggestion_at(x: i32, y: i32) -> Option<usize> {
    SUGGEST_RECTS.with(|s| s.borrow().iter().position(|r| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3))
}

/// The "Browse categories" link's rectangle as last drawn.
pub fn empty_link_rect() -> Option<(i32, i32, i32, i32)> {
    EMPTY_RECT.with(|r| r.get())
}
/// Whether (x, y) is on the "Browse categories" link.
pub fn empty_link_at(x: i32, y: i32) -> bool {
    empty_link_rect().is_some_and(|r| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3)
}

pub fn note_pointer(x: i32, y: i32) {
    POINTER.with(|p| p.set(Some((x, y))));
}
pub fn pointer() -> Option<(i32, i32)> {
    POINTER.with(|p| p.get())
}
fn inside(r: (i32, i32, i32, i32)) -> bool {
    pointer().is_some_and(|(px, py)| px >= r.0 && py >= r.1 && px < r.0 + r.2 && py < r.1 + r.3)
}

// ---- BL3473: the Copy Link glyph and its check ------------------------------------------------------------------------------------------

/// How far the glyph has crossed to the check at `now` after the copy at `since`: 0 is the link, 1 the check. 80 ms across, a 1.5 s hold,
/// 80 ms back; under Reduce Motion it swaps at once and holds the 1.5 s.
pub fn check_mix(since: Instant, now: Instant, reduced: bool) -> f32 {
    let t = now.saturating_duration_since(since);
    if reduced {
        return if t < CHECK_HOLD { 1.0 } else { 0.0 };
    }
    if t < INSTANT {
        ease(t.as_secs_f32() / INSTANT.as_secs_f32())
    } else if t < INSTANT + CHECK_HOLD {
        1.0
    } else if t < INSTANT + CHECK_HOLD + INSTANT {
        1.0 - ease((t - INSTANT - CHECK_HOLD).as_secs_f32() / INSTANT.as_secs_f32())
    } else {
        0.0
    }
}

/// How long the check is on in all (it is gone after this).
pub fn check_total(reduced: bool) -> Duration {
    if reduced { CHECK_HOLD } else { INSTANT + CHECK_HOLD + INSTANT }
}

/// The Copy Link button of a result row, in the hit target of 24 x 24 px with the 16 px glyph in it.
pub const COPY_TARGET: i32 = 24;
pub const COPY_GLYPH: u32 = 16;

/// Draw the Copy Link button for result `index` at the 24 x 24 target (x, y): hover fill and primary glyph, pressed fill, the keyboard
/// ring, the check cross-fade, and after 400 ms of hover or focus the "Copy link" tooltip above it.
pub fn draw_copy_button(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, index: usize, x: i32, y: i32, check: f32, focused: bool) {
    let now = Instant::now();
    let rect = (x, y, COPY_TARGET, COPY_TARGET);
    let hovered = inside(rect);
    let pressed = hovered && hits::pointer_is_down();
    if pressed {
        buf.fill_rounded_rect(x, y, COPY_TARGET as u32, COPY_TARGET as u32, 6, tok(theme, "selected", [45, 52, 64]));
    } else if hovered || focused {
        buf.fill_rounded_rect(x, y, COPY_TARGET as u32, COPY_TARGET as u32, 6, tok(theme, "hover", [38, 44, 54]));
    }
    let muted = text_muted(theme);
    let primary = tok(theme, "text_primary", theme.fg);
    let link_c = if hovered || focused { primary } else { muted };
    let gx = x + (COPY_TARGET - COPY_GLYPH as i32) / 2;
    let gy = y + (COPY_TARGET - COPY_GLYPH as i32) / 2;
    draw_glyph(buf, Glyph::Link, COPY_GLYPH, gx, gy, link_c, 1.0 - check);
    draw_glyph(buf, Glyph::Check, COPY_GLYPH, gx, gy, tok(theme, "accent", theme.accent), check);
    if focused {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32, y as f32, COPY_TARGET as f32, COPY_TARGET as f32, 5.0, theme);
    }
    // the tooltip: after 400 ms on it
    let on = hovered || focused;
    let waited = TOOLTIP.with(|t| match (on, t.get()) {
        (true, Some((i, since))) if i == index => Some(since),
        (true, _) => {
            t.set(Some((index, now)));
            Some(now)
        }
        (false, Some((i, _))) if i == index => {
            t.set(None);
            None
        }
        _ => None,
    });
    if let Some(since) = waited {
        if now.saturating_duration_since(since) >= TOOLTIP_DELAY {
            draw_tooltip(buf, theme, font, "Copy link", x + COPY_TARGET / 2, y - 6);
        }
    }
}

/// A tooltip on the popover surface (caption) centred over `cx` with its bottom at `bottom`.
pub fn draw_tooltip(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, text: &str, cx: i32, bottom: i32) {
    let tw = role_w(font, Role::Caption, text);
    let (w, h) = (tw + 16, 24);
    let (bw, _) = buf.size();
    let x = (cx - w / 2).clamp(4, (bw as i32 - w - 4).max(4));
    let y = bottom - h;
    buf.fill_rounded_rect(x, y, w as u32, h as u32, 6, border(theme));
    buf.fill_rounded_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, 5, tok(theme, "popover", [35, 38, 45]));
    role_text(buf, font, Role::Caption, x + 8, y + 4, text, text_secondary(theme));
}

/// The tooltip is waiting out its 400 ms (the window draws again until it shows).
pub fn tooltip_pending(now: Instant) -> bool {
    TOOLTIP.with(|t| t.get().is_some_and(|(_, since)| now.saturating_duration_since(since) < TOOLTIP_DELAY + Duration::from_millis(32)))
}

// ---- BL3470: the empty state -----------------------------------------------------------------------------------------------------------

/// "Browse categories" was activated: leave the search (the sidebar's category list shows again) and focus its first tile.
pub fn request_browse() {
    BROWSE_REQUEST.with(|r| r.set(true));
    EMPTY_FOCUS.with(|f| f.set(false));
}
pub fn take_browse_request() -> bool {
    BROWSE_REQUEST.with(|r| r.replace(false))
}
/// The keyboard focus is on the "Browse categories" link (Tab from the search field), Esc gives it back.
pub fn empty_link_focused() -> bool {
    EMPTY_FOCUS.with(|f| f.get())
}
pub fn set_empty_link_focus(on: bool) {
    EMPTY_FOCUS.with(|f| f.set(on));
}

/// The empty state's geometry for a results view `view_w` x `view_h` with the card starting at `top`: (icon x, icon y, heading y, body y).
/// Centred in the results viewport: a 48 px icon, 16 px, the 20 px heading, 8 px, the 18 px body.
pub fn empty_layout(content_x: i32, content_w: i32, top: i32, view_h: i32) -> (i32, i32, i32, i32) {
    let block = 48 + 16 + 20 + 8 + 18;
    let y0 = top + ((view_h - top - block) / 2).max(0);
    (content_x + content_w / 2 - 24, y0, y0 + 48 + 16, y0 + 48 + 16 + 20 + 8)
}

/// Draw the empty state; returns the "Browse categories" link's rectangle (x, y, w, h) for the hit test.
pub fn draw_empty_state(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, content_x: i32, content_w: i32, top: i32) -> (i32, i32, i32, i32) {
    let (_, view_h) = buf.size();
    let (ix, iy, hy, by) = empty_layout(content_x, content_w, top, view_h as i32);
    draw_glyph(buf, Glyph::SearchSlash, 48, ix, iy, text_muted(theme), 1.0);
    let head = "No settings match";
    let hw = role_w(font, Role::Headline, head);
    role_text(buf, font, Role::Headline, content_x + content_w / 2 - hw / 2, hy, head, tok(theme, "text_primary", theme.fg));
    let (a, link, z) = ("Try a different term, or ", "browse categories", ".");
    let (aw, lw, zw) = (role_w(font, Role::Body, a), role_w(font, Role::Body, link), role_w(font, Role::Body, z));
    let bx = content_x + content_w / 2 - (aw + lw + zw) / 2;
    role_text(buf, font, Role::Body, bx, by, a, text_secondary(theme));
    let rect = (bx + aw - 2, by - 1, lw + 4, 20);
    EMPTY_RECT.with(|r| r.set(Some(rect)));
    let hovered = inside(rect);
    let colour = if hovered { theme.text_action_hover() } else { theme.text_action() };
    role_text(buf, font, Role::Body, bx + aw, by, link, colour);
    if hovered {
        buf.fill_rect(bx + aw, by + 16, lw as u32, 1, colour);
    }
    role_text(buf, font, Role::Body, bx + aw + lw, by, z, text_secondary(theme));
    // BL5051: suggestion chips for common terms, one row of pills under the body line (the `fast` hover fill per look-and-feel §9).
    let chips_y = by + 36;
    let widths: Vec<i32> = SUGGESTIONS.iter().map(|t| role_w(font, Role::Body, t) + 24).collect();
    let total: i32 = widths.iter().sum::<i32>() + 12 * (SUGGESTIONS.len() as i32 - 1);
    let mut cx = content_x + content_w / 2 - total / 2;
    let chip_border = border(theme);
    let mut rects = Vec::new();
    for (i, term) in SUGGESTIONS.iter().enumerate() {
        let r = (cx, chips_y, widths[i], 28);
        let hovered = inside(r);
        buf.fill_rounded_rect(cx, chips_y, widths[i] as u32, 28, 999, chip_border);
        buf.fill_rounded_rect(cx + 1, chips_y + 1, (widths[i] - 2) as u32, 26, 999, if hovered { tok(theme, "hover", [38, 44, 54]) } else { tok(theme, "surface_glass_hover", [40, 45, 54]) });
        role_text(buf, font, Role::Body, cx + 12, chips_y + 6, term, if hovered { tok(theme, "text_primary", theme.fg) } else { text_secondary(theme) });
        rects.push(r);
        cx += widths[i] + 12;
    }
    SUGGEST_RECTS.with(|s| *s.borrow_mut() = rects);
    if empty_link_focused() {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32, 3.0, theme);
    }
    rect
}

// ---- the toast (BL3471 error, BL3472 undo) ---------------------------------------------------------------------------------------------

/// Where a toast is in its life at `now`: (opacity, y offset) or None when it is gone. It comes in over `fast` (opacity and a rise of 8 px),
/// stays `hold` after the pointer last left it (4 s from the end of its entry), and leaves over `instant`. `ending` is when it was taken
/// away (the Undo was used, the window ran out). Reduce Motion: there at once, gone at once.
pub fn phase(since: Instant, idle_since: Instant, ending: Option<Instant>, hold: Duration, now: Instant, reduced: bool) -> Option<(f32, i32)> {
    if let Some(e) = ending {
        let t = now.saturating_duration_since(e);
        return if reduced || t >= INSTANT { None } else { Some((1.0 - t.as_secs_f32() / INSTANT.as_secs_f32(), 0)) };
    }
    let age = now.saturating_duration_since(since);
    if !reduced && age < FAST {
        let p = ease(age.as_secs_f32() / FAST.as_secs_f32());
        return Some((p, ((1.0 - p) * 8.0).round() as i32));
    }
    let end = idle_since.max(since + FAST) + hold;
    if now < end {
        Some((1.0, 0))
    } else if !reduced && now < end + INSTANT {
        Some((1.0 - (now - end).as_secs_f32() / INSTANT.as_secs_f32(), 0))
    } else {
        None
    }
}

#[derive(Clone)]
struct Slot {
    since: Instant,
    idle_since: Instant,
    ending: Option<Instant>,
}

impl Slot {
    fn new(now: Instant) -> Slot {
        Slot { since: now, idle_since: now, ending: None }
    }
}

#[derive(Default)]
struct Toasts {
    error: Option<Slot>,
    undo: Option<(String, Slot)>,
}

thread_local! {
    static TOASTS: RefCell<Toasts> = RefCell::new(Toasts::default());
}

/// BL3471: a settings link did not open: the error toast shows (and the home pane is what is behind it).
pub fn show_error(now: Instant) {
    TOASTS.with(|t| t.borrow_mut().error = Some(Slot::new(now)));
}

/// The error toast is on at `now`.
pub fn error_visible(now: Instant, reduced: bool) -> bool {
    TOASTS.with(|t| t.borrow().error.as_ref().is_some_and(|s| phase(s.since, s.idle_since, s.ending, ERROR_HOLD, now, reduced).is_some()))
}

/// The undo toast is on at `now`.
pub fn undo_visible(now: Instant, reduced: bool) -> bool {
    TOASTS.with(|t| t.borrow().undo.as_ref().is_some_and(|(_, s)| phase(s.since, s.idle_since, s.ending, UNDO_HOLD, now, reduced).is_some()))
}

/// A toast is moving or waiting out its time (the window draws again while it is).
pub fn animating(now: Instant) -> bool {
    let toast = TOASTS.with(|t| {
        let t = t.borrow();
        t.error.is_some() || t.undo.is_some() || crate::pane_reset::toast_label().is_some()
    });
    toast || tooltip_pending(now) || preview_running(now) || super::search_link_active(now)
}

/// The toast's size: auto-fit, 44 px for one line and 64 for two, at most 480 wide.
pub fn toast_size(label_w: i32, sub_w: Option<i32>, action_w: Option<i32>) -> (i32, i32) {
    let text = label_w.max(sub_w.unwrap_or(0));
    let w = 16 + 18 + 8 + text + action_w.map_or(0, |a| 16 + a) + 16;
    (w.min(480), if sub_w.is_some() { 12 + 20 + 4 + 16 + 12 } else { 44 })
}

/// Bottom-centre, 24 px above the bottom edge, `lift` px higher (a toast under it).
pub fn toast_origin(ww: i32, wh: i32, w: i32, h: i32, lift: i32) -> (i32, i32) {
    ((ww - w) / 2, wh - 24 - h - lift)
}

/// A box blur of the frame inside the rectangle (the backdrop of the notification material: 18 px).
fn blur_region(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, radius: i32) {
    let k = buf.scale_f();
    let (pw, ph) = buf.size_px();
    let (x0, y0) = (buf.px(x).max(0), buf.px(y).max(0));
    let (x1, y1) = ((buf.px(x + w)).min(pw as i32), (buf.px(y + h)).min(ph as i32));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let r = ((radius as f32 * k) / 2.0).round().max(1.0) as i32;
    let (rw, rh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let p = buf.pixels_mut();
    let at = |i: usize, j: usize| (y0 as usize + j) * pw as usize + x0 as usize + i;
    let mut tmp = vec![[0u32; 3]; rw * rh];
    for j in 0..rh {
        for i in 0..rw {
            let (lo, hi) = ((i as i32 - r).max(0) as usize, ((i as i32 + r) as usize).min(rw - 1));
            let mut s = [0u32; 3];
            for q in lo..=hi {
                let c = p[at(q, j)];
                s[0] += (c >> 16) & 255;
                s[1] += (c >> 8) & 255;
                s[2] += c & 255;
            }
            let n = (hi - lo + 1) as u32;
            tmp[j * rw + i] = [s[0] / n, s[1] / n, s[2] / n];
        }
    }
    for j in 0..rh {
        let (lo, hi) = ((j as i32 - r).max(0) as usize, ((j as i32 + r) as usize).min(rh - 1));
        for i in 0..rw {
            let mut s = [0u32; 3];
            for q in lo..=hi {
                let c = tmp[q * rw + i];
                s[0] += c[0];
                s[1] += c[1];
                s[2] += c[2];
            }
            let n = (hi - lo + 1) as u32;
            p[at(i, j)] = ((s[0] / n) << 16) | ((s[1] / n) << 8) | (s[2] / n);
        }
    }
}

/// One toast's drawing: `material.notification` (the backdrop blurred 18 px, a 0.68 tint), the e3 shadow, a 1 px border at 40 %, radius
/// `md` 10; the icon, the label (headline) and its sublabel (caption), and the action text on the right. Returns the toast's rectangle and
/// the action's.
#[allow(clippy::too_many_arguments)]
fn draw_toast(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, glyph: Glyph, glyph_c: [u8; 3], label: &str, sub: Option<&str>, action: Option<&str>, lift: i32, alpha: f32, dy: i32) -> ((i32, i32, i32, i32), Option<(i32, i32, i32, i32)>) {
    let (ww, wh) = buf.size();
    let lw = role_w(font, Role::Headline, label);
    let sw = sub.map(|s| role_w(font, Role::Caption, s));
    let aw = action.map(|a| role_w(font, Role::Headline, a));
    let (w, h) = toast_size(lw, sw, aw);
    let (x, y) = toast_origin(ww as i32, wh as i32, w, h, lift);
    let action_rect = aw.map(|a| (x + w - 16 - a - 4, y + (h - 28) / 2, a + 8, 28));
    let hovered_action = action_rect.is_some_and(inside);
    animated(buf, (x - 24, y - 16, w + 48, h + 48), 1.0, alpha, 0, dy, |b| {
        sankasi_toolkit::glass::soft_shadow(b, x, y, w as u32, h as u32, 10);
        blur_region(b, x, y, w, h, 18);
        let edge = border(theme);
        sankasi_toolkit::glass::blend_rounded(b, x, y, w as u32, h as u32, 10, edge, 0.4);
        sankasi_toolkit::glass::blend_rounded(b, x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, 9, tok(theme, "popover", [35, 38, 45]), 0.68);
        let iy = if sub.is_some() { y + 12 + 1 } else { y + (h - 18) / 2 };
        draw_glyph(b, glyph, 18, x + 16, iy, glyph_c, 1.0);
        let tx = x + 16 + 18 + 8;
        let primary = tok(theme, "text_primary", theme.fg);
        match sub {
            Some(s) => {
                role_text(b, font, Role::Headline, tx, y + 12, label, primary);
                role_text(b, font, Role::Caption, tx, y + 12 + 20 + 4, s, text_secondary(theme));
            }
            None => role_text(b, font, Role::Headline, tx, y + (h - 20) / 2, label, primary),
        }
        if let (Some(a), Some(r)) = (action, action_rect) {
            let c = if hovered_action { theme.text_action_hover() } else { theme.text_action() };
            role_text(b, font, Role::Headline, r.0 + 4, y + (h - 20) / 2, a, c);
        }
    });
    ((x, y, w, h), action_rect)
}

/// Draw the toasts that are on: the undo toast at the bottom, the error toast above it when both are. The Undo action is registered as a
/// control (a click and the keyboard focus reach it).
pub fn draw_toasts(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, now: Instant) {
    let reduced = theme.reduce_motion;
    // follow the reset flow: a new undo opens a toast, its end (used, or the window ran out) starts the exit
    // BL4900: an appearance change's revert toast shares this slot when no reset is on offer.
    let label = crate::pane_reset::toast_label().or_else(crate::appearance_change::toast_label);
    TOASTS.with(|t| {
        let mut t = t.borrow_mut();
        match (label.as_ref(), t.undo.as_mut()) {
            (Some(l), Some((have, _))) if have == l => {}
            (Some(l), _) => t.undo = Some((l.clone(), Slot::new(now))),
            (None, Some((_, s))) if s.ending.is_none() => s.ending = Some(now),
            _ => {}
        }
    });
    let mut lift = 0;
    let undo = TOASTS.with(|t| t.borrow().undo.clone());
    if let Some((text, slot)) = undo {
        match phase(slot.since, slot.idle_since, slot.ending, UNDO_HOLD, now, reduced) {
            Some((alpha, dy)) => {
                let live = slot.ending.is_none();
                let (rect, action) = draw_toast(buf, theme, font, Glyph::Undo, tok(theme, "accent", theme.accent), &text, None, live.then_some("Undo"), 0, alpha, dy);
                if live {
                    if inside(rect) {
                        crate::pane_reset::hold();
                        crate::appearance_change::hold();
                        TOASTS.with(|t| {
                            if let Some((_, s)) = t.borrow_mut().undo.as_mut() {
                                s.idle_since = now;
                            }
                        });
                    }
                    if let Some(a) = action {
                        let cb = content_bottom();
                        hits::add(a.0, a.1, a.2 as u32, a.3 as u32, hits::Act::PaneResetUndo);
                        CONTENT_BOTTOM.with(|b| b.set(cb));
                    }
                }
                lift = rect.3 + 8;
            }
            None => TOASTS.with(|t| t.borrow_mut().undo = None),
        }
    }
    let error = TOASTS.with(|t| t.borrow().error.clone());
    if let Some(slot) = error {
        match phase(slot.since, slot.idle_since, slot.ending, ERROR_HOLD, now, reduced) {
            Some((alpha, dy)) => {
                let (rect, _) = draw_toast(buf, theme, font, Glyph::Alert, danger(theme), ERROR_LABEL, Some(ERROR_SUB), None, lift, alpha, dy);
                if inside(rect) {
                    TOASTS.with(|t| {
                        if let Some(s) = t.borrow_mut().error.as_mut() {
                            s.idle_since = now;
                        }
                    });
                }
            }
            None => TOASTS.with(|t| t.borrow_mut().error = None),
        }
    }
}

pub const ERROR_LABEL: &str = "Can\u{2019}t open that settings link";
pub const ERROR_SUB: &str = "The pane or setting doesn\u{2019}t exist.";

#[cfg(test)]
pub fn reset_toasts_for_test() {
    TOASTS.with(|t| *t.borrow_mut() = Toasts::default());
}

// ---- BL3472: the footer's Reset to Defaults ----------------------------------------------------------------------------------------------

pub const FOOTER_H: i32 = 44;
pub const FOOTER_BUTTON_H: i32 = 28;
pub const RESET_LABEL: &str = "Reset to Defaults";

/// The button's rectangle for a pane whose content ends at `right` in a window `wh` tall, for a label `lw` wide: the band runs 16 px past the
/// content, the button is right-aligned 16 px from the band's edge (on the content's edge), centred in the 44 px band, 28 px tall, 12 px of
/// padding each side.
pub fn footer_button_rect(right: i32, wh: i32, lw: i32) -> (i32, i32, i32, i32) {
    let w = lw + 24;
    (right + 16 - 16 - w, wh - FOOTER_H + (FOOTER_H - FOOTER_BUTTON_H) / 2, w, FOOTER_BUTTON_H)
}

/// The band at the bottom of a pane that has settings to reset, with the tertiary button: no fill, a 1 px border, `text_action` label;
/// hover fills `hover` and takes `text_action_hover`; pressed fills `selected`; 40 % when there is nothing to reset. `left` is the pane's
/// left edge (the sidebar's right edge).
pub fn draw_footer(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, pane_label: &'static str, left: i32, right: i32) {
    if !crate::pane_reset::has_reset(pane_label) {
        return;
    }
    let (ww, wh) = buf.size();
    let (ww, wh) = (ww as i32, wh as i32);
    // BL9539 (settings/footer-glass-material): footer uses increased tint
    // alpha (0.42 dark / 0.48 light) matching card-glass.md §1.1 saturated
    // frost spec, replacing the previous 0.30/0.38 which read as opaque.
    // The footer now transmits backdrop colour like content cards, eliminating
    // the "opaque reset strip" appearance flagged in loop 93 review.
    let card_tint_a: f32 = if theme.dark { 0.42 } else { 0.48 };
    let card_tint_rgb: [u8; 3] = if theme.dark { [40, 42, 52] } else { [220, 222, 228] };
    let base = theme.token("bg").unwrap_or(theme.bg);
    let band = [
        ((base[0] as f32 * (1.0 - card_tint_a)) + (card_tint_rgb[0] as f32 * card_tint_a)).round() as u8,
        ((base[1] as f32 * (1.0 - card_tint_a)) + (card_tint_rgb[1] as f32 * card_tint_a)).round() as u8,
        ((base[2] as f32 * (1.0 - card_tint_a)) + (card_tint_rgb[2] as f32 * card_tint_a)).round() as u8,
    ];
    let band_w = (right + 16).min(ww) - left;
    // Footer gutter uses the same card frost as the footer band instead of
    // clear glass showing raw wallpaper, producing a continuous frosted
    // surface from content bottom through to the footer band.
    let gutter = 8i32;
    buf.fill_rect(left, wh - FOOTER_H - gutter, band_w.max(0) as u32, gutter as u32, band);
    // Subtle gradient at the top of the gutter blending from transparent
    // to the card frost for smooth transition.
    let shadow_c = [0u8, 0, 0];
    for i in 0..4 {
        let alpha = ((4 - i) as f32 / 4.0 * 0.08).clamp(0.0, 1.0);
        let c = sankasi_toolkit::anim::mix(band, shadow_c, alpha);
        buf.fill_rect(left, wh - FOOTER_H - gutter - 4 + i, band_w.max(0) as u32, 1, c);
    }
    buf.fill_rect(left, wh - FOOTER_H, band_w.max(0) as u32, FOOTER_H as u32, band);
    // Rim highlight on footer top edge matching card rim α 0.45/0.50 so the
    // footer reads as frosted glass consistent with content cards.
    let rim_a: f32 = if theme.dark { 0.45 } else { 0.50 };
    let rim_c = [255u8, 255, 255];
    for rpx in left..(left + band_w) {
        if rpx < 0 || rpx >= ww { continue; }
        let idx = ((wh - FOOTER_H) as u32 * buf.size_px().0 + rpx as u32) as usize;
        let pixels = buf.pixels_mut();
        if idx < pixels.len() {
            let dst = sankasi_toolkit::render::u32_to_rgb(pixels[idx]);
            let blended = [
                ((dst[0] as f32 + (rim_c[0] as f32 - dst[0] as f32) * rim_a).round() as u8),
                ((dst[1] as f32 + (rim_c[1] as f32 - dst[1] as f32) * rim_a).round() as u8),
                ((dst[2] as f32 + (rim_c[2] as f32 - dst[2] as f32) * rim_a).round() as u8),
            ];
            pixels[idx] = sankasi_toolkit::render::rgb_to_u32(blended);
        }
    }
    let lw = role_w(font, Role::Headline, RESET_LABEL);
    let (x, y, w, h) = footer_button_rect(right, wh, lw);
    let enabled = !crate::pane_reset::pending(pane_label).is_empty();
    let st = hits::interaction(x, y, w as u32, h as u32);
    let (hover, pressed) = (enabled && st.hovered, enabled && st.pressed);
    // BL4411: on the acrylic a disabled label is the ink a little dimmed, not mixed 60% into the backing (which left it blue on blue)
    let dim = if sankasi_toolkit::window_focus::glass_key().is_some() { 0.25 } else { 0.6 };
    // BL9086: Reset button uses accent fill + accent_fg label per depth-text-glass §2.3
    // for stronger action emphasis instead of the previous tertiary border-only style.
    let accent = tok(theme, "accent", [100, 140, 200]);
    let accent_fg = tok(theme, "accent_fg", [255, 255, 255]);
    let edge = if enabled { accent } else { mix_c(accent, band, 0.6) };
    buf.fill_rounded_rect(x, y, w as u32, h as u32, 10, edge);
    let inner = if !enabled { mix_c(accent, band, 0.6) } else if pressed { mix_c(accent, [0, 0, 0], 0.15) } else if hover { mix_c(accent, [255, 255, 255], 0.10) } else { accent };
    buf.fill_rounded_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, 9, inner);
    let label_c = if !enabled { mix_c(accent_fg, band, dim) } else { accent_fg };
    role_text(buf, font, Role::Headline, x + 12, y + (h - 20) / 2, RESET_LABEL, label_c);
    if enabled {
        // the footer is not content: it must not move the end of the scroll
        let cb = content_bottom();
        hits::add(x, y, w as u32, h as u32, hits::Act::PaneReset(pane_label));
        CONTENT_BOTTOM.with(|b| b.set(cb));
    }
}

fn mix_c(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

// ---- BL3474: the Reduce Motion preview ---------------------------------------------------------------------------------------------------

thread_local! {
    static PREVIEW_T0: Cell<Option<Instant>> = const { Cell::new(None) };
    static PREVIEW_DRAWN: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The preview was drawn in the last 200 ms and moves (the window draws again while it does).
pub fn preview_running(now: Instant) -> bool {
    PREVIEW_DRAWN.with(|d| d.get()).is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(200)) && PREVIEW_MOVES.with(|m| m.get())
}

/// BL9486 (astra54/appearance-motion-demonstrator): resets the motion preview
/// animation timer so clicking the Preview button replays the 240×120 miniature
/// transition from the start with the current reduce-motion setting.
pub fn reset_preview_timer() {
    PREVIEW_T0.with(|t| t.set(None));
}

thread_local! {
    static PREVIEW_MOVES: Cell<bool> = const { Cell::new(false) };
}

/// BL9486 (astra54/appearance-motion-demonstrator): the window's rectangle
/// inside the 240×120 landscape canvas at `frame`: 128×96 centred within
/// the canvas, scaled. Replaces the old 120×120 square / 64×48 geometry.
pub fn preview_window(canvas_x: i32, canvas_y: i32, scale: f32) -> (i32, i32, i32, i32) {
    let (w, h) = ((crate::motion_preview::WINDOW_W as f32 * scale).round() as i32, (crate::motion_preview::WINDOW_H as f32 * scale).round() as i32);
    let cx = canvas_x + crate::motion_preview::WIDTH / 2;
    let cy = canvas_y + crate::motion_preview::HEIGHT / 2;
    (cx - w / 2, cy - h / 2, w, h)
}

/// Draw the preview with its square's top-left at (x, y) for the setting `reduced`; returns the y below its "Preview" label.
/// BL9486 (astra54/appearance-motion-demonstrator): renders the 240×120 px
/// landscape motion preview below the Reduce motion switch. Normal mode
/// replays the window-open transition with spatial travel; reduced mode
/// shows the identical final geometry without animation. Returns the y
/// coordinate below the preview for subsequent layout.
pub fn draw_preview(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, reduced: bool) -> i32 {
    let now = Instant::now();
    let t0 = PREVIEW_T0.with(|t| match t.get() {
        Some(t0) if now.saturating_duration_since(PREVIEW_DRAWN.with(|d| d.get()).unwrap_or(now)) < Duration::from_millis(500) => t0,
        _ => {
            t.set(Some(now));
            now
        }
    });
    PREVIEW_DRAWN.with(|d| d.set(Some(now)));
    PREVIEW_MOVES.with(|m| m.set(crate::motion_preview::animating(reduced)));
    let f = crate::motion_preview::frame(now.saturating_duration_since(t0).as_secs_f64() * 1000.0, reduced);
    let pw = crate::motion_preview::WIDTH;
    let ph = crate::motion_preview::HEIGHT;
    let surface = tok(theme, "surface", [33, 38, 46]);
    // Outer border and inner fill for the 240×120 landscape canvas.
    buf.fill_rounded_rect(x, y, pw as u32, ph as u32, 10, mix_c(surface, border(theme), 0.4));
    buf.fill_rounded_rect(x + 1, y + 1, (pw - 2) as u32, (ph - 2) as u32, 9, surface);
    let acc = tok(theme, "accent", theme.accent);
    // Centre the miniature window within the landscape canvas.
    let win_cx = x + pw / 2;
    let win_cy = y + ph / 2;
    let ww = (crate::motion_preview::WINDOW_W as f32 * f.scale).round() as i32;
    let wh = (crate::motion_preview::WINDOW_H as f32 * f.scale).round() as i32;
    let wx = win_cx - ww / 2;
    let wy = win_cy - wh / 2;
    buf.fill_rounded_rect(wx, wy, ww.max(0) as u32, wh.max(0) as u32, 6, mix_c(surface, acc, 0.6 * f.opacity));
    buf.fill_rounded_rect(wx + 1, wy + 1, (ww - 2).max(0) as u32, (wh - 2).max(0) as u32, 5, mix_c(surface, acc, 0.2 * f.opacity));
    if f.reduced_label {
        let lw = role_w(font, Role::Caption, crate::motion_preview::REDUCED_LABEL);
        role_text(buf, font, Role::Caption, x + pw - 8 - lw, y + ph - 8 - 16, crate::motion_preview::REDUCED_LABEL, text_muted(theme));
    }
    let label_w = role_w(font, Role::Caption, "Preview");
    role_text(buf, font, Role::Caption, x + pw / 2 - label_w / 2, y + ph + 8, "Preview", text_muted(theme));
    y + ph + 8 + 16
}

#[cfg(test)]
#[path = "links_ui_tests.rs"]
mod links_ui_tests;
