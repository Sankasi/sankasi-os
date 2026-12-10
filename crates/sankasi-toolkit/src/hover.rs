//! BL4410 (toolkit/hover-states-everywhere): the one toolkit component for pointer
//! feedback on every interactive element. macOS-style: a subtle `hover` fill lift on
//! hover, the darker `selected`/press fill while pressed, for buttons and toolbar
//! icons; the same wash as the list/sidebar row highlight; a pill hover chip for
//! top-bar items and launcher tiles. Colours only through the look-and-feel tokens;
//! the fade duration comes from the motion registry's `shell.hover` event (the fast
//! token, 140 ms, section 9 — the caller drives `level` 0..1 with `anim::HoverAnim`).
//! No gloss, no glare, no specular highlight: the fill is one flat token colour at
//! one alpha, exactly like `draw_hover_row`.
//!
//! Links underline on hover and the pointer wears the I-beam over text (the Window's
//! `set_pointer_shape`); traffic lights show their glyphs on hover (ssd hover_progress).

use crate::anim;
use crate::controls::{aa_round_rect_a, spec};
use crate::render::Renderer;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

/// A rectangle (x, y, w, h) in the renderer's logical pixels.
pub type Rect = (i32, i32, i32, i32);

/// BL4410: one rectangle's hover fade: where it is heading, the level it started from and when.
#[derive(Clone, Copy)]
struct Fade {
    target: bool,
    from: f32,
    at: Instant,
}

thread_local! {
    /// The rectangles that drew their own hover in the frame being painted (see [`begin_frame`], [`handled`]).
    static SEEN: RefCell<Vec<Rect>> = const { RefCell::new(Vec::new()) };
    static FADES: RefCell<HashMap<Rect, Fade>> = RefCell::new(HashMap::new());
    static CLOCK: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

fn now() -> Instant {
    CLOCK.with(|c| c.get()).unwrap_or_else(Instant::now)
}

/// Tests: hold the hover clock at `t` (None: the real clock).
pub fn set_clock(t: Option<Instant>) {
    CLOCK.with(|c| c.set(t));
}

/// Tests: forget every fade.
pub fn reset() {
    FADES.with(|f| f.borrow_mut().clear());
    begin_frame();
}

fn duration_ms() -> f64 {
    anim::event_plan(HOVER_EVENT).0
}

fn progress(f: &Fade, t: Instant, reduced: bool) -> f32 {
    let to = if f.target { 1.0 } else { 0.0 };
    let (ms, curve) = anim::event_plan(HOVER_EVENT);
    if reduced || ms <= 0.0 {
        return to;
    }
    let u = t.saturating_duration_since(f.at).as_secs_f64() / (ms / 1000.0);
    f.from + (to - f.from) * curve.eval(u.clamp(0.0, 1.0)) as f32
}

/// BL4410: the eased hover level (0..1) of the element at `rect`, from the renderer's pointer (`buf.press`). It fades in over the `shell.hover`
/// token (look-and-feel section 4: 140 ms, standard) when the pointer comes over it and out when it leaves; with `reduced` (Reduce motion) it
/// jumps. Every toolkit painter that reacts to the pointer calls this; the rectangle is remembered so the pointer crossing its edge repaints
/// the window ([`crossed`]) and the window keeps painting while the fade runs ([`animating`]).
pub fn level(buf: &Renderer, rect: Rect, reduced: bool) -> f32 {
    note_handled(rect);
    fade_level(buf, rect, reduced)
}

/// [`level`] without marking `rect` as a control that drew its own hover: the lift [`overlay`] lays over a control is not that control's own
/// hover (else the second glass pass, or the next frame, would take the lift for one and leave the control without any).
fn fade_level(buf: &Renderer, rect: Rect, reduced: bool) -> f32 {
    let hovered = buf.press.state(rect).hovered;
    let t = now();
    FADES.with(|fades| {
        let mut fades = fades.borrow_mut();
        if fades.len() > 2048 {
            fades.retain(|_, f| f.target);
        }
        let f = fades.entry(rect).or_insert(Fade { target: false, from: 0.0, at: t });
        if f.target != hovered {
            let cur = progress(f, t, reduced);
            *f = Fade { target: hovered, from: cur, at: t };
        }
        progress(f, t, reduced)
    })
}

/// BL4410: the pointer's shape over a region: the default arrow, the I-beam over editable text, the pointing hand over a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Text,
    Pointer,
}

thread_local! {
    /// The cursor regions the frame being painted declares, and those of the frame last presented (what the pointer is over).
    static PENDING_CURSORS: RefCell<Vec<(Rect, Cursor)>> = const { RefCell::new(Vec::new()) };
    static CURSORS: RefCell<Vec<(Rect, Cursor)>> = const { RefCell::new(Vec::new()) };
}

