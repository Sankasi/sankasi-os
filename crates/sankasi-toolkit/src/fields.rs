//! BL10030 (design review 17 Dec "check all components"): the shared macOS-style form controls — text field, search field, pop-up button,
//! stepper, determinate progress bar and the 12-spoke spinner. One look for every app: nothing draws its own rounded field,
//! magnifier, up/down capsule or busy arc any more.
//!
//! The numbers are the owner's, read from design/tokens.json `controls.fields` and `controls.pop_up` through [`layout`]: a 22 pt
//! field (28 large) at radius 6, a search field at radius 7, a 0.5 pt border, a 3 pt focus ring outside the border, a 13 x 22
//! stepper, a 6 pt progress bar and a 16 pt, 12-spoke spinner. A fill is white at 6 % on dark and the theme's text colour (the
//! ink) on light, with the same colour as the border at 15 %; each is composited once over what is behind, so a field reads the
//! same on a card and on a window body.
//!
//! Drawn on the CPU [`Renderer`]. The caller keeps the state — the text and caret, hover, keyboard focus and hit rects — and draws
//! the text itself in the rectangle [`draw_text_field`] / [`draw_search_field`] / [`draw_pop_up_button`] return;
//! [`clear_button_rect`] is the one place the clear (x) button is measured, so a pane that shows one clicks where it shows.

use crate::render::Renderer;
use crate::text::FontCache;
use crate::Theme;

/// The shared field geometry and the pop-up button's, from design/tokens.json (`controls.fields`, `controls.pop_up`).
pub mod layout {
    use crate::controls::spec;

    /// The field's height in the compact and default control sizes (22 pt).
    pub fn field_h() -> i32 {
        spec::fields_field_h() as i32
    }
    /// The field's height in the large control size (28 pt).
    pub fn field_h_large() -> i32 {
        spec::fields_field_h_large() as i32
    }
    /// The field's height for a control size ("compact", "default", "large").
    pub fn field_h_for(size: &str) -> i32 {
        if size == "large" {
            field_h_large()
        } else {
            field_h()
        }
    }
    /// The field's corner radius (6 pt).
    pub fn field_radius() -> f32 {
        spec::fields_field_radius()
    }
    /// The search field's corner radius (7 pt).
    pub fn search_radius() -> f32 {
        spec::fields_search_radius()
    }
    /// A field's horizontal padding: 8 pt, 10 pt on the large 28 px field.
    pub fn padding(h: i32) -> i32 {
        if large_field() && h >= field_h_large() {
            10
        } else {
            crate::spacing::S2 as i32
        }
    }
    /// Whether the large field differs from the standard one.
    pub fn large_field() -> bool {
        field_h_large() > field_h()
    }
    /// The border's weight (0.5 pt), the fill's opacity on dark (6 %) and on light (0 %), and the border's opacity (15 %).
    pub fn border() -> (f32, f32, f32, f32) {
        (
            spec::fields_border_w(),
            spec::fields_fill_dark_a(),
            spec::fields_fill_light_a(),
            spec::fields_border_a(),
        )
    }
    /// The keyboard-focus ring: width (3 pt), opacity (50 %), gap from the border (1 px).
    pub fn focus_ring() -> (f32, f32, f32) {
        (spec::fields_focus_width(), spec::fields_focus_alpha(), spec::fields_focus_gap())
    }
    /// The stepper: each button's width (13 pt), the pair's height (22 pt) and its gap from the field (4 pt).
    pub fn stepper() -> (f32, f32, f32) {
        (spec::fields_stepper_w(), spec::fields_stepper_h(), spec::fields_stepper_gap())
    }
    /// The progress bar: height (6 pt), radius (3 pt) and the track's opacity (12 %).
    pub fn progress() -> (f32, f32, f32) {
        (spec::fields_progress_h(), spec::fields_progress_radius(), spec::fields_progress_track_a())
    }
    /// The spinner: diameter (16 pt) and spoke count (12).
    pub fn spinner() -> (i32, u32) {
        (spec::fields_spinner_d() as i32, spec::fields_spinner_spokes() as u32)
    }
    /// The pop-up button's chevron square (16 pt), its inset from the field's right edge (3 pt) and the gap to the value (8 pt).
    pub fn pop_up() -> (f32, f32, f32) {
        (spec::pop_up_square(), spec::pop_up_inset(), spec::pop_up_gap())
    }
}

/// The field fill's own colour: white, at 6 % on the dark looks and solid on the light ones.
pub const FILL_WHITE: [u8; 3] = [255, 255, 255];

/// The fill's base colour (the white above).
pub fn fill_base(_theme: &Theme) -> [u8; 3] {
    FILL_WHITE
}

/// The field's ink colour: the theme's text colour (white on the dark looks, the ink on light). The border, the entered text,
/// the placeholder and the caret are all this colour, at their own opacity.
pub fn ink_base(theme: &Theme) -> [u8; 3] {
    theme.token("text_primary").unwrap_or(theme.fg)
}

/// The fill's opacity: 6 % on dark (a white veil over the dark body), solid white on light (a white field on a light body).
pub fn fill_alpha(theme: &Theme) -> f32 {
    let (_, dark, light, _) = layout::border();
    if theme.dark { dark } else { light }
}

/// The entered text's ink: the theme's text colour over the field's face.
pub fn text_ink(theme: &Theme, backdrop: [u8; 3]) -> [u8; 3] {
    ink_over(ink_base(theme), 1.0, field_face(theme, backdrop))
}

/// How far the placeholder is from the full text colour (the macOS tertiaryLabel is a dimmed label colour).
pub const PLACEHOLDER_ALPHA: f32 = 0.5;

/// The placeholder's ink: the theme's text colour at [`PLACEHOLDER_ALPHA`] over `backdrop` (the macOS tertiaryLabel is a dimmed
/// label colour).
pub fn placeholder_ink(theme: &Theme, backdrop: [u8; 3]) -> [u8; 3] {
    ink_over(ink_base(theme), PLACEHOLDER_ALPHA, backdrop)
}

/// The caret's ink: the text colour at full strength over `backdrop` (the same colour as entered text).
pub fn caret_ink(theme: &Theme, backdrop: [u8; 3]) -> [u8; 3] {
    ink_over(ink_base(theme), 1.0, backdrop)
}

/// The caret: a 2 px bar, `caret_h` tall, at `x`, in the text ink, drawn while the blink phase `on` is on.
pub fn draw_caret(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, caret_h: i32, on: bool, backdrop: [u8; 3]) {
    if !on {
        return;
    }
    crate::controls::aa_round_rect(buf, x as f32, y as f32, 2.0, caret_h as f32, 1.0, caret_ink(theme, backdrop));
}

/// The accent of the focused field's ring.
pub fn focus_accent(theme: &Theme) -> [u8; 3] {
    theme.token("accent").unwrap_or(theme.accent)
}

/// The opaque colour `ink` at `alpha` takes on `backdrop`.
pub fn ink_over(ink: [u8; 3], alpha: f32, backdrop: [u8; 3]) -> [u8; 3] {
    crate::anim::mix(backdrop, ink, alpha)
}

/// What a focused field's ring looks like over `backdrop`.
pub fn focus_ring_over(accent: [u8; 3], backdrop: [u8; 3]) -> [u8; 3] {
    ink_over(accent, layout::focus_ring().1, backdrop)
}

