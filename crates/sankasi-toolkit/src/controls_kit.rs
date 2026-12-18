//! BL10031: the shared controls the Controls Gallery needs and the toolkit did not have: the text and search fields with their text, the
//! stepper, the progress bar, the spoked spinner, the list row with a disclosure chevron, the section header and the group box. The sizes are
//! those of docs/backlog.md BL10030. Like `controls`, each is one function that paints the control in logical pixels.
use crate::controls::{self, aa_round_rect, aa_round_rect_a, spec};
use crate::interaction::State;
use crate::render::{pack, unpack, Renderer};
use crate::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

/// A field's height (its large size).
pub const FIELD_H: i32 = 28;
pub const STEPPER_W: i32 = 13;
pub const STEPPER_H: i32 = 22;
pub const PROGRESS_H: i32 = 6;
pub const SPINNER: i32 = 16;
pub const SPOKES: usize = 12;
/// A list row's height.
pub const LIST_ROW_H: i32 = 28;

fn secondary(theme: &Theme) -> [u8; 3] {
    theme.token("text_secondary").unwrap_or(theme.mut_)
}

/// The baseline that centres a line of `font` in a box `h` high at `y`.
fn baseline(font: &FontCache, y: i32, h: i32) -> i32 {
    y + (h - font.line_height().ceil() as i32) / 2 + font.ascent().round() as i32
}

/// A line of text at `x`, centred in a box `h` high at `y`.
pub(crate) fn label(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, h: i32, text: &str, ink: [u8; 3]) {
    let base = baseline(font, y, h);
    draw_text_baseline(buf, font, x, base, text, ink);
}

/// `text`, cut with an ellipsis where it would be wider than `w`.
fn fit(font: &FontCache, text: &str, w: i32) -> String {
    if font.measure(text) <= w as f32 {
        return text.to_string();
    }
    let mut cut: Vec<char> = text.chars().collect();
    while !cut.is_empty() {
        cut.pop();
        let shown = cut.iter().collect::<String>().trim_end().to_string() + "\u{2026}";
        if font.measure(&shown) <= w as f32 {
            return shown;
        }
    }
    String::new()
}

/// A round-capped line from `a` to `b`, `width` px wide, at `alpha`.
fn line(buf: &mut Renderer, a: (f32, f32), b: (f32, f32), width: f32, colour: [u8; 3], alpha: f32) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (mut x0, mut y0, mut x1, mut y1) = (0i32, 0i32, bw as i32, bh as i32);
    if let Some(c) = buf.clip_y_max() {
        y1 = y1.min(c as i32);
    }
    if let Some((cx, cy, cw, ch)) = buf.clip_rect() {
        (x0, y0) = (cx as i32, cy as i32);
        (x1, y1) = (x1.min((cx + cw) as i32), y1.min((cy + ch) as i32));
    }
    let pad = width / 2.0 + 1.0;
    x0 = x0.max(((a.0.min(b.0) - pad) * k).floor() as i32);
    y0 = y0.max(((a.1.min(b.1) - pad) * k).floor() as i32);
    x1 = x1.min(((a.0.max(b.0) + pad) * k).ceil() as i32);
    y1 = y1.min(((a.1.max(b.1) + pad) * k).ceil() as i32);
    let d = (b.0 - a.0, b.1 - a.1);
    let len2 = (d.0 * d.0 + d.1 * d.1).max(1e-6);
    let px = buf.pixels_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            let p = ((x as f32 + 0.5) / k - a.0, (y as f32 + 0.5) / k - a.1);
            let t = ((p.0 * d.0 + p.1 * d.1) / len2).clamp(0.0, 1.0);
            let dist = (p.0 - t * d.0).hypot(p.1 - t * d.1);
            let cover = (0.5 - (dist - width / 2.0) * k).clamp(0.0, 1.0) * alpha;
            if cover > 0.0 {
                let i = (y as u32 * bw + x as u32) as usize;
                let under = unpack(px[i]);
                px[i] = pack(std::array::from_fn(|c| (under[c] as f32 + (colour[c] as f32 - under[c] as f32) * cover).round() as u8));
            }
        }
    }
}