/// A painter declares that the pointer over `rect` wears `cursor` (a text field: the I-beam; a link: the pointing hand).
pub fn cursor_region(rect: Rect, cursor: Cursor) {
    PENDING_CURSORS.with(|c| c.borrow_mut().push((rect, cursor)));
}

/// The frame is presented: its cursor regions are what the pointer is over from now on (the window calls this from `present`).
pub fn commit_frame() {
    // the frame's record of which controls drew their own hover is done with (an app that never calls `begin_frame` does not grow it)
    begin_frame();
    let pending = PENDING_CURSORS.with(|c| std::mem::take(&mut *c.borrow_mut()));
    CURSORS.with(|c| *c.borrow_mut() = pending);
}

/// The cursor for the pointer at (x, y) (logical px): the last region painted there, the default arrow outside every region.
pub fn cursor_at(x: f64, y: f64) -> Cursor {
    CURSORS.with(|c| {
        c.borrow()
            .iter()
            .rev()
            .find(|&&((rx, ry, rw, rh), _)| x >= rx as f64 && y >= ry as f64 && x < (rx + rw) as f64 && y < (ry + rh) as f64)
            .map(|&(_, k)| k)
            .unwrap_or(Cursor::Default)
    })
}

/// A new frame: forget which rectangles drew their own hover (an app calls this before it paints).
pub fn begin_frame() {
    SEEN.with(|s| s.borrow_mut().clear());
}

/// An app's own painter drew the hover of `rect` (its hit system answered "hovered" for it): [`overlay_unhandled`] leaves it alone.
pub fn note_handled(rect: Rect) {
    SEEN.with(|s| s.borrow_mut().push(rect));
}

/// Whether some control at the point (x, y) drew its own hover this frame.
pub fn handled(x: i32, y: i32) -> bool {
    SEEN.with(|s| s.borrow().iter().any(|&(rx, ry, rw, rh)| x >= rx && y >= ry && x < rx + rw && y < ry + rh))
}

/// BL4410: the hover of a control whose painter has none of its own: a faint lift laid over it, the design team's `surface_glass_hover` (white at 6 % on
/// the dark look, black at 4 % on the light one: translucent, so the label stays as it was), at the shared fade.
pub fn overlay(buf: &mut Renderer, theme: &Theme, rect: Rect, radius: f32) {
    let level = fade_level(buf, rect, theme.reduce_motion);
    if level <= 0.0 {
        return;
    }
    let (c, a) = if theme.dark { ([255u8, 255, 255], 0.06) } else { ([0u8, 0, 0], 0.04) };
    let (x, y, w, h) = rect;
    aa_round_rect_a(buf, x as f32, y as f32, w.max(0) as f32, h.max(0) as f32, radius, c, a * level);
}

/// [`overlay`] for each of an app's registered controls whose painter drew no hover of its own this frame (its centre is in no rectangle
/// [`handled`] saw). Called once the frame's controls are drawn and registered.
pub fn overlay_unhandled(buf: &mut Renderer, theme: &Theme, rects: &[Rect], radius: f32) {
    // a control is handled by a hover rectangle holding its centre and of about its own size (a whole row or card that answered for its
    // hover is not the hover of a small control inside it)
    let own = |&(x, y, w, h): &Rect| {
        let (cx, cy, area) = (x + w / 2, y + h / 2, (w as i64) * (h as i64));
        SEEN.with(|s| s.borrow().iter().any(|&(rx, ry, rw, rh)| cx >= rx && cy >= ry && cx < rx + rw && cy < ry + rh && (rw as i64) * (rh as i64) <= 4 * area))
    };
    let todo: Vec<Rect> = rects.iter().copied().filter(|r| r.2 > 0 && r.3 > 0 && !own(r)).collect();
    for r in todo {
        overlay(buf, theme, r, radius);
    }
}

/// BL4410: the largest rectangle (px²) that still counts as a control for the lift (a 250 px square); larger ones are surfaces (a map,
/// a canvas, a modal's dismiss area).
pub const CONTROL_MAX_AREA: i64 = 64_000;

/// BL4410: [`overlay_unhandled`] over the controls among `rects` (an app's whole hit map): surfaces larger than [`CONTROL_MAX_AREA`] and
/// containers of other hit rectangles (a card whose buttons hover on their own) are left alone.
pub fn overlay_controls(buf: &mut Renderer, theme: &Theme, rects: &[Rect], radius: f32) {
    let holds = |o: &Rect, i: &Rect| o != i && i.0 >= o.0 && i.1 >= o.1 && i.0 + i.2 <= o.0 + o.2 && i.1 + i.3 <= o.1 + o.3;
    let controls: Vec<Rect> = rects
        .iter()
        .copied()
        .filter(|r| r.2 > 0 && r.3 > 0 && (r.2 as i64) * (r.3 as i64) <= CONTROL_MAX_AREA && !rects.iter().any(|i| holds(r, i)))
        .collect();
    overlay_unhandled(buf, theme, &controls, radius);
}