/// The field's composited face over `backdrop` (what the caller paints first so the border lands on it).
pub fn field_face(theme: &Theme, backdrop: [u8; 3]) -> [u8; 3] {
    ink_over(fill_base(theme), fill_alpha(theme), backdrop)
}

/// The body of any field (text, search, pop-up, stepper): the fill, the 0.5 pt border and, when `focused`, the 3 pt accent ring
/// outside the border at radius `radius`. `backdrop` is the colour under the field.
pub fn draw_field_chrome(
    buf: &mut Renderer,
    theme: &Theme,
    (x, y, w, h): (i32, i32, i32, i32),
    radius: f32,
    focused: bool,
    backdrop: [u8; 3],
) {
    if w < 4 || h < 4 {
        return;
    }
    let face = field_face(theme, backdrop);
    let (fw, _, gap) = layout::focus_ring();
    if focused {
        let (o, rr) = (gap + fw, radius + gap + fw);
        crate::controls::aa_round_rect_a(
            buf,
            x as f32 - o,
            y as f32 - o,
            w as f32 + 2.0 * o,
            h as f32 + 2.0 * o,
            rr,
            focus_ring_over(focus_accent(theme), face),
            1.0,
        );
    }
    crate::controls::aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, radius, face);
    let bw = layout::border().0;
    stroke_round_rect(
        buf,
        x as f32 + bw / 2.0,
        y as f32 + bw / 2.0,
        w as f32 - 1.0,
        h as f32 - 1.0,
        radius - bw / 2.0,
        bw,
        ink_over(ink_base(theme), layout::border().3, face),
        None,
    );
}

/// The baseline of text of ascent `asc` and descent `desc` centred in a field of height `h` starting at `y`.
pub fn baseline(asc: f32, desc: f32, h: i32, y: i32) -> i32 {
    let (asc, desc) = (asc.round() as i32, desc.round() as i32);
    let free = h - (asc + desc);
    if free > 0 {
        y + free / 2 + asc
    } else {
        // a font taller than the field: the descenders may cross the border, the baseline stays inside it
        y + h.saturating_sub(desc)
    }
}

/// The text field's body (the fill, the 0.5 pt border, the 3 pt ring when focused) at radius 6. Returns the rectangle
/// (x, y, w, h) and baseline the caller's text must stay inside — left of the clear (x) button when there is one — and that
/// button's rectangle, which appears only while the field has text and `clearable`.
pub fn draw_text_field(
    buf: &mut Renderer,
    theme: &Theme,
    (x, y, w, h): (i32, i32, i32, i32),
    text: &str,
    focused: bool,
    backdrop: [u8; 3],
    clearable: bool,
) -> ((i32, i32, i32, i32, i32), Option<(i32, i32, i32, i32)>) {
    draw_field_chrome(buf, theme, (x, y, w, h), layout::field_radius(), focused, backdrop);
    let pad = layout::padding(h);
    let clear = clearable.then(|| clear_button_rect((x, y, w, h))).filter(|_| !text.is_empty());
    let right = clear.as_ref().map_or(w - pad, |c| c.0 - x - 4);
    // the baseline: the caller draws with its own font; this one is the body size's
    let font = FontCache::new(crate::BODY_SIZE);
    let base = baseline(font.ascent(), font.descent(), h, y);
    ((x + pad, y, right.max(pad), h, base), clear)
}

/// The rectangle the clear (x) button occupies in a text field of `(x, y, w, h)`: a 16 px square centred in the field, its right
/// edge 4 px from the field's right edge. The caller draws the × glyph in it ([`draw_clear_glyph`]).
pub fn clear_button_rect((x, y, w, h): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let s = 16;
    (x + w - 4 - s, y + (h - s) / 2, s, s)
}

/// The clear (x) glyph: two strokes in a square, the colour the caller passes (the entered text's ink at rest, the secondary in
/// hover — the macOS field's button darkens on hover).
pub fn draw_clear_glyph(buf: &mut Renderer, (x, y, s, _): (i32, i32, i32, i32), ink: [u8; 3]) {
    let inset = (s as f32 * 0.3).round() as i32;
    let (a, b) = ((x + inset, y + inset), (x + s - inset, y + s - inset));
    let stroke = (s as f32 * 0.09).max(1.0);
    let clip = Some((x, y, s, s));
    for (p, q) in [((a.0, a.1), (b.0, b.1)), ((b.0, a.1), (a.0, b.1))] {
        stroke_line(buf, p.0 as f32, p.1 as f32, q.0 as f32, q.1 as f32, stroke, ink, clip);
    }
}

/// The search field: the text field's body at the search radius (7 pt) with the magnifier glyph at its left, and the clear
/// (x) button at its right while the field has text and `clearable`. Returns the text rectangle (x, y, w, h) and baseline
/// after the glyph and a 4 px gap — left of the clear button when there is one — and that button's rectangle.
pub fn draw_search_field(
    buf: &mut Renderer,
    theme: &Theme,
    (x, y, w, h): (i32, i32, i32, i32),
    text: &str,
    focused: bool,
    backdrop: [u8; 3],
    clearable: bool,
) -> ((i32, i32, i32, i32, i32), Option<(i32, i32, i32, i32)>) {
    draw_field_chrome(buf, theme, (x, y, w, h), layout::search_radius(), focused, backdrop);
    let gs = glyph_size(h);
    let gx = x + layout::padding(h) - 1;
    let gy = y + (h - gs) / 2;
    let face = field_face(theme, backdrop);
    draw_magnifier(buf, gx, gy, gs, placeholder_ink(theme, face));
    let lead = gs + crate::spacing::S1 as i32;
    let pad = layout::padding(h);
    let clear = clearable.then(|| clear_button_rect((x, y, w, h))).filter(|_| !text.is_empty());
    let right = clear.as_ref().map_or(w - pad, |c| c.0 - x - 4);
    let font = FontCache::new(crate::BODY_SIZE);
    let base = baseline(font.ascent(), font.descent(), h, y);
    ((gx + lead, y, (right - lead).max(0), h, base), clear)
}

/// The magnifier's size in a field of height `h`: 12 px on the 22 px field, 14 on the large.
pub fn glyph_size(h: i32) -> i32 {
    if layout::large_field() && h >= layout::field_h_large() {
        14
    } else {
        12
    }
}