/// A text field: the shared field body with its `value` (or `placeholder`, in the secondary colour) and, when `active`, the caret.
pub fn draw_text_field(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), value: &str, placeholder: &str, active: bool) {
    let (x, y, w, h) = rect;
    controls::draw_field_body(buf, theme, x, y, w, h, active);
    field_text(buf, theme, font, (x + 8, y, w - 16, h), value, placeholder, active);
}

fn field_text(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, (x, y, w, h): (i32, i32, i32, i32), value: &str, placeholder: &str, active: bool) {
    let (text, ink) = if value.is_empty() { (placeholder, secondary(theme)) } else { (value, theme.fg) };
    let text = fit(font, text, w);
    label(buf, font, x, y, h, &text, ink);
    if active {
        // in an empty field the caret stands before the placeholder, not on its first letter
        let end = if value.is_empty() { -2 } else { font.measure(&text).round() as i32 };
        controls::draw_text_caret(buf, theme, x + end, y + (h - 16) / 2, 16, true);
    }
}

/// A search field: a text field with a magnifier at its left and, when it holds text, a clear button at its right.
pub fn draw_search_field(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), value: &str, placeholder: &str, active: bool) {
    let (x, y, w, h) = rect;
    controls::draw_field_body(buf, theme, x, y, w, h, active);
    let ink = secondary(theme);
    let (gx, cy) = (x as f32 + 8.0, y as f32 + h as f32 / 2.0);
    crate::focus::draw_rounded_ring_rect(buf, gx, cy - 6.0, 10.0, 10.0, 5.0, 1.5, ink);
    line(buf, (gx + 8.6, cy + 2.6), (gx + 12.0, cy + 6.0), 1.6, ink, 1.0);
    let clear = if value.is_empty() { 0 } else { 20 };
    field_text(buf, theme, font, (x + 26, y, w - 34 - clear, h), value, placeholder, active);
    if clear > 0 {
        let cx = (x + w) as f32 - 15.0;
        controls::aa_circle(buf, cx, cy, 7.0, ink);
        let face = controls::raised(theme);
        line(buf, (cx - 2.5, cy - 2.5), (cx + 2.5, cy + 2.5), 1.4, face, 1.0);
        line(buf, (cx + 2.5, cy - 2.5), (cx - 2.5, cy + 2.5), 1.4, face, 1.0);
    }
}

/// A stepper: an up and a down button in one 13 x 22 px body. `up` and `down` are the halves' states; a half under the pointer lights on its own.
pub fn draw_stepper(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, up: State, down: State) {
    let (w, h) = (STEPPER_W as f32, STEPPER_H as f32);
    let r = 4.0;
    let (xf, yf) = (x as f32, y as f32);
    let edge = theme.token("border").unwrap_or(theme.line);
    aa_round_rect(buf, xf, yf, w, h, r, edge);
    aa_round_rect(buf, xf + 1.0, yf + 1.0, w - 2.0, h - 2.0, spec::inner(r, 1.0), controls::raised(theme));
    let half = STEPPER_H / 2;
    for (i, s) in [up, down].into_iter().enumerate() {
        let top = y + i as i32 * half;
        crate::hover::note_handled((x, top, STEPPER_W, half));
        let live = buf.press.state((x, top, STEPPER_W, half));
        let wash = if s.pressed || live.pressed { 0.22 } else if s.hovered || live.hovered { 0.10 } else { 0.0 };
        if wash > 0.0 {
            aa_round_rect_a(buf, xf + 1.0, top as f32 + if i == 0 { 1.0 } else { 0.0 }, w - 2.0, half as f32 - 1.0, 3.0, theme.fg, wash);
        }
        let (cx, cy, d) = (xf + w / 2.0, top as f32 + half as f32 / 2.0, if i == 0 { 1.0 } else { -1.0 });
        line(buf, (cx - 2.5, cy + 1.2 * d), (cx, cy - 1.3 * d), 1.4, theme.fg, 1.0);
        line(buf, (cx, cy - 1.3 * d), (cx + 2.5, cy + 1.2 * d), 1.4, theme.fg, 1.0);
    }
    if up.focus_visible || down.focus_visible {
        controls::draw_field_focus_ring(buf, theme, xf, yf, w, h, r);
    }
}