/// Whether a hover fade is still running (the window keeps its frame tick, as for its focus fill).
pub fn animating(at: Instant) -> bool {
    let ms = duration_ms();
    FADES.with(|fades| {
        fades.borrow().values().any(|f| {
            let elapsed = at.saturating_duration_since(f.at).as_secs_f64() * 1000.0;
            elapsed < ms && progress(f, at, false) != if f.target { 1.0 } else { 0.0 }
        })
    })
}

/// Whether the pointer moving from `before` to `after` (logical px) enters or leaves an element a painter asked [`level`] about: the window
/// repaints then, so the hover shows without waiting for another event.
pub fn crossed(before: Option<(f64, f64)>, after: Option<(f64, f64)>) -> bool {
    let inside = |p: Option<(f64, f64)>, (x, y, w, h): Rect| {
        p.is_some_and(|(px, py)| w > 0 && h > 0 && px >= x as f64 && py >= y as f64 && px < (x + w) as f64 && py < (y + h) as f64)
    };
    FADES.with(|fades| fades.borrow().keys().any(|r| inside(before, *r) != inside(after, *r)))
}

/// The motion-registry event whose duration and curve drive every hover fade of
/// this component (`shell.hover`: the fast token, 140 ms, look-and-feel section 9).
pub const HOVER_EVENT: &str = "shell.hover";

/// The hover fill of a button or toolbar icon at eased `level` (0..1), and the
/// darker press fill while the pointer holds the button down. `(x, y, w, h)` is
/// the element's rectangle, `radius` its corner radius (role sm 6 for toolbar
/// icons, the element's own radius for buttons). The pressed fill is the theme's
/// `selected` role — visibly darker than the `hover` lift, never a gloss cue.
pub fn control_fill(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, radius: f32, level: f32, pressed: bool) {
    let hover = theme.token("hover").unwrap_or([37, 42, 50]);
    // BL4410: the press state is a darker fill than the hover lift (macOS: press deepens
    // the hover colour); `selected` can be lighter than `hover` on some themes, so the
    // press mixes the hover toward black when it would not read darker.
    let press = {
        let sel = theme
            .token("selected")
            .unwrap_or_else(|| anim::mix(hover, theme.fg, 0.12));
        if sel.iter().copied().map(|v| v as i32).sum::<i32>() < hover.iter().copied().map(|v| v as i32).sum::<i32>() {
            sel
        } else {
            anim::mix(hover, [0, 0, 0], 0.25)
        }
    };
    let c = if pressed { press } else { hover };
    let a = if pressed { 1.0 } else { spec::hover_wash() };
    aa_round_rect_a(buf, x as f32, y as f32, w.max(0) as f32, h.max(0) as f32, radius, c, a * level.clamp(0.0, 1.0));
}

/// The hover highlight of a list or sidebar row: the same wash as
/// [`crate::controls::draw_hover_row`], through this component's one entry point.
pub fn row_highlight(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, level: f32) {
    crate::controls::draw_hover_row(buf, theme, x, y, w, h, level.clamp(0.0, 1.0));
}

/// The hover chip of a top-bar item or a launcher tile: a fully rounded pill
/// (`radius = h / 2`) behind the item, at the eased `level`.
pub fn hover_chip(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, level: f32) {
    let hover = theme.token("hover").unwrap_or([37, 42, 50]);
    aa_round_rect_a(buf, x as f32, y as f32, w.max(0) as f32, h.max(0) as f32, (h.max(0) as f32) / 2.0, hover,
        spec::hover_wash() * level.clamp(0.0, 1.0));
}

#[cfg(test)]
mod bl4410_tests {
    use super::*;
    use crate::render::{rgb_to_u32, u32_to_rgb};
    use sankasi_ui::theme::Theme;

    const W: u32 = 900;
    const H: u32 = 508;

    fn px(buf: &Renderer, x: u32, y: u32) -> [u8; 3] {
        let (bw, _) = buf.size_px();
        u32_to_rgb(buf.pixels()[(y * bw + x) as usize])
    }

    fn sum(c: [u8; 3]) -> i32 { c[0] as i32 + c[1] as i32 + c[2] as i32 }