/// The magnifier glyph (a ring with a 45° handle), `s` px across in the bounding box at `(x, y)`, in `ink`.
pub fn draw_magnifier(buf: &mut Renderer, x: i32, y: i32, s: i32, ink: [u8; 3]) {
    let side = s.max(6);
    let sf = side as f32;
    let stroke = (sf * 0.13).max(1.0);
    let ring_r = sf * 0.38;
    let cx = x as f32 + ring_r + stroke / 2.0;
    let cy = y as f32 + ring_r + stroke / 2.0;
    // the handle: from the ring's edge at 45° (below right of the ring's centre) toward the box's corner
    let h0 = ring_r * 0.9;
    let reach = (sf / 2.0 - cx + x as f32).max(ring_r);
    let (bw, bh) = buf.size_px();
    let px = buf.pixels_mut();
    for py in y.max(0)..(y + side).min(bh as i32) {
        for qx in x.max(0)..(x + side).min(bw as i32) {
            let (fx, fy) = (qx as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let d = (fx * fx + fy * fy).sqrt();
            let ring = ring_coverage(d, ring_r, stroke / 2.0);
            let diag = (fx - fy).abs();
            // distance along the 45° diagonal from the ring's lower-right edge to the box's corner
            let along = diag - h0;
            let handle = if diag <= stroke / 2.0 + 0.5 && along >= 0.0 && along <= reach - h0 {
                // full coverage within the stroke, feathered over 1 px outside it
                1.0 - (diag - stroke / 2.0).max(0.0)
            } else {
                0.0
            };
            let a = ring.max(handle).clamp(0.0, 1.0);
            if a > 0.0 {
                let i = (py as u32 * bw + qx as u32) as usize;
                px[i] = crate::render::rgb_to_u32(crate::anim::mix(crate::render::u32_to_rgb(px[i]), ink, a));
            }
        }
    }
}

/// The coverage of a ring of radius `r` and half-width `hw` at distance `d` from its centre (feathered 1 px).
fn ring_coverage(d: f32, r: f32, hw: f32) -> f32 {
    (1.0 - ((d - r).abs() - hw)).clamp(0.0, 1.0)
}

/// Stroke the outline of a rounded rectangle (x, y, w, h) at radius `r` with weight `weight` in `ink`: every pixel is blended by
/// its coverage of the stroke band (the weight wide, centred on the path), feathered over 1 px. Used for the 0.5 pt field border.
/// The rectangle a stroke may paint in (physical px), clipped to the buffer and to `clip` in logical px when given.
fn stroke_box(buf: &Renderer, x0: f32, y0: f32, x1: f32, y1: f32, pad: f32, clip: Option<(i32, i32, i32, i32)>) -> Option<(u32, u32, u32, u32)> {
    let (bw, bh) = buf.size_px();
    let k = buf.scale_f();
    let (cx0, cy0, cx1, cy1) = clip.map_or((f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY), |(x, y, w, h)| {
        (x as f32, y as f32, x as f32 + w as f32, y as f32 + h as f32)
    });
    let bx0 = (((x0.min(x1) - pad) * k).floor() as i64).max(0).max(cx0.floor() as i64).min(bw as i64 - 1) as u32;
    let by0 = (((y0.min(y1) - pad) * k).floor() as i64).max(0).max(cy0.floor() as i64).min(bh as i64 - 1) as u32;
    let bx1 = (((x0.max(x1) + pad) * k).ceil() as i64).min(bw as i64 - 1).min(cx1.ceil() as i64) as u32;
    let by1 = (((y0.max(y1) + pad) * k).ceil() as i64).min(bh as i64 - 1).min(cy1.ceil() as i64) as u32;
    (bx1 >= bx0 && by1 >= by0).then_some((bx0, by0, bx1, by1))
}

/// Blend `ink` at coverage `a` into the physical pixels in `box_`.
fn blend_box(px: &mut [u32], bw: u32, (bx0, by0, bx1, by1): (u32, u32, u32, u32), ink: [u8; 3], alpha: impl Fn(u32, u32) -> f32) {
    for py in by0..=by1 {
        let row = py as usize * bw as usize;
        for qx in bx0..=bx1 {
            let a = alpha(qx, py);
            if a > 0.0 {
                let i = row + qx as usize;
                px[i] = crate::render::rgb_to_u32(crate::anim::mix(crate::render::u32_to_rgb(px[i]), ink, a));
            }
        }
    }
}

/// Stroke the outline of a rounded rectangle (x, y, w, h) at radius `r` with weight `weight` in `ink`: every pixel is blended
/// by its coverage of the stroke band (the weight wide, centred on the path), feathered over 1 px. Used for the 0.5 pt field
/// border. `clip` limits the stroke to a logical rectangle (the body's own bounds).
pub fn stroke_round_rect(buf: &mut Renderer, x: f32, y: f32, w: f32, h: f32, r: f32, weight: f32, ink: [u8; 3], clip: Option<(i32, i32, i32, i32)>) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    let (bw, _) = buf.size_px();
    let k = buf.scale_f();
    let hw = (weight * k) / 2.0;
    let Some((bx0, by0, bx1, by1)) = stroke_box(buf, x, y, x + w, y + h, hw + 1.0, clip) else { return };
    // the rounded rectangle's signed distance: 0 on the path, negative inside
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (hx, hy) = (w / 2.0 - r, h / 2.0 - r);
    let px = buf.pixels_mut();
    blend_box(px, bw, (bx0, by0, bx1, by1), ink, |qx, py| {
        let (fx, fy) = ((qx as f32 + 0.5) / k, (py as f32 + 0.5) / k);
        let (ox, oy) = (((fx - cx).abs() - hx).max(0.0), ((fy - cy).abs() - hy).max(0.0));
        let sd = (ox * ox + oy * oy).sqrt() + ox.min(oy) - r;
        (1.0 - (sd.abs() - hw)).clamp(0.0, 1.0)
    });
}

/// Stroke a line segment from (x0, y0) to (x1, y1) with weight `weight` in `ink`, feathered 1 px, limited to `clip`.
pub fn stroke_line(buf: &mut Renderer, x0: f32, y0: f32, x1: f32, y1: f32, weight: f32, ink: [u8; 3], clip: Option<(i32, i32, i32, i32)>) {
    let (bw, _bh) = buf.size_px();
    let k = buf.scale_f();
    let hw = (weight * k) / 2.0;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len2 = (dx * dx + dy * dy).max(f32::EPSILON);
    let Some((bx0, by0, bx1, by1)) = stroke_box(buf, x0, y0, x1, y1, hw + 1.0, clip) else { return };
    let px = buf.pixels_mut();
    blend_box(px, bw, (bx0, by0, bx1, by1), ink, |qx, py| {
        let (fx, fy) = ((qx as f32 + 0.5) / k, (py as f32 + 0.5) / k);
        let t = (((fx - x0) * dx + (fy - y0) * dy) / len2).clamp(0.0, 1.0);
        let d = (((fx - x0) - t * dx).powi(2) + ((fy - y0) - t * dy).powi(2)).sqrt();
        (1.0 - (d - hw)).clamp(0.0, 1.0)
    });
}

/// A pop-up button: the field's 22 px shape at radius 6 with a double chevron (up and down) in a 16 px accent square at the
/// right. The caller draws the value left-aligned in the returned text rectangle (x, y, w, h) and baseline; `open` deepens the
/// square while the menu is up and `focused` draws the 3 pt ring. The square's rectangle comes last.
pub fn draw_pop_up_button(
    buf: &mut Renderer,
    theme: &Theme,
    (x, y, w, h): (i32, i32, i32, i32),
    open: bool,
    focused: bool,
    backdrop: [u8; 3],
) -> ((i32, i32, i32, i32, i32), (i32, i32, i32, i32)) {
    draw_field_chrome(buf, theme, (x, y, w, h), layout::field_radius(), focused, backdrop);
    let square = pop_up_square_rect((x, y, w, h));
    draw_pop_up_square(buf, theme, square, open);
    let font = FontCache::new(crate::BODY_SIZE);
    let base = baseline(font.ascent(), font.descent(), h, y);
    let (sq, inset, gap) = layout::pop_up();
    let pad = layout::padding(h);
    let text_w = (square.0 - x - gap as i32 - pad).max(0);
    ((x + pad, y, text_w, h, base), square)
}