/// A determinate progress bar, 6 px high and `w` wide: the accent over a quiet track, `value` 0..1.
pub fn draw_progress_bar(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, value: f32) {
    let h = PROGRESS_H as f32;
    aa_round_rect_a(buf, x as f32, y as f32, w as f32, h, h / 2.0, theme.fg, 0.14);
    let fill = w as f32 * value.clamp(0.0, 1.0);
    if fill > 0.0 {
        aa_round_rect(buf, x as f32, y as f32, fill.max(h), h, h / 2.0, theme.token("accent").unwrap_or(theme.accent));
    }
}

/// The indeterminate spinner: 12 spokes in a 16 px square, the darkest at `phase` (0..1 of a turn, clockwise from the top) and fading behind it.
pub fn draw_spinner(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, phase: f32) {
    let (cx, cy) = (x as f32 + SPINNER as f32 / 2.0, y as f32 + SPINNER as f32 / 2.0);
    let head = (phase.rem_euclid(1.0) * SPOKES as f32) as usize % SPOKES;
    for i in 0..SPOKES {
        let (s, c) = (i as f32 / SPOKES as f32 * std::f32::consts::TAU).sin_cos();
        let behind = (head + SPOKES - i) % SPOKES;
        let alpha = 0.85 - 0.65 * behind as f32 / (SPOKES - 1) as f32;
        line(buf, (cx + 4.0 * s, cy - 4.0 * c), (cx + 7.0 * s, cy - 7.0 * c), 1.5, theme.fg, alpha);
    }
}

/// A list row with a disclosure chevron (right when closed, down when `open`), its label and a value at the right end.
pub fn draw_disclosure_row(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), label: &str, value: &str, open: bool, selected: bool, focused: bool) {
    let (x, y, w, h) = rect;
    let mut ink = theme.fg;
    let mut quiet = secondary(theme);
    let level = crate::hover::level(buf, rect, theme.reduce_motion);
    if selected {
        controls::draw_selected_row_solid(buf, theme, x, y, w, h);
        ink = controls::selected_row_solid_fg(theme);
        quiet = ink;
    } else if level > 0.0 {
        controls::draw_hover_row(buf, theme, x, y, w, h, level);
    }
    if buf.press.state(rect).pressed {
        aa_round_rect_a(buf, x as f32, y as f32, w as f32, h as f32, spec::radius("selection"), theme.fg, 0.08);
    }
    let (cx, cy) = (x as f32 + 15.0, y as f32 + h as f32 / 2.0);
    let pts = if open { [(-3.5, -1.8), (0.0, 1.8), (3.5, -1.8)] } else { [(-1.8, -3.5), (1.8, 0.0), (-1.8, 3.5)] };
    for s in pts.windows(2) {
        line(buf, (cx + s[0].0, cy + s[0].1), (cx + s[1].0, cy + s[1].1), 1.5, quiet, 1.0);
    }
    let base = baseline(font, y, h);
    let value_w = if value.is_empty() { 0 } else { font.measure(value).ceil() as i32 + 8 };
    let label = fit(font, label, w - 26 - 8 - value_w);
    draw_text_baseline(buf, font, x + 26, base, &label, ink);
    if value_w > 0 {
        draw_text_baseline(buf, font, x + w - value_w, base, value, quiet);
    }
    if focused {
        controls::draw_focus_ring_for(buf, theme, x, y, w, h, "selection");
    }
}

/// The header over a group: 13 px semibold in the secondary colour. Returns its height.
pub fn draw_section_header(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, text: &str) -> i32 {
    let mut font = FontCache::with_weight(13.0, 600);
    let text = fit(&font, text, w);
    let base = y + font.ascent().round() as i32;
    draw_text_baseline(buf, &mut font, x, base, &text, secondary(theme));
    font.line_height().ceil() as i32
}

/// The group box that holds a form's rows: the raised face at the card radius with a hairline edge. A solid surface, never glass.
pub fn draw_group_box(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32) {
    let r = spec::radius("card");
    aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, r, theme.token("border").unwrap_or(theme.line));
    aa_round_rect(buf, x as f32 + 1.0, y as f32 + 1.0, w as f32 - 2.0, h as f32 - 2.0, spec::inner(r, 1.0), controls::raised(theme));
}