    /// BL4410: the control fill at rest is nothing, on hover a visible lift, pressed darker than hover.
    #[test]
    fn bl4410_control_fill_rest_hover_pressed_are_three_distinct_looks() {
        let t = Theme::dark();
        let render = |level: f32, pressed: bool| {
            let mut b = Renderer::new_scaled_f(W, H, 2.0);
            b.clear(t.panel);
            control_fill(&mut b, &t, 20, 20, 120, 36, 6.0, level, pressed);
            b
        };
        let rest = render(0.0, false);
        let hov = render(1.0, false);
        let prs = render(1.0, true);
        let (cx, cy) = (160, 76); // inside the rect, at scale 2
        let panel = px(&rest, cx, cy);
        assert_eq!(panel, t.panel, "rest: no fill behind the control");
        let h = px(&hov, cx, cy);
        let p = px(&prs, cx, cy);
        assert_ne!(h, panel, "hover: a visible fill lift");
        assert_ne!(p, h, "pressed: darker than hover");
        assert!(sum(p) < sum(h), "pressed fill must be darker than the hover lift: {p:?} vs {h:?}");
        // hover is the flat hover token (no gloss: one colour across the fill)
        assert_eq!(px(&hov, 60, 60), px(&hov, 260, 90), "hover fill is one flat colour (no gloss band)");
    }

    /// BL4410: the row highlight washes in with level and matches draw_hover_row.
    #[test]
    fn bl4410_row_highlight_matches_draw_hover_row_and_eases() {
        let t = Theme::dark();
        let mut a = Renderer::new_scaled_f(W, H, 2.0);
        a.clear(t.panel);
        row_highlight(&mut a, &t, 20, 20, 200, 36, 1.0);
        let mut b = Renderer::new_scaled_f(W, H, 2.0);
        b.clear(t.panel);
        crate::controls::draw_hover_row(&mut b, &t, 20, 20, 200, 36, 1.0);
        assert_eq!(px(&a, 200, 76), px(&b, 200, 76), "row highlight is the shared draw_hover_row wash");
        let mut c = Renderer::new_scaled_f(W, H, 2.0);
        c.clear(t.panel);
        row_highlight(&mut c, &t, 20, 20, 200, 36, 0.0);
        assert_eq!(px(&c, 200, 76), t.panel, "level 0: no highlight");
    }

    /// BL4410: the hover chip is a fully rounded pill behind top-bar items and launcher tiles.
    #[test]
    fn bl4410_hover_chip_is_a_fully_rounded_pill() {
        let t = Theme::dark();
        let mut b = Renderer::new_scaled_f(W, H, 2.0);
        b.clear(t.panel);
        let (x, y, w, h): (u32, u32, u32, u32) = (40, 40, 120, 28);
        hover_chip(&mut b, &t, x as i32, y as i32, w as i32, h as i32, 1.0);
        let mid = px(&b, (x + w / 2) * 2, (y + h / 2) * 2);
        assert_ne!(mid, t.panel, "the chip is painted inside the pill");
        // the square corner (outside the pill's rounding) is untouched
        let (bw, _) = b.size_px();
        let corner = b.pixels()[(y * 2 * bw + x * 2) as usize];
        assert_eq!(u32_to_rgb(corner), t.panel, "the chip is fully rounded: its square corner is not painted");
        let mut c = Renderer::new_scaled_f(W, H, 2.0);
        c.clear(t.panel);
        hover_chip(&mut c, &t, x as i32, y as i32, w as i32, h as i32, 0.0);
        assert_eq!(px(&c, (x + w / 2) * 2, (y + h / 2) * 2), t.panel, "level 0: no chip");
    }

    /// BL4410: the hover fill uses the theme's hover token (no hard-coded colour).
    #[test]
    fn bl4410_hover_fill_is_the_hover_token() {
        let t = Theme::dark();
        let hover = t.token("hover").unwrap_or([37, 42, 50]);
        let mut b = Renderer::new_scaled_f(W, H, 2.0);
        b.clear(t.panel);
        control_fill(&mut b, &t, 20, 20, 120, 36, 6.0, 1.0, false);
        #[allow(unused_variables)] // BL4845 warnings sweep
        let (bw, _) = b.size_px();
        // centre pixel: panel + hover at hover_wash alpha — closer to hover than panel is
        let got = px(&b, 160, 76);
        let d_panel = sum([got[0].abs_diff(t.panel[0]), got[1].abs_diff(t.panel[1]), got[2].abs_diff(t.panel[2])]);
        let d_hover = sum([got[0].abs_diff(hover[0]), got[1].abs_diff(hover[1]), got[2].abs_diff(hover[2])]);
        assert!(d_hover < d_panel, "the hovered fill must sit between panel and the hover token, nearer hover: got {got:?}, panel {:?}, hover {:?}", t.panel, hover);
        let _ = rgb_to_u32(hover);
    }

    /// BL4410: the fade duration is the motion registry's shell.hover event (fast token, section 9) — no hard-coded duration.
    #[test]
    fn bl4410_fade_uses_the_shell_hover_event() {
        assert_eq!(HOVER_EVENT, "shell.hover");
        let src = include_str!("hover.rs");
        assert!(!src[..src.find("#[cfg(test)]").unwrap_or(src.len())].contains("from_millis"), "BL4410: no hard-coded duration; the registry event carries it");
    }
}