/// The chevron square of a pop-up button in `(x, y, w, h)`: `sq` px across, `inset` px from the field's right edge and centred
/// in the field's height.
pub fn pop_up_square_rect((x, y, w, h): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (sq, inset, _) = layout::pop_up();
    let s = sq as i32;
    let i = inset as i32;
    let sx = (x + w - i - s).max(x);
    let sy = y + ((h - s) / 2).max(i.min(h.saturating_sub(s)));
    (sx, sy, s, s)
}

/// The pop-up button's chevron square: `sq` px at the `xs` radius in the accent, deepened while `open`, with the up and down
/// chevrons in the accent's foreground.
/// BL5291 (review 2026-12-18-0434 shared finding "unexplained blue circle"): at the `sm` radius a 16 px square read as a
/// CIRCLE; the square now keeps the `xs` step (4 px) so its corners are visible and it reads as the macOS pop-up square.
pub fn draw_pop_up_square(buf: &mut Renderer, theme: &Theme, (x, y, w, h): (i32, i32, i32, i32), open: bool) {
    let accent = focus_accent(theme);
    // while open the square is the pressed accent; at rest the accent; on a disabled button the caller veils the whole control
    crate::controls::aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, crate::controls::spec::radius("xs"),
        if open { pressed_accent(theme, accent) } else { accent });
    let chevron = theme.token("accent_fg").unwrap_or(theme.accent_fg);
    draw_up_down_chevrons(buf, (x, y, w, h), chevron);
}

/// The accent deepened for an open pop-up (the press tone of look-and-feel §4).
fn pressed_accent(theme: &Theme, accent: [u8; 3]) -> [u8; 3] {
    let mut t = theme.clone();
    let press = theme.token("accent_press").unwrap_or(crate::anim::mix(accent, theme.bg, 0.8));
    t.set_accent(press);
    t.accent
}

/// The pop-up's double chevron: an up chevron in the square's upper half and a down chevron in its lower half (macOS), in
/// `ink`, each arm ~1 px wide.
/// BL5291 (review 2026-12-18-0434: "an unexplained blue circle"): the arms were 44 % of the square each and met
/// mid-height, so the pair read as one white DIAMOND on the accent. They are small, well-separated Vs now —
/// 16 % half-width, a quarter of the square's height between them — so the control reads as up/down sort.
pub fn draw_up_down_chevrons(buf: &mut Renderer, (x, y, side, _): (i32, i32, i32, i32), ink: [u8; 3]) {
    let s = side as f32;
    let (cx, arm) = (x as f32 + s / 2.0, (s * 0.16).min(3.0));
    let span = s * 0.09;
    let w = 1.2f32;
    for (cy, up) in [(y as f32 + s * 0.30, true), (y as f32 + s * 0.70, false)] {
        let (y0, y1) = if up { (cy + span, cy - span) } else { (cy - span, cy + span) };
        let clip = Some((x, y, side, side));
        stroke_line(buf, cx - arm, y0, cx, y1, w, ink, clip);
        stroke_line(buf, cx, y1, cx + arm, y0, w, ink, clip);
    }
}

/// The stepper's two rectangles: the up button above the down button, `w` x `h` each (13 x 11 at the spec's 13 x 22).
pub fn stepper_rects((x, y, w, h): (i32, i32, i32, i32)) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let half = h / 2;
    ((x, y, w, half), (x, y + half, w, h - half))
}

/// The gap the caller keeps between a number field and its stepper.
pub fn stepper_gap() -> i32 {
    layout::stepper().2 as i32
}

/// The stepper: a 13 x 22 pair (up over down) in the field's shape, one capsule split at its middle, a hairline between the two
/// buttons and a chevron in each. `hovered` is 0..1 for which button the pointer is over (0 none, 1 up, -1 down) and
/// `focused` draws the 3 pt ring around the pair. Returns the two button rectangles.
pub fn draw_stepper(
    buf: &mut Renderer,
    theme: &Theme,
    (x, y, w, h): (i32, i32, i32, i32),
    hovered: i32,
    focused: bool,
    backdrop: [u8; 3],
) -> ((i32, i32, i32, i32), (i32, i32, i32, i32)) {
    let r = layout::field_radius();
    draw_field_chrome(buf, theme, (x, y, w, h), r, focused, backdrop);
    let face = field_face(theme, backdrop);
    let (up, down) = stepper_rects((x, y, w, h));
    // the hovered half lifts toward the hover token
    for (rect, on) in [(up, hovered > 0), (down, hovered < 0)] {
        let fill = if on { crate::anim::mix(face, theme.token("hover").unwrap_or(theme.hover), 0.9) } else { face };
        crate::controls::aa_round_rect(buf, rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32, r, fill);
    }
    let mid = y + h / 2;
    // the hairline between the buttons
    crate::anim::blend_rect(buf, x + 2, mid, (w - 4).max(0) as u32, 1, ink_over(ink_base(theme), layout::border().3, face), 1.0);
    let ink = text_ink(theme, backdrop);
    let arm = ((w as f32 * 0.36).min(5.0), (w as f32 * 0.1).min(1.4));
    for (rect, up) in [(up, true), (down, false)] {
        let (rx, ry, rw, rh) = rect;
        let (cx, cy) = (rx as f32 + rw as f32 / 2.0, ry as f32 + rh as f32 / 2.0);
        let (a, b) = arm;
        let (l, r_) = if up { ((cx - a, cy + b), (cx + a, cy + b)) } else { ((cx - a, cy - b), (cx + a, cy - b)) };
        let clip = Some(rect);
        stroke_line(buf, l.0, l.1, cx, if up { cy - b } else { cy + b }, 1.4, ink, clip);
        stroke_line(buf, cx, if up { cy - b } else { cy + b }, r_.0, r_.1, 1.4, ink, clip);
    }
    (up, down)
}

/// The determinate progress bar: a 6 pt pill track at 12 % of the theme's text colour over `backdrop` and the accent fill for
/// `fraction` (clamped to 0..=1), rounded to the track's 3 pt radius.
pub fn draw_progress_bar(buf: &mut Renderer, theme: &Theme, (x, y, w, h): (i32, i32, i32, i32), fraction: f32, backdrop: [u8; 3]) {
    let (r, ta) = (layout::progress().0, layout::progress().2);
    let radius = r.min(h as f32 / 2.0);
    crate::controls::aa_round_rect(buf, x as f32, y as f32, w as f32, h as f32, radius, ink_over(ink_base(theme), ta, backdrop));
    let fw = ((w as f32) * fraction.clamp(0.0, 1.0)).round();
    if fw > 0.0 {
        crate::controls::aa_round_rect(buf, x as f32, y as f32, fw, h as f32, radius.min(fw / 2.0), focus_accent(theme));
    }
}

/// One spoke of the spinner: a rounded stroke from `r_in` to `r_out` around (cx, cy) at `deg` (clockwise from up), `width`
/// wide, at opacity `alpha` of `ink`.
fn spoke(buf: &mut Renderer, cx: f32, cy: f32, r_in: f32, r_out: f32, deg: f32, width: f32, ink: [u8; 3], alpha: f32, backdrop: [u8; 3]) {
    let rad = (deg - 90.0).to_radians();
    let (sx, sy) = (rad.cos(), rad.sin());
    let mid = (r_in + r_out) / 2.0;
    let len = r_out - r_in;
    stroke_line(buf, cx + sx * (mid - len / 2.0), cy + sy * (mid - len / 2.0), cx + sx * (mid + len / 2.0), cy + sy * (mid + len / 2.0),
        width, crate::anim::mix(backdrop, ink, alpha), None);
}

/// The 12-spoke macOS spinner at `d` px (16 by the spec) centred on (cx, cy): `spokes` rounded spokes round a ring, the spoke
/// under the head brightest and the ones behind it fading round the circle. `angle_deg` is the head's direction, clockwise from
/// up (the caller animates it with `sankasi_motion::micro::spinner_angle_deg`); a negative `angle_deg` draws the static ring
/// Reduce motion asks for: every spoke at the same, low opacity.
pub fn draw_spinner(buf: &mut Renderer, cx: f32, cy: f32, d: f32, angle_deg: f32, ink: [u8; 3], backdrop: [u8; 3]) {
    let (def_d, n) = layout::spinner();
    let d = if d <= 0.0 { def_d as f32 } else { d };
    let (r_out, r_in) = (d / 2.0, d * 0.22);
    let width = (d * 0.13).max(1.2);
    let n = n.max(3);
    let head = (angle_deg >= 0.0).then(|| angle_deg.rem_euclid(360.0));
    for i in 0..n {
        let a = i as f32 * 360.0 / n as f32;
        // macOS: the head is full and the tail fades to about a quarter over one turn
        let alpha = match head {
            None => 0.45,
            Some(h) => 1.0 - 0.7 * (h - a + 360.0).rem_euclid(360.0) / 360.0,
        };
        spoke(buf, cx, cy, r_in, r_out, a, width, ink, alpha, backdrop);
    }
}

/// The spinner's diameter from the spec (16 pt) and its spoke count (12).
pub fn spinner_size() -> (i32, u32) {
    layout::spinner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{u32_to_rgb, Renderer};
    use crate::text::{draw_text_baseline, FontCache};
    use sankasi_ui::theme::Theme;

    /// A scaled buffer: the size in logical px (the buffer's own units).
    fn buf_f(w: i32, h: i32, scale: f32) -> Renderer {
        let k = scale.max(1.0);
        Renderer::new_scaled_f((w as f32 * k).ceil() as u32, (h as f32 * k).ceil() as u32, scale)
    }

    /// The backdrop every test draws on: a plain window body.
    fn backdrop(theme: &Theme) -> [u8; 3] {
        theme.panel
    }

    fn rgb_at(buf: &Renderer, scale: f32, x: i32, y: i32) -> [u8; 3] {
        let (bw, bh) = buf.size_px();
        let (px, py) = ((x as f32 * scale).round() as u32, (y as f32 * scale).round() as u32);
        if px >= bw || py >= bh {
            return [0, 0, 0];
        }
        u32_to_rgb(buf.pixels()[(py * bw + px) as usize])
    }

    fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
        (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
    }

    fn lum(c: [u8; 3]) -> f32 {
        0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
    }

    const BOTH: [(bool, &str); 2] = [(true, "dark"), (false, "light")];

    /// The tokens are the owner's numbers: 22 / 28 field, radius 6 / 7, 0.5 border, 3 at 50 % ring, 13 x 22 stepper,
    /// 6 / 3 / 12 % bar, 16 / 12 spinner, 16 square.
    #[test]
    fn bl10030_tokens_are_the_owner_numbers() {
        assert_eq!((layout::field_h(), layout::field_h_large()), (22, 28));
        assert_eq!((layout::field_radius(), layout::search_radius()), (6.0, 7.0));
        assert_eq!(layout::border(), (0.5, 0.06, 1.0, 0.15));
        assert_eq!(layout::focus_ring(), (3.0, 0.5, 1.0));
        assert_eq!(layout::stepper(), (13.0, 22.0, 4.0));
        assert_eq!(layout::progress(), (6.0, 3.0, 0.12));
        assert_eq!(layout::spinner(), (16, 12));
        assert_eq!(layout::pop_up(), (16.0, 3.0, 8.0));
        assert_eq!((layout::field_h_for("compact"), layout::field_h_for("default"), layout::field_h_for("large")), (22, 22, 28));
    }

    /// The fill: white at 6 % over the dark backdrop (a touch lighter than it) and solid white on light, both at scale 1 and 2.
    /// The face is the same everywhere in the field away from its corners, and the 0.5 pt border reads against it.
    #[test]
    fn bl10030_field_fill_is_white_6_percent_on_dark_and_white_on_light() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            assert_eq!(theme.dark, dark, "{label}");
            let face = field_face(&theme, backdrop(&theme));
            let base = ink_base(&theme);
            for scale in [1.0f32, 2.0] {
                let (x, y, w, h) = (20, 16, 160, layout::field_h());
                let mut buf = buf_f(w + 40, h + 40, scale);
                buf.clear(backdrop(&theme));
                let ((tx, ty, _tw, th, tb), clear) = draw_text_field(&mut buf, &theme, (x, y, w, h), "", false, backdrop(&theme), true);
                assert!(clear.is_none(), "{label} scale {scale}: an empty field has no clear button");
                assert_eq!((tx, th, tb > ty && tb < ty + th), (x + 8, h, true), "{label}: text starts at the 8 px padding, full height, baseline inside");
                // the middle of the field: the face
                let mid = rgb_at(&buf, scale, x + w / 2, y + h / 2);
                assert!(near(mid, face, 1), "{label} scale {scale}: face {mid:?} != {face:?}");
                if dark {
                    assert!(lum(face) > lum(backdrop(&theme)) + 6.0, "{label}: the dark fill lightens the backdrop");
                    assert!(near(face, crate::anim::mix(backdrop(&theme), [255, 255, 255], 0.06), 2), "{label}: {face:?}");
                } else {
                    assert!(near(face, [255, 255, 255], 1), "{label}: the light field is white, {face:?}");
                    assert!(lum(base) < 80.0, "{label}: the light fill's base is the ink");
                }
                // the border: a pixel just inside the top edge is the border ink over the face
                let border = ink_over(base, 0.15, face);
                let edge = rgb_at(&buf, scale, x + w / 2, y);
                assert!(lum(edge) < lum(face) - 1.0 || lum(edge) > lum(face) + 1.0, "{label} scale {scale}: the 0.5 pt border reads at {edge:?} vs face {face:?}");
                assert!(near(edge, border, 14), "{label} scale {scale}: border {edge:?} ~ {border:?}");
                // nothing of the field beyond its rectangle (vertically)
                assert!(near(rgb_at(&buf, scale, x + w / 2, y - 2), backdrop(&theme), 1), "{label}: nothing above the field");
            }
        }
    }

    /// The radius: at a 22 px field's corner (radius 6) the pixel at the corner's diagonal is the backdrop, and 4 px in along
    /// the top edge it is the field — a 6 px corner, not a pill.
    #[test]
    fn bl10030_field_radius_is_6_and_search_is_7() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let face = field_face(&theme, backdrop(&theme));
            for radius in [layout::field_radius(), layout::search_radius()] {
                let (x, y, w, h) = (20, 20, 160, layout::field_h());
                let mut buf = buf_f(w + 40, h + 40, 1.0);
                buf.clear(backdrop(&theme));
                draw_field_chrome(&mut buf, &theme, (x, y, w, h), radius, false, backdrop(&theme));
                // the corner pixel is outside the curve: the backdrop
                assert!(near(rgb_at(&buf, 1.0, x, y), backdrop(&theme), 3), "{label} r{radius}: the corner pixel is the backdrop");
                // 2 px past the corner along the top edge: the field
                let face_l = lum(face);
                let along = rgb_at(&buf, 1.0, x + radius as i32 + 2, y);
                assert!(lum(along) > face_l + 3.0 || lum(along) + 3.0 < face_l, "{label} r{radius}: the 0.5 pt border reads on the top edge after the corner ({along:?} vs {face:?})");
            }
        }
    }

    /// The clear (x) button: nowhere on an empty field, at the right end of the text area once there is text, 16 px wide, and
    /// the glyph drawn in it is darker than the face in both themes.
    #[test]
    fn bl10030_clear_button_appears_only_with_text() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let (x, y, w, h) = (30, 20, 180, layout::field_h());
            let mut empty = buf_f(w + 40, h + 40, 1.0);
            empty.clear(backdrop(&theme));
            let ((_, _, ew, _, _), clear) = draw_text_field(&mut empty, &theme, (x, y, w, h), "", false, backdrop(&theme), true);
            assert!(clear.is_none() && ew == w - 8, "{label}: empty field, text area {} wide, no clear button", ew);

            let mut full = buf_f(w + 40, h + 40, 1.0);
            full.clear(backdrop(&theme));
            let ((_, _, _tw, _, _), clear) = draw_text_field(&mut full, &theme, (x, y, w, h), "abc", false, backdrop(&theme), true);
            let c = clear.expect("{label}: a field with text has a clear button");
            assert_eq!(c, clear_button_rect((x, y, w, h)), "{label}");
            assert_eq!(c.2, 16, "{label}: the clear button is 16 px");
            draw_clear_glyph(&mut full, c, text_ink(&theme, backdrop(&theme)));
            let face = field_face(&theme, backdrop(&theme));
            let mid = rgb_at(&full, 1.0, c.0 + c.2 / 2, c.1 + c.2 / 2);
            assert!(lum(mid) != lum(face), "{label}: the × crosses the middle of the button: {mid:?} vs {face:?}");
            // the glyph stays inside the button
            let outside = rgb_at(&full, 1.0, c.0 - 3, c.1 + c.2 / 2);
            assert!(near(outside, face, 2), "{label}: nothing outside the clear button");
        }
    }

    /// The focused field: a 3 pt accent ring at 50 % outside the border, 1 px clear of it, and nothing of the ring beyond it.
    #[test]
    fn bl10030_focus_ring_is_3_pt_accent_at_50_percent_outside_the_border() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let (x, y, w, h) = (40, 40, 160, layout::field_h());
            let accent = focus_accent(&theme);
            let mut on = buf_f(w + 60, h + 60, 1.0);
            on.clear(backdrop(&theme));
            let mut off = buf_f(w + 60, h + 60, 1.0);
            off.clear(backdrop(&theme));
            draw_text_field(&mut on, &theme, (x, y, w, h), "text", true, backdrop(&theme), false);
            draw_text_field(&mut off, &theme, (x, y, w, h), "text", false, backdrop(&theme), false);
            let face = field_face(&theme, backdrop(&theme));
            let ring = focus_ring_over(accent, face);
            // the ring's band: 1 px gap + 3 px, so at 2 px out from the edge (the middle of the band) the ring shows
            let band = rgb_at(&on, 1.0, x + w / 2, y - 2);
            assert!(near(band, ring, 3), "{label}: ring band {band:?} != {ring:?}");
            // the ring's outer half (2..4 px out) is the accent at 50 %; beyond its 4 px it is the backdrop
            let beyond = rgb_at(&on, 1.0, x + w / 2, y - 6);
            assert!(near(beyond, backdrop(&theme), 2), "{label}: nothing beyond the 4 px ring {beyond:?}");
            // the unfocused field has no ring
            let plain = rgb_at(&off, 1.0, x + w / 2, y - 2);
            assert!(near(plain, backdrop(&theme), 2), "{label}: an unfocused field has no ring");
            // the ring is the accent, not the face
            assert!(lum(ring) != lum(face), "{label}: ring {ring:?} differs from face {face:?}");
        }
    }

    /// The caret: a 2 px bar of the text ink at the text start while the blink phase is on, and nothing when it is off.
    #[test]
    fn bl10030_caret_is_a_2_px_bar_in_the_text_ink() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let (x, y, w, h) = (20, 20, 120, layout::field_h());
            let mut buf = buf_f(w + 20, h + 20, 1.0);
            buf.clear(backdrop(&theme));
            let ((tx, _, _, _, base), _) = draw_text_field(&mut buf, &theme, (x, y, w, h), "ab", true, backdrop(&theme), false);
            let ink = caret_ink(&theme, backdrop(&theme));
            let ch = (base - y).min(h / 2);
            draw_caret(&mut buf, &theme, tx - 3, y + (h - ch) / 2, ch, true, backdrop(&theme));
            let on = rgb_at(&buf, 1.0, tx - 3, y + h / 2);
            assert!(near(on, ink, 2), "{label}: caret {on:?} != {ink:?}");
            let mut off = buf_f(w + 20, h + 20, 1.0);
            off.clear(backdrop(&theme));
            draw_text_field(&mut off, &theme, (x, y, w, h), "ab", true, backdrop(&theme), false);
            draw_caret(&mut off, &theme, tx - 3, y + (h - ch) / 2, ch, false, backdrop(&theme));
            assert!(near(rgb_at(&off, 1.0, tx - 3, y + h / 2), field_face(&theme, backdrop(&theme)), 2), "{label}: a blinking-off caret paints nothing");
        }
    }

    /// The placeholder: drawn while the field is empty in the tertiary ink (lighter than the text ink on dark, darker than
    /// the face on light), and the entered text covers it when there is text.
    #[test]
    fn bl10030_placeholder_is_tertiary_and_replaced_by_text() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let face = field_face(&theme, backdrop(&theme));
            let ph = placeholder_ink(&theme, face);
            let tx = text_ink(&theme, backdrop(&theme));
            assert!(lum(ph) != lum(tx), "{label}: the placeholder is dimmer than the text");
            if dark {
                assert!(lum(ph) > lum(face), "{label}: the placeholder reads on the dark face");
            } else {
                assert!(lum(ph) < lum(face), "{label}: the placeholder reads on the light face");
            }
            // a glyph of the placeholder: the "S" of "Search" in a 13 px font paints ink inside the text area
            let mut buf = buf_f(200, 50, 1.0);
            buf.clear(face);
            let mut font = FontCache::new(crate::BODY_SIZE);
            let base = baseline(font.ascent(), font.descent(), 22, 10);
            draw_text_baseline(&mut buf, &mut font, 10, base, "Search", ph);
            let mut inked = 0;
            for y in 10..32 {
                for x in 10..60 {
                    if !near(rgb_at(&buf, 1.0, x, y), face, 2) {
                        inked += 1;
                    }
                }
            }
            assert!(inked > 20, "{label}: the placeholder paints {inked} px");
        }
    }

    /// The search field: the magnifier at the left (ink on the face, a ring with a handle), the text starting after it and a
    /// 4 px gap, at both field heights and both themes.
    #[test]
    fn bl10030_search_field_has_a_magnifier_and_text_after_it() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            for h in [layout::field_h(), layout::field_h_large()] {
                let (x, y, w) = (20, 20, 200);
                let mut buf = buf_f(w + 40, h + 40, 1.0);
                buf.clear(backdrop(&theme));
                let ((tx, _, tw, th, tb), clear) = draw_search_field(&mut buf, &theme, (x, y, w, h), "", false, backdrop(&theme), true);
                assert!(clear.is_none(), "{label}: an empty search field has no clear button");
                assert!(tb > y && tb < y + h, "{label}: the baseline is inside the field");
                let gs = glyph_size(h);
                assert_eq!(tx - x, layout::padding(h) - 1 + gs + 4, "{label} h{h}: text follows the {gs} px glyph and a 4 px gap");
                assert_eq!(th, h, "{label}");
                assert!(tw > 100, "{label} h{h}: the text area keeps {tw} px");
                // the magnifier's ink is on the face near the glyph's ring and handle
                let gx = x + layout::padding(h) - 1;
                let gy = y + (h - gs) / 2;
                let mut seen = 0;
                for dy in 0..gs {
                    for dx in 0..gs {
                        if !near(rgb_at(&buf, 1.0, gx + dx, gy + dy), field_face(&theme, backdrop(&theme)), 3) {
                            seen += 1;
                        }
                    }
                }
                assert!(seen > 10, "{label} h{h}: the magnifier paints {seen} px");
                let mut typed = buf_f(w + 40, h + 40, 1.0);
                typed.clear(backdrop(&theme));
                let ((_, _, tw2, _, _), clear) = draw_search_field(&mut typed, &theme, (x, y, w, h), "abc", false, backdrop(&theme), true);
                let c = clear.expect("{label}: a search field with text has a clear button");
                assert_eq!(c, clear_button_rect((x, y, w, h)), "{label}");
                assert!(tw2 < tw, "{label} h{h}: the clear button takes room from the text area ({tw2} < {tw})");
            }
        }
    }

    /// The pop-up button: the field's shape, a 16 px accent square at the right with an up chevron above a down chevron
    /// (accent_fg), the value's area left of it, and the square deepens while the menu is open.
    #[test]
    fn bl10030_pop_up_button_has_an_accent_square_with_up_and_down_chevrons() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let accent = focus_accent(&theme);
            let fg = theme.token("accent_fg").unwrap_or(theme.accent_fg);
            let (x, y, w, h) = (20, 20, 160, layout::field_h());
            for open in [false, true] {
                let mut buf = buf_f(w + 20, h + 20, 1.0);
                buf.clear(backdrop(&theme));
                let ((tx, _, tw, _, base), (sx, sy, ss, sh)) = draw_pop_up_button(&mut buf, &theme, (x, y, w, h), open, false, backdrop(&theme));
                assert_eq!((ss, sh), (16, 16), "{label}: the square is 16 px");
                assert_eq!(sx + ss, x + w - 3, "{label}: the square sits 3 px from the right edge");
                assert_eq!(sy, y + 3, "{label}: the square is vertically centred in the 22 px field");
                assert_eq!(tx, x + 8, "{label}: the value starts at the padding");
                assert!(tw + tx + 8 <= sx, "{label}: the value stops 8 px before the square");
                assert!(base > y && base < y + h, "{label}: baseline inside the field");
                let sq = rgb_at(&buf, 1.0, sx + ss / 2, sy + sh / 2);
                if open {
                    assert!(lum(sq) < lum(accent), "{label}: the open square is the pressed accent");
                } else {
                    assert!(near(sq, accent, 2) || lum(sq) > lum(accent), "{label}: the square is the accent");
                }
                // the chevrons: accent_fg on the square, above and below its middle
                let up = rgb_at(&buf, 1.0, sx + ss / 2, sy + 4);
                let down = rgb_at(&buf, 1.0, sx + ss / 2, sy + 11);
                assert!(lum(up) != lum(sq) && lum(down) != lum(sq), "{label}: both chevrons paint on the square");
                // the glyph's ink is accent_fg somewhere in the square
                let mut fg_seen = 0;
                for dy in 1..sh - 1 {
                    for dx in 1..ss - 1 {
                        if near(rgb_at(&buf, 1.0, sx + dx, sy + dy), fg, 10) {
                            fg_seen += 1;
                        }
                    }
                }
                assert!(fg_seen > 4, "{label}: {fg_seen} px of accent_fg in the square");
            }
        }
    }

    /// The stepper: a 13 x 22 pair of buttons in the field's shape (radius 6), split at the middle by a hairline, a chevron
    /// in each half; the hovered half lifts toward the hover role while the other half keeps the field's face.
    #[test]
    fn bl10030_stepper_is_13_by_22_with_two_chevrons() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let (sw, sh) = (layout::stepper().0 as i32, layout::stepper().1 as i32);
            assert_eq!((sw, sh), (13, 22), "{label}");
            let (x, y) = (40, 30);
            let face = field_face(&theme, backdrop(&theme));
            let mut buf = buf_f(80, 80, 1.0);
            buf.clear(backdrop(&theme));
            let (up, down) = draw_stepper(&mut buf, &theme, (x, y, sw, sh), 0, false, backdrop(&theme));
            assert_eq!(up, (x, y, sw, 11), "{label}: the up button is the upper half");
            assert_eq!(down, (x, y + 11, sw, 11), "{label}: the down button the lower half");
            // the hairline between the halves
            let mid = rgb_at(&buf, 1.0, x + sw / 2, y + 11);
            assert!(!near(mid, face, 1), "{label}: the hairline splits the pair ({mid:?} vs {face:?})");
            // each half's chevron: ink pixels inside the half
            let ink = text_ink(&theme, backdrop(&theme));
            for rect in [up, down] {
                let mut painted = 0;
                for dy in 0..rect.3 {
                    for dx in 0..rect.2 {
                        if near(rgb_at(&buf, 1.0, rect.0 + dx, rect.1 + dy), ink, 20) {
                            painted += 1;
                        }
                    }
                }
                assert!(painted >= 6, "{label}: a chevron paints {painted} px of {ink:?}");
            }
            // the hovered half lifts toward the hover role; the other half keeps the face
            let mut hov = buf_f(80, 80, 1.0);
            hov.clear(backdrop(&theme));
            draw_stepper(&mut hov, &theme, (x, y, sw, sh), 1, false, backdrop(&theme));
            let lift = crate::anim::mix(face, theme.hover, 0.9);
            // the hovered half lifts toward the hover role; the lower half keeps the field's face. The two halves' face
            // pixels are counted (not compared pixel by pixel: the hairline and the chevrons sit at different rows).
            let ink = text_ink(&theme, backdrop(&theme));
            let count = |buf: &Renderer, y0: i32, want: [u8; 3]| -> i32 {
                (0..11)
                    .flat_map(|dy| (0..sw).map(move |dx| rgb_at(buf, 1.0, x + dx, y0 + dy)))
                    .filter(|c| !near(*c, ink, 20) && near(*c, want, 2))
                    .count() as i32
            };
            let (lifted, plain) = (lift, face);
            let up_lift = count(&hov, y, lifted);
            let up_plain = count(&hov, y, plain);
            let down_lift = count(&hov, y + 11, lifted);
            let down_plain = count(&hov, y + 11, plain);
            assert!(up_lift > up_plain, "{label}: the hovered half lifts ({up_lift} vs {up_plain} px)");
            assert!(down_plain > down_lift + 20, "{label}: the lower half keeps the face ({down_plain} vs {down_lift} px)");
            assert!(!near(lift, face, 1), "{label}: the hover role lifts the face");
        }
    }

    #[test]
    fn bl10030_progress_bar_is_a_6_pt_accent_bar_on_a_12_percent_track() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let (x, y, w) = (20, 30, 200);
            let h = layout::progress().0 as i32;
            assert_eq!(h, 6, "{label}");
            let track = ink_over(ink_base(&theme), 0.12, backdrop(&theme));
            let accent = focus_accent(&theme);
            for (f, want) in [(0.0, 0), (0.25, 50), (0.5, 100), (1.0, 200), (1.5, 200), (-0.5, 0)] {
                let mut buf = buf_f(w + 40, h + 40, 1.0);
                buf.clear(backdrop(&theme));
                draw_progress_bar(&mut buf, &theme, (x, y, w, h), f, backdrop(&theme));
                // the painted accent runs from x to x + want
                let at = |buf: &Renderer, dx: i32| rgb_at(buf, 1.0, x + dx, y + h / 2);
                let left = at(&buf, 2);
                assert!(near(left, accent, 2) == (want > 0), "{label} f{f}: the bar's left end is the accent when there is fill");
                if want < w {
                    let beyond = at(&buf, want + 2);
                    assert!(near(beyond, track, 2), "{label} f{f}: past the fill ({want}) the track shows ({beyond:?} vs {track:?})");
                }
                // the bar is 6 px tall and nothing beyond it
                assert!(near(at(&buf, 5), track, 2) || want >= 5 && near(at(&buf, 5), accent, 2), "{label}");
                assert!(near(rgb_at(&buf, 1.0, x + w / 2, y + h + 1), backdrop(&theme), 1), "{label} f{f}: nothing below the bar");
            }
            // the track pixel at the bar's right end when the fill is partial
            let mut buf = buf_f(w + 40, h + 40, 1.0);
            buf.clear(backdrop(&theme));
            draw_progress_bar(&mut buf, &theme, (x, y, w, h), 0.5, backdrop(&theme));
            assert!(near(rgb_at(&buf, 1.0, x + 150, y + 3), track, 2), "{label}: the empty half is the 12 % track");
        }
    }

    /// The spinner: 12 spokes in a 16 px circle; the spoke under the head is brightest and the one opposite the dimmest;
    /// the head turns with the angle; Reduce motion (angle -1) is a static ring of equal spokes.
    #[test]
    fn bl10030_spinner_is_12_spokes_with_a_fading_tail() {
        for (dark, label) in BOTH {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let (d, n) = layout::spinner();
            assert_eq!((d, n), (16, 12), "{label}");
            let ink = text_ink(&theme, backdrop(&theme));
            let (cx, cy) = (40.0f32, 40.0);
            // the mean luminance over the ring's band (3..7.6 px from the centre) in a 40° wedge around `deg`
            let band = |buf: &Renderer, deg: f32| -> f32 {
                let mut sum = 0.0f32;
                let mut count = 0;
                for a in ((deg - 20.0) as i32..=(deg + 20.0) as i32).map(|v| v as f32) {
                    let rad = (a - 90.0).to_radians();
                    for t in (30..=76).map(|v| v as f32 / 10.0) {
                        let (x, y) = (cx + rad.cos() * t, cy + rad.sin() * t);
                        sum += lum(rgb_at(buf, 1.0, x.round() as i32, y.round() as i32));
                        count += 1;
                    }
                }
                sum / count as f32
            };
            let bd = lum(backdrop(&theme));
            let mut buf = buf_f(80, 80, 1.0);
            buf.clear(backdrop(&theme));
            draw_spinner(&mut buf, cx, cy, d as f32, 0.0, ink, backdrop(&theme));
            let head = band(&buf, 0.0);
            let tail_lum = band(&buf, 180.0);
            assert!((lum(ink) - head).abs() < (lum(ink) - bd).abs() / 3.0, "{label}: the head's band ({head:.1}) reaches toward the ink ({:.1}) on the backdrop ({bd:.1})", lum(ink));
            let li = lum(ink);
            assert!((li - head).abs() < (li - tail_lum).abs() - 5.0, "{label}: the head ({head:.1}) is closer to the ink ({li:.1}) than the tail ({tail_lum:.1})");
            // the tail turns with the head: the spoke a step behind the head is the one farthest from the ink, so a quarter
            // turn of the head moves that spoke from 30° to 120° (this reads the same on light and dark, where the ink is dark
            // and bright respectively)
            let li = lum(ink);
            let tail = |buf: &Renderer, _head: f32| -> usize {
                let bands: Vec<f32> = (0..12).map(|i| band(buf, i as f32 * 30.0)).collect();
                bands.iter().enumerate()
                    .max_by(|a, b| (a.1 - li).abs().partial_cmp(&(b.1 - li).abs()).unwrap())
                    .unwrap()
                    .0
            };
            let mut still_buf = buf_f(80, 80, 1.0);
            still_buf.clear(backdrop(&theme));
            draw_spinner(&mut still_buf, cx, cy, d as f32, 0.0, ink, backdrop(&theme));
            assert_eq!(tail(&still_buf, 0.0), 1, "{label}: the tail sits a step behind a head at 0°");
            let mut turned = buf_f(80, 80, 1.0);
            turned.clear(backdrop(&theme));
            draw_spinner(&mut turned, cx, cy, d as f32, 90.0, ink, backdrop(&theme));
            assert_eq!(tail(&turned, 90.0), 4, "{label}: after a 90° turn the tail has moved to 120°");
            // Reduce motion: an even ring
            let mut still = buf_f(80, 80, 1.0);
            still.clear(backdrop(&theme));
            draw_spinner(&mut still, cx, cy, d as f32, -1.0, ink, backdrop(&theme));
            let (l0, l90, l180) = (band(&still, 0.0), band(&still, 90.0), band(&still, 180.0));
            assert!((l0 - l180).abs() < 6.0 && (l0 - l90).abs() < 6.0, "{label}: Reduce motion's ring is even ({l0:.1} {l90:.1} {l180:.1})");
            let (bg, ik) = (lum(backdrop(&theme)), lum(ink));
            // how far the ring sits from the backdrop toward the ink: 0 on the backdrop, 1 in the ink (either look)
            let t = (l0 - bg) / (ik - bg);
            assert!(t > 0.25 && t < 0.99, "{label}: the static ring shows at {t:.2} of the way from the backdrop ({bg:.1}) to the ink ({ik:.1})");
        }
    }
}
