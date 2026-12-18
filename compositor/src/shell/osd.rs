//! On-screen displays drawn by the compositor itself: the level display (volume, brightness), the HUD pill and the workspace
//! pill. Values come from design/tokens.json (`material.hud`, e3 shadow) and the motion registry (`overlay.level` fade, see
//! `state::osd_opacity`).
//!
//! BL9946: the level display is a 256 x 48 logical px capsule where the HUD pill is, centred 64 px above the bottom of the
//! output: [icon 20] [16 segments]. Every edge is anti-aliased with a signed-distance coverage, so it is crisp at any scale.

use super::{blend_px, draw_aa_text, hex3, inter_font_weight};
use crate::state::CompositorState;
use sankasi_toolkit::speaker::{self, Speaker};

/// Logical px: the level capsule's size, its inner padding, icon box, the gap after it and its segments.
pub const PILL_W: u32 = 256;
pub const PILL_H: u32 = HUD_H;
const PAD: u32 = 16;
const ICON: u32 = 20;
const GAP: u32 = 12;
pub const SEGMENTS: u32 = 16;
const SEG_W: u32 = 9;
const SEG_GAP: u32 = 3;
const SEG_H: u32 = 8;
/// Logical px: the workspace text pill's height and its offset below the output's top.
pub const TEXT_PILL_H: u32 = 44;
pub const PILL_TOP: u32 = 56;
/// The body of every on-screen display (owner, 15 Dec 2026: no glass on menus, popovers and displays, solid Light or Dark): neutral
/// and opaque, the menus' greys, with a 1 px neutral line inside its edge.
pub const BODY_DARK: [u8; 3] = [0x2A, 0x2A, 0x2C];
pub const BODY_LIGHT: [u8; 3] = [0xF6, 0xF6, 0xF6];

/// The body under the theme's text colour: the dark one under light text, so the text always reads.
pub fn body(state: &CompositorState) -> [u8; 3] {
    let ink = hex3(&state.active_theme.colours.on_surface);
    if ink.iter().map(|v| *v as u32).sum::<u32>() > 384 { BODY_DARK } else { BODY_LIGHT }
}

/// Fill the display's solid body at `r` (device px, corner radius `rad`); `alpha` is its fade.
#[allow(clippy::too_many_arguments)]
fn draw_body(px: &mut [u8], w: u32, h: u32, scale: f32, state: &CompositorState, r: (f32, f32, f32, f32), rad: f32, alpha: f32) {
    let fill = body(state);
    fill_rr(px, w, h, r, rad, fill, alpha);
    stroke_rr(px, w, h, r, rad, scale, if fill == BODY_DARK { [255; 3] } else { [0; 3] }, alpha * 0x14 as f32 / 255.0);
}

/// Which glyph leads the pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    /// BL9917: the system's one speaker, as in the bar.
    Speaker(Speaker),
    Sun,
    Keyboard,
}

/// The level capsule's rectangle in device px (x, y, w, h) on an output of `w` x `h` device px.
pub fn pill_rect(w: u32, h: u32, scale: u32) -> (u32, u32, u32, u32) {
    hud_rect(w, h, scale, PILL_W)
}

/// Rect (x, y, w, h) of segment `i` of a capsule at `(px, py)`, device px.
pub fn segment_rect(px: u32, py: u32, i: u32, scale: u32) -> (u32, u32, u32, u32) {
    (px + (PAD + ICON + GAP + i * (SEG_W + SEG_GAP)) * scale, py + (PILL_H - SEG_H) * scale / 2, SEG_W * scale, SEG_H * scale)
}

/// Coverage 0..1 of a rounded rectangle at pixel centre (`x`, `y`): signed distance, one pixel wide edge.
pub(crate) fn rr_cov(x: f32, y: f32, rx: f32, ry: f32, rw: f32, rh: f32, rad: f32) -> f32 {
    let rad = rad.min(rw / 2.0).min(rh / 2.0);
    let (cx, cy) = (rx + rw / 2.0, ry + rh / 2.0);
    let (qx, qy) = ((x - cx).abs() - (rw / 2.0 - rad), (y - cy).abs() - (rh / 2.0 - rad));
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad;
    (0.5 - d).clamp(0.0, 1.0)
}

pub(crate) fn fill_rr(px: &mut [u8], w: u32, h: u32, r: (f32, f32, f32, f32), rad: f32, c: [u8; 3], alpha: f32) {
    let (x0, y0) = ((r.0 - 1.0).floor().max(0.0) as u32, (r.1 - 1.0).floor().max(0.0) as u32);
    let (x1, y1) = (((r.0 + r.2 + 1.0).ceil() as u32).min(w), ((r.1 + r.3 + 1.0).ceil() as u32).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let cov = rr_cov(x as f32 + 0.5, y as f32 + 0.5, r.0, r.1, r.2, r.3, rad) * alpha;
            if cov > 0.003 {
                blend_px(px, ((y * w + x) * 4) as usize, c, cov);
            }
        }
    }
}

/// A `thick` px ring just inside the rounded rectangle `r`: outer coverage minus the inner one, so a translucent colour does
/// not stack where the two meet.
pub(crate) fn stroke_rr(px: &mut [u8], w: u32, h: u32, r: (f32, f32, f32, f32), rad: f32, thick: f32, c: [u8; 3], alpha: f32) {
    let (x0, y0) = ((r.0 - 1.0).floor().max(0.0) as u32, (r.1 - 1.0).floor().max(0.0) as u32);
    let (x1, y1) = (((r.0 + r.2 + 1.0).ceil() as u32).min(w), ((r.1 + r.3 + 1.0).ceil() as u32).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let outer = rr_cov(fx, fy, r.0, r.1, r.2, r.3, rad);
            let inner = rr_cov(fx, fy, r.0 + thick, r.1 + thick, r.2 - 2.0 * thick, r.3 - 2.0 * thick, (rad - thick).max(0.0));
            let cov = (outer - inner).max(0.0) * alpha;
            if cov > 0.003 {
                blend_px(px, ((y * w + x) * 4) as usize, c, cov);
            }
        }
    }
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((px - a.0 - t * dx).powi(2) + (py - a.1 - t * dy).powi(2)).sqrt()
}

/// Is the 20 x 20 icon grid point (`u`, `v`) inside the sun?
fn sun_hit(u: f32, v: f32) -> bool {
    let (dx, dy) = (u - 10.0, v - 10.0);
    let r = (dx * dx + dy * dy).sqrt();
    if r <= 3.6 {
        return true;
    }
    if !(5.8..=8.4).contains(&r) {
        return false;
    }
    // eight rays, 1.5 wide
    (0..8).any(|k| {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        seg_dist(u, v, (10.0 + 5.8 * a.cos(), 10.0 + 5.8 * a.sin()), (10.0 + 8.4 * a.cos(), 10.0 + 8.4 * a.sin())) <= 0.75
    })
}

/// The speaker across the 20 px icon box, centred in it.
fn draw_speaker(px: &mut [u8], w: u32, h: u32, scale: u32, x: u32, y: u32, s: Speaker, c: [u8; 3], alpha: f32) {
    let tall = ICON as f32 / speaker::width(1.0);
    let Some(art) = speaker::render(s, tall, c, scale as f32) else { return };
    let top = y + (ICON * scale).saturating_sub(art.height()) / 2;
    for ay in 0..art.height() {
        for ax in 0..art.width() {
            let a = art.pixel(ax, ay).map_or(0, |p| p.alpha());
            if a > 0 && x + ax < w && top + ay < h {
                blend_px(px, (((top + ay) * w + x + ax) * 4) as usize, c, alpha * a as f32 / 255.0);
            }
        }
    }
}

/// Draw the glyph in its 20 x 20 box at device (`x`, `y`), 4 x 4 supersampled.
fn draw_glyph(px: &mut [u8], w: u32, h: u32, scale: u32, x: u32, y: u32, g: Glyph, c: [u8; 3], alpha: f32) {
    match g {
        Glyph::Speaker(s) => return draw_speaker(px, w, h, scale, x, y, s, c, alpha),
        Glyph::Keyboard => {
            let half = (ICON * scale) as f32 / 2.0;
            return draw_vector_icon(px, w, h, "keyboard", x as f32 + half, y as f32 + half, 18.0 * scale as f32, c, alpha);
        }
        Glyph::Sun => {}
    }
    let s = (ICON * scale) as f32;
    let k = 4;
    for iy in 0..ICON * scale {
        for ix in 0..ICON * scale {
            let mut n = 0;
            for sy in 0..k {
                for sx in 0..k {
                    let u = (ix as f32 + (sx as f32 + 0.5) / k as f32) * 20.0 / s;
                    let v = (iy as f32 + (sy as f32 + 0.5) / k as f32) * 20.0 / s;
                    if sun_hit(u, v) {
                        n += 1;
                    }
                }
            }
            if n > 0 && x + ix < w && y + iy < h {
                blend_px(px, (((y + iy) * w + x + ix) * 4) as usize, c, alpha * n as f32 / (k * k) as f32);
            }
        }
    }
}

/// Paint the pill shell (shadow, solid body) at `r`; returns the foreground colour.
fn draw_pill_shell(px: &mut [u8], w: u32, h: u32, scale: u32, r: (u32, u32, u32, u32), state: &CompositorState, alpha: f32) -> [u8; 3] {
    draw_card_shell(px, w, h, scale, r, state, alpha, r.3 as f32 / 2.0)
}

/// The shell with its own corner radius (a pill is half its height).
#[allow(clippy::too_many_arguments)]
fn draw_card_shell(px: &mut [u8], w: u32, h: u32, scale: u32, r: (u32, u32, u32, u32), state: &CompositorState, alpha: f32, rad: f32) -> [u8; 3] {
    let theme = &state.active_theme.colours;
    let fg = hex3(&theme.on_surface);
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(px,w,h,crate::windows::motion::FRect {
            x:r.0 as f64,y:r.1 as f64,w:r.2 as f64,h:r.3 as f64,
        },rad as f64,3,state.windows_dark,scale.max(1) as f64,super::SsdLook::for_state(state).shadow_tint,alpha as f64);
    }
    let rect = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
    draw_body(px, w, h, scale.max(1) as f32, state, rect, rad, alpha);
    fg
}

/// The level capsule on a frame: its glyph and 16 segments filled to `fraction` (the last one in part). `alpha` is the overlay.level
/// fade (0..1).
#[allow(clippy::too_many_arguments)]
pub fn draw_level_pill(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, glyph: Glyph, fraction: f32, alpha: f32) {
    let r = pill_rect(w, h, scale);
    if alpha > 0.0 && r.0 + r.2 <= w && r.1 + r.3 <= h {
        draw_level_at(px, w, h, scale, state, r, glyph, fraction, alpha, true);
    }
}

/// [`draw_level_pill`] at `r`; `backdrop` as for [`draw_hud_core`].
#[allow(clippy::too_many_arguments)]
fn draw_level_at(px: &mut [u8], w: u32, h: u32, s: u32, state: &CompositorState, r: (u32, u32, u32, u32), glyph: Glyph, fraction: f32, alpha: f32, backdrop: bool) {
    let theme = &state.active_theme.colours;
    let fg = hex3(&theme.on_surface);
    let rad = r.3 as f32 / 2.0;
    if backdrop && !state.display_modes.reduced_transparency {
        super::elevation::draw_for(px, w, h, crate::windows::motion::FRect { x: r.0 as f64, y: r.1 as f64, w: r.2 as f64, h: r.3 as f64 }, rad as f64, 3, state.windows_dark, s as f64, super::SsdLook::for_state(state).shadow_tint, alpha as f64);
    }
    draw_body(px, w, h, s as f32, state, (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32), rad, alpha);
    draw_glyph(px, w, h, s, r.0 + PAD * s, r.1 + (PILL_H - ICON) * s / 2, glyph, fg, alpha);
    // BL10032: macOS Tahoe uses one continuous volume bar, not segmented
    // blocks (and therefore never shows a half-block at the end).
    let x = (r.0 + (PAD + ICON + GAP) * s) as f32;
    let y = (r.1 + (PILL_H - SEG_H) * s / 2) as f32;
    let sw = (SEGMENTS * SEG_W + (SEGMENTS - 1) * SEG_GAP) as f32 * s as f32;
    let sh = SEG_H as f32 * s as f32;
    fill_rr(px, w, h, (x, y, sw, sh), 2.0 * s as f32, fg, alpha * 0.22);
    fill_rr(px, w, h, (x, y, sw * fraction.clamp(0.0, 1.0), sh), 2.0 * s as f32, fg, alpha);
}

/// A text pill (workspace switch): the same shell, centred text.
pub fn draw_text_pill(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, text: &str, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let size = 15.0 * scale as f32;
    let font = inter_font_weight(500.0);
    let tw = text_width(&font, text, size);
    let (pw, ph) = (tw + 2 * 20 * scale, TEXT_PILL_H * scale);
    if w < pw || h < ph + PILL_TOP * scale {
        return;
    }
    let r = ((w - pw) / 2, PILL_TOP * scale, pw, ph);
    let fg = draw_pill_shell(px, w, h, scale, r, state, alpha);
    draw_aa_text(px, w, h, r.0 + 20 * scale, r.1 + (ph.saturating_sub(size as u32)) / 2 - scale / 2, text, [fg[0], fg[1], fg[2], (255.0 * alpha).round() as u8], &font, size);
}

/// SC5: the identify overlay: a big number on a glass card in the middle of the screen, with the monitor's name under it.
pub fn draw_identify(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, number: &str, name: &str) {
    let s = scale.max(1);
    let (cw, ch) = (260 * s, 230 * s);
    if w < cw || h < ch {
        return;
    }
    let (cx, cy) = ((w - cw) / 2, (h - ch) / 2);
    let fg = draw_card_shell(px, w, h, s, (cx, cy, cw, ch), state, 1.0, 28.0 * s as f32);
    let big = inter_font_weight(600.0);
    let size = 150.0 * s as f32;
    let nw = text_width(&big, number, size);
    draw_aa_text(px, w, h, cx + cw.saturating_sub(nw) / 2, cy + 14 * s, number, [fg[0], fg[1], fg[2], 255], &big, size);
    let small = inter_font_weight(500.0);
    let nsize = 15.0 * s as f32;
    let tw = text_width(&small, name, nsize);
    draw_aa_text(px, w, h, cx + cw.saturating_sub(tw) / 2, cy + ch - 38 * s, name, [fg[0], fg[1], fg[2], 200], &small, nsize);
}

// ---- BL1843 / BL1859: the HUD pill (docs/design/shell-micro-visuals.md section 2.1) ------------------------------------

/// Logical px: pill height, distance of its bottom edge from the output's bottom edge, inner padding, icon slot, icon, gap.
pub const HUD_H: u32 = 48;
pub const HUD_BOTTOM: u32 = 64;
const HUD_PAD: u32 = 12;
const HUD_SLOT: u32 = 20;
const HUD_ICON: u32 = 16;
const HUD_GAP: u32 = 8;
pub const HUD_LAYOUT_MIN_W: u32 = 120;
pub const HUD_LAYOUT_MAX_W: u32 = 280;
pub const HUD_LOCK_MIN_W: u32 = 140;

/// The pill's rectangle in device px (x, y, w, h) at rest for a pill `width` logical px wide on an output `w` x `h`.
pub fn hud_rect(w: u32, h: u32, scale: u32, width: u32) -> (u32, u32, u32, u32) {
    let (pw, ph) = (width * scale, HUD_H * scale);
    (w.saturating_sub(pw) / 2, h.saturating_sub((HUD_BOTTOM + HUD_H) * scale), pw, ph)
}

/// `text_muted` of the theme the desktop wears (design/tokens.json), else the primary text mixed toward the surface.
fn hud_muted(state: &CompositorState, primary: [u8; 3], surface: [u8; 3]) -> [u8; 3] {
    let t = sankasi_ui::theme::tokens();
    let name = sankasi_ui::theme::platform_default_theme(state.windows_dark);
    match t["theme"][name.as_str()]["base"]["text_muted"].as_str() {
        Some(hex) => hex3(hex),
        None => std::array::from_fn(|i| ((primary[i] as u16 * 6 + surface[i] as u16 * 4) / 10) as u8),
    }
}

/// `text` cut with an ellipsis so it is at most `max` device px wide.
fn hud_fit(font: &ab_glyph::FontRef<'_>, text: &str, size: f32, max: u32) -> String {
    if text_width(font, text, size) <= max {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() && text_width(font, &format!("{out}\u{2026}"), size) > max {
        out.pop();
    }
    format!("{out}\u{2026}")
}

/// A stroke icon of design/icons.json fitted to `size` device px, centred at (`cx`, `cy`), in `c` at `alpha`.
pub(crate) fn draw_vector_icon(px: &mut [u8], w: u32, h: u32, name: &str, cx: f32, cy: f32, size: f32, c: [u8; 3], alpha: f32) {
    use tiny_skia::{FillRule, Paint, Pixmap, Transform};
    let Some(gid) = sankasi_ui::fx::icon_index(name) else { return };
    let Some((l, t, r, b)) = sankasi_ui::fx::icon_bounds(name) else { return };
    let ink = (r - l).max(b - t).max(1.0);
    // 1.5 px stroke at the 16 px optical size, in the icon's own 24 unit grid
    let unit = size / ink;
    let Some(outline) = sankasi_ui::fx::icon_glyph(gid, 1.5 * (size / 16.0) / unit) else { return };
    let bounds = outline.bounds();
    let k = size / bounds.width().max(bounds.height());
    let side = size.ceil() as u32 + 4;
    let Some(mut pm) = Pixmap::new(side, side) else { return };
    let (mid, base) = (side as f32 / 2.0, side as f32 / 2.0);
    let gx = mid - (bounds.left() + bounds.width() / 2.0) * k;
    let gy = base + (bounds.top() + bounds.height() / 2.0) * k;
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    pm.fill_path(&outline, &paint, FillRule::Winding, Transform::from_row(k, 0.0, 0.0, -k, gx, gy), None);
    let (ox, oy) = ((cx - mid).round() as i32, (cy - base).round() as i32);
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let cov = pm.pixel(x as u32, y as u32).map_or(0.0, |p| p.alpha() as f32 / 255.0);
            let (dx, dy) = (ox + x, oy + y);
            if cov > 0.003 && dx >= 0 && dy >= 0 && (dx as u32) < w && (dy as u32) < h {
                blend_px(px, ((dy as u32 * w + dx as u32) * 4) as usize, c, cov * alpha);
            }
        }
    }
}

/// The HUD pill while `state.hud_osd` is up: a leading icon and one or two coloured text parts on a pill of the HUD material.
pub fn draw_hud(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    let Some(osd) = state.hud_osd.as_ref() else { return };
    let Some((alpha, k)) = osd.look(crate::windows::motion::reduced(state)) else { return };
    draw_hud_at(px, w, h, scale, state, alpha, k);
}

/// [`draw_hud`] at a given opacity and enter scale (the clock is `HudOsd::look`'s; tests give both).
pub fn draw_hud_at(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, alpha: f32, k: f32) {
    draw_hud_core(px, w, h, scale, state, alpha, k, true);
}

/// BL2351: the HUD pill alone for the GPU: a premultiplied image of the pill (body, icon and text) with its place in the frame and its
/// opacity; the shadow is left to the GPU. None while no HUD is up.
pub fn hud_image(state: &CompositorState, w: u32, h: u32, scale: u32) -> Option<(crate::state::Rect, Vec<u8>, u32, u32, f32)> {
    let osd = state.hud_osd.as_ref()?;
    let (alpha, k) = osd.look(crate::windows::motion::reduced(state))?;
    // draw_hud_core's pixel writes keep the frame opaque, so the pill is drawn on black and on white and its coverage read from the two
    let mut on_black = vec![0u8; (w * h * 4) as usize];
    for p in on_black.chunks_exact_mut(4) {
        p[3] = 255;
    }
    let mut on_white = vec![255u8; (w * h * 4) as usize];
    let (x, y, pw, ph) = draw_hud_core(&mut on_black, w, h, scale, state, alpha, k, false)?;
    draw_hud_core(&mut on_white, w, h, scale, state, alpha, k, false)?;
    let m = 0i32;
    let r = crate::state::Rect { x: (x.floor() as i32 - m).max(0), y: (y.floor() as i32 - m).max(0), width: 0, height: 0 };
    let x1 = ((x + pw).ceil() as i32 + m).min(w as i32);
    let y1 = ((y + ph).ceil() as i32 + m).min(h as i32);
    let r = crate::state::Rect { width: (x1 - r.x).max(0) as u32, height: (y1 - r.y).max(0) as u32, ..r };
    if r.width == 0 || r.height == 0 {
        return None;
    }
    Some((r, unmatte(&on_black, &on_white, w, r), r.width, r.height, alpha))
}

/// The premultiplied picture in `r` of something drawn on a black and on a white frame `w` wide.
fn unmatte(on_black: &[u8], on_white: &[u8], w: u32, r: crate::state::Rect) -> Vec<u8> {
    let mut out = Vec::with_capacity((r.width * r.height * 4) as usize);
    for row in r.y..r.y + r.height as i32 {
        let i = ((row as u32 * w + r.x as u32) * 4) as usize;
        for col in 0..r.width as usize {
            let (b, wt) = (&on_black[i + col * 4..i + col * 4 + 3], &on_white[i + col * 4..i + col * 4 + 3]);
            // over black: c a; over white: c a + 255 (1 - a); so a = 1 - (white - black) / 255, and the premultiplied colour is the black one
            let a = (0..3).map(|c| 255 - (wt[c] as i32 - b[c] as i32).clamp(0, 255)).max().unwrap_or(0) as u8;
            out.extend_from_slice(&[b[0].min(a), b[1].min(a), b[2].min(a), a]);
        }
    }
    out
}

/// BL9946: what the level display shows now: its glyph, how full it is (0..1) and its opacity. None while none is up.
pub fn level_look(state: &CompositorState) -> Option<(Glyph, f32, f32)> {
    let reduced = crate::windows::motion::reduced(state);
    let (glyph, percent, at, shown) = if let Some(o) = state.volume_osd.as_ref().filter(|o| o.text().is_some()) {
        (Glyph::Speaker(Speaker::of(o.volume, o.muted)), if o.muted { 0 } else { o.volume }, o.at, crate::state::VolumeOsd::SHOWN_MS)
    } else {
        let o = state.brightness_osd.as_ref()?;
        (if o.keyboard { Glyph::Keyboard } else { Glyph::Sun }, o.brightness, o.at, crate::state::BrightnessOsd::SHOWN_MS)
    };
    let alpha = crate::state::osd_opacity(at.elapsed().as_millis(), shown, reduced);
    (alpha > 0.0).then_some((glyph, percent.min(100) as f32 / 100.0, alpha))
}

/// BL9946: the level display alone for the GPU, as [`hud_image`] is for the HUD pill, and its opacity (for its shadow). The GPU's
/// layers never carried it: on a machine that draws with the GPU no volume or brightness key showed anything.
pub fn level_image(state: &CompositorState, w: u32, h: u32, scale: u32) -> Option<(crate::state::Rect, Vec<u8>, u32, u32, f32)> {
    let (glyph, fraction, alpha) = level_look(state)?;
    let s = scale.max(1);
    let (x, y, pw, ph) = pill_rect(w, h, s);
    if pw > w || ph > h {
        return None;
    }
    let on = |v: u8| {
        let mut px = [v, v, v, 255].repeat((pw * ph) as usize);
        draw_level_at(&mut px, pw, ph, s, state, (0, 0, pw, ph), glyph, fraction, alpha, false);
        px
    };
    let img = unmatte(&on(0), &on(255), pw, crate::state::Rect { x: 0, y: 0, width: pw, height: ph });
    Some((crate::state::Rect { x: x as i32, y: y as i32, width: pw, height: ph }, img, pw, ph, alpha))
}

/// Where the HUD pill or the media toast, and the level display, can paint now with their shadows (an empty rectangle while one is
/// down): their places in the GPU's damage, which must cover them when they come, change and go.
pub fn damage_rects(state: &CompositorState, w: u32, h: u32, scale: u32) -> [crate::state::Rect; 2] {
    let s = scale.max(1);
    let reach = super::shadow_reach(super::elevation_layers_for(3, state.windows_dark), s);
    let grown = |(x, y, rw, rh): (u32, u32, u32, u32)| crate::state::Rect { x: x as i32 - reach, y: y as i32 - reach, width: rw + 2 * reach as u32, height: rh + 2 * reach as u32 };
    let none = crate::state::Rect { x: 0, y: 0, width: 0, height: 0 };
    let hud = state.hud_osd.as_ref().and_then(|o| o.look(crate::windows::motion::reduced(state))).map_or(none, |_| {
        // the widest pill and the toast above its place, so no text is measured here
        let (x, _, rw, _) = hud_rect(w, h, s, HUD_LAYOUT_MAX_W + 120);
        let top = h.saturating_sub((TOAST_BOTTOM + TOAST_H) * s);
        grown((x, top, rw, h.saturating_sub(HUD_BOTTOM * s).saturating_sub(top)))
    });
    [hud, level_look(state).map_or(none, |_| grown(pill_rect(w, h, s)))]
}

/// The pill's drawing: `backdrop` true draws on a frame (its shadow and frosted backdrop first), false draws the pill alone into a
/// transparent image. Returns the pill's rectangle (x, y, width, height), None when nothing is drawn.
#[allow(clippy::too_many_arguments)]
fn draw_hud_core(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, alpha: f32, k: f32, backdrop: bool) -> Option<(f32, f32, f32, f32)> {
    use crate::state::HudKind;
    let Some(osd) = state.hud_osd.as_ref() else { return None };
    // BL3456: suppress media OSD toast on lock screen to avoid information leakage.
    if let HudKind::Track(t) = &osd.kind {
        if matches!(state.session_lock_state, crate::state::SessionLockState::Locked | crate::state::SessionLockState::Locking) {
            return None;
        }
        return draw_track_toast(px, w, h, scale, state, alpha, k, backdrop, t);
    }
    let s = scale.max(1);
    let theme = &state.active_theme.colours;
    let (primary, accent, surface) = (hex3(&theme.on_surface), hex3(&theme.accent), hex3(&theme.surface));
    let muted = hud_muted(state, primary, surface);
    let font = inter_font_weight(600.0);
    let size = 13.0 * s as f32;
    let (icon, parts, min_w, max_w): (&str, Vec<(String, [u8; 3])>, u32, u32) = match &osd.kind {
        HudKind::Layout(name) => ("globe", vec![(name.clone(), primary)], HUD_LAYOUT_MIN_W, HUD_LAYOUT_MAX_W),
        // BL4899: a plain message (a workspace layout saved or restored), the globe pill's shape
        HudKind::Message(m) => ("globe", vec![(m.clone(), primary)], HUD_LAYOUT_MIN_W, HUD_LAYOUT_MAX_W),
        HudKind::Lock { key, on } => {
            (
                "lock",
                vec![(format!("{} ", key.name()), primary), (if *on { "On" } else { "Off" }.to_string(), if *on { accent } else { muted })],
                HUD_LOCK_MIN_W,
                HUD_LAYOUT_MAX_W + 120,
            )
        }
        // BL9785: the airplane hotkey
        HudKind::Airplane(on) => (
            "airplane",
            vec![("Airplane Mode ".to_string(), primary), (if *on { "On" } else { "Off" }.to_string(), if *on { accent } else { muted })],
            HUD_LOCK_MIN_W,
            HUD_LAYOUT_MAX_W + 120,
        ),
        // BL9946: the microphone key
        HudKind::Microphone(on) => (
            if *on { "mic" } else { "mic-off" },
            vec![("Microphone ".to_string(), primary), (if *on { "On" } else { "Off" }.to_string(), if *on { accent } else { muted })],
            HUD_LOCK_MIN_W,
            HUD_LAYOUT_MAX_W + 120,
        ),
        // drawn above by draw_track_toast
        HudKind::Track(_) => return None,
    };
    // the text may take what is left of the maximum width after the paddings, icon slot and gap
    let room = (max_w - 2 * HUD_PAD - HUD_SLOT - HUD_GAP) * s;
    let mut parts = parts;
    if let [(only, _)] = parts.as_mut_slice() {
        *only = hud_fit(&font, only, size, room);
    }
    let text_w: u32 = parts.iter().map(|(t, _)| text_width(&font, t, size)).sum();
    let width = (HUD_PAD + HUD_SLOT + HUD_GAP + HUD_PAD + text_w.div_ceil(s)).clamp(min_w, max_w);
    let (rx, ry, rw, rh) = hud_rect(w, h, s, width);
    if rw > w || rh > h {
        return None;
    }
    // the enter scales the pill about its centre
    let (cx, cy) = (rx as f32 + rw as f32 / 2.0, ry as f32 + rh as f32 / 2.0);
    let (sw, sh) = (rw as f32 * k, rh as f32 * k);
    let rect = (cx - sw / 2.0, cy - sh / 2.0, sw, sh);
    if backdrop && !state.display_modes.reduced_transparency {
        super::elevation::draw_for(px, w, h, crate::windows::motion::FRect { x: rect.0 as f64, y: rect.1 as f64, w: rect.2 as f64, h: rect.3 as f64 }, (sh / 2.0) as f64, 3, state.windows_dark, s as f64, super::SsdLook::for_state(state).shadow_tint, alpha as f64);
    }
    draw_body(px, w, h, s as f32 * k, state, rect, sh / 2.0, alpha);
    // content, from the pill's left edge
    let ksz = s as f32 * k;
    let left = rect.0 + HUD_PAD as f32 * ksz;
    draw_vector_icon(px, w, h, icon, left + HUD_SLOT as f32 * ksz / 2.0, cy, HUD_ICON as f32 * ksz, primary, alpha);
    let fsize = size * k;
    let mut pen = left + (HUD_SLOT + HUD_GAP) as f32 * ksz;
    let ty = (cy - fsize / 2.0).max(0.0) as u32;
    for (text, colour) in &parts {
        draw_aa_text(px, w, h, pen.round() as u32, ty.saturating_sub(s / 2), text, [colour[0], colour[1], colour[2], (255.0 * alpha).round() as u8], &font, fsize);
        pen += text_width(&font, text, fsize) as f32;
    }
    Some(rect)
}

/// BL2974 (docs/design/music.md 10), logical px: the media-key toast is 12 px padding, a 64 px cover, 12 px gap and the text; 88 px tall,
/// its bottom edge 120 px above the output's, radius `lg` 14 (cover `sm` 6).
pub const TOAST_PAD: u32 = 12;
pub const TOAST_COVER: u32 = 64;
pub const TOAST_H: u32 = TOAST_COVER + 2 * TOAST_PAD;
pub const TOAST_BOTTOM: u32 = 120;
pub const TOAST_MIN_W: u32 = 220;
pub const TOAST_MAX_TEXT_W: u32 = 280;

/// The toast's rectangle in device px (x, y, w, h) at rest for a toast `width` logical px wide on an output `w` x `h`.
pub fn toast_rect(w: u32, h: u32, scale: u32, width: u32) -> (u32, u32, u32, u32) {
    let (tw, th) = (width * scale, TOAST_H * scale);
    (w.saturating_sub(tw) / 2, h.saturating_sub((TOAST_BOTTOM + TOAST_H) * scale), tw, th)
}

/// A decoded cover in a rounded square at `rect` (device px), nearest-neighbour from its own size.
fn blit_cover(px: &mut [u8], w: u32, h: u32, rect: (f32, f32, f32, f32), rad: f32, cover: &crate::state::CoverPixels, alpha: f32) {
    let side = cover.side.max(1);
    let (x0, y0) = ((rect.0 - 1.0).floor().max(0.0) as u32, (rect.1 - 1.0).floor().max(0.0) as u32);
    let (x1, y1) = (((rect.0 + rect.2 + 1.0).ceil() as u32).min(w), ((rect.1 + rect.3 + 1.0).ceil() as u32).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let cov = rr_cov(x as f32 + 0.5, y as f32 + 0.5, rect.0, rect.1, rect.2, rect.3, rad) * alpha;
            if cov <= 0.003 {
                continue;
            }
            let u = ((x as f32 + 0.5 - rect.0) / rect.2).clamp(0.0, 0.9999);
            let v = ((y as f32 + 0.5 - rect.1) / rect.3).clamp(0.0, 0.9999);
            let i = (((v * side as f32) as u32 * side + (u * side as f32) as u32) * 4) as usize;
            if let Some(p) = cover.rgba.get(i..i + 3) {
                blend_px(px, ((y * w + x) * 4) as usize, [p[0], p[1], p[2]], cov);
            }
        }
    }
}

/// The media-key toast: the solid body in a 14 px rounded rectangle, the cover at the left, the
/// title (headline 13) and the artist (caption 12, secondary) at its right. Same contract as [`draw_hud_core`].
#[allow(clippy::too_many_arguments)]
fn draw_track_toast(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, alpha: f32, k: f32, backdrop: bool, t: &crate::state::TrackToast) -> Option<(f32, f32, f32, f32)> {
    let s = scale.max(1);
    let theme = &state.active_theme.colours;
    let (primary, surface) = (hex3(&theme.on_surface), hex3(&theme.surface));
    let secondary: [u8; 3] = std::array::from_fn(|i| ((primary[i] as u16 * 3 + surface[i] as u16) / 4) as u8);
    let muted = hud_muted(state, primary, surface);
    let head = inter_font_weight(600.0);
    let cap = inter_font_weight(400.0);
    let (hsize, csize) = (13.0 * s as f32, 12.0 * s as f32);
    let room = TOAST_MAX_TEXT_W * s;
    let title = hud_fit(&head, &t.title, hsize, room);
    let artist = hud_fit(&cap, &t.artist, csize, room);
    let text_w = text_width(&head, &title, hsize).max(text_width(&cap, &artist, csize)).div_ceil(s);
    let width = (TOAST_PAD + TOAST_COVER + TOAST_PAD + text_w + TOAST_PAD).max(TOAST_MIN_W);
    let (rx, ry, rw, rh) = toast_rect(w, h, s, width);
    if rw > w || rh > h {
        return None;
    }
    let (cx, cy) = (rx as f32 + rw as f32 / 2.0, ry as f32 + rh as f32 / 2.0);
    let (sw, sh) = (rw as f32 * k, rh as f32 * k);
    let rect = (cx - sw / 2.0, cy - sh / 2.0, sw, sh);
    let radius = 14.0 * s as f32 * k;
    if backdrop && !state.display_modes.reduced_transparency {
        super::elevation::draw_for(px, w, h, crate::windows::motion::FRect { x: rect.0 as f64, y: rect.1 as f64, w: rect.2 as f64, h: rect.3 as f64 }, radius as f64, 3, state.windows_dark, s as f64, super::SsdLook::for_state(state).shadow_tint, alpha as f64);
    }
    draw_body(px, w, h, s as f32 * k, state, rect, radius, alpha);
    let ksz = s as f32 * k;
    let cover = (rect.0 + TOAST_PAD as f32 * ksz, rect.1 + TOAST_PAD as f32 * ksz, TOAST_COVER as f32 * ksz, TOAST_COVER as f32 * ksz);
    match &t.cover {
        Some(c) => blit_cover(px, w, h, cover, 6.0 * ksz, c, alpha),
        None => fill_rr(px, w, h, cover, 6.0 * ksz, muted, alpha * 0.25),
    }
    let tx = (cover.0 + cover.2 + TOAST_PAD as f32 * ksz).round() as u32;
    // the title line (20) and the artist line (16) as one block, centred up and down
    let top = cy - 18.0 * ksz;
    let a8 = (255.0 * alpha).round() as u8;
    draw_aa_text(px, w, h, tx, top.max(0.0) as u32, &title, [primary[0], primary[1], primary[2], a8], &head, hsize * k);
    draw_aa_text(px, w, h, tx, (top + 20.0 * ksz).max(0.0) as u32, &artist, [secondary[0], secondary[1], secondary[2], a8], &cap, csize * k);
    Some(rect)
}

fn text_width(font: &ab_glyph::FontRef<'_>, text: &str, size: f32) -> u32 {
    use ab_glyph::{Font, ScaleFont};
    let scaled = font.as_scaled(ab_glyph::PxScale::from(size));
    text.chars().map(|c| scaled.h_advance(scaled.glyph_id(c))).sum::<f32>().ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{BrightnessOsd, OutputConfig, VolumeOsd};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }
    fn pix(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [p[i], p[i + 1], p[i + 2]]
    }
    fn vol(v: u8, muted: bool, scale: u32) -> (Vec<u8>, u32, u32) {
        let (w, h) = (1920 * scale, 1080 * scale);
        let mut s = state();
        s.volume_osd = Some(VolumeOsd { at: std::time::Instant::now() - std::time::Duration::from_millis(500), volume: v, muted, drawn: false });
        let mut p = vec![255u8; (w * h * 4) as usize];
        super::super::draw_level_osd(&mut p, w, h, scale, &s);
        (p, w, h)
    }
    // The full e3 ambient stack reaches rounded corners and above the pill.
    // Compare those pixels to raw design data, rather than assuming no shadow.
    fn reference_shadow_pixel(w:u32,h:u32,scale:u32,x:u32,y:u32)->[u8;3] {
        let t=sankasi_ui::theme::tokens();
        let layers=Box::leak(t["elevation"]["levels"]["3"].as_array().unwrap().iter().map(|l|
            (l["y_dark"].as_f64().or(l["y"].as_f64()).unwrap(),l["blur_dark"].as_f64().or(l["blur"].as_f64()).unwrap(),l["a"].as_f64().unwrap())).collect::<Vec<_>>().into_boxed_slice());
        let (rx,ry,rw,rh)=pill_rect(w,h,scale);let k=scale as f64;
        let mut expected=vec![255;(w*h*4) as usize];
        crate::windows::motion::draw_shadow(&mut expected,w,h,crate::windows::motion::FRect {
            x:rx as f64/k,y:ry as f64/k,w:rw as f64/k,h:rh as f64/k,
        },crate::windows::motion::ShadowStyle{layers,radius:rh as f64/(2.0*k)},
            super::super::SsdLook::for_state(&state()).shadow_tint,scale,1.0);
        pix(&expected,w,x,y)
    }
    fn lum(c: [u8; 3]) -> i32 {
        c[0] as i32 + c[1] as i32 + c[2] as i32
    }

    #[test]
    fn the_capsule_is_centred_above_the_bottom_with_round_ends_and_a_clear_corner() {
        let (p, w, h) = vol(50, false, 1);
        let (x, y, pw, ph) = pill_rect(w, h, 1);
        assert_eq!((pw, ph, h - y - ph), (256, 48, 64), "where the HUD pill is");
        assert_eq!(x * 2 + pw, w, "centred");
        // the square corner of the box is untouched (rounded ends), the middle of the left end is the body
        assert_eq!(pix(&p,w,x,y),reference_shadow_pixel(w,h,1,x,y),"rounded corner contains only canonical shadow, not panel fill");
        assert!(lum(pix(&p, w, x + 3, y + ph / 2)) < 500, "left end is the body");
        assert!(lum(pix(&p, w, x + pw / 2, y + 3)) < 500, "top edge inside is the body");
    }

    #[test]
    fn the_shadow_matches_e3_depth_and_bounded_ambient_support() {
        let (p, w, h) = vol(50, false, 1);
        let (x, y, pw, ph) = pill_rect(w, h, 1);
        let cx = x + pw / 2;
        assert!(lum(pix(&p, w, cx, y + ph + 3)) < 765, "soft shadow under the pill");
        assert_eq!(pix(&p,w,cx,y-8),reference_shadow_pixel(w,h,1,cx,y-8),"exact ambient e3 above the pill");
        assert!(lum(pix(&p,w,cx,y-8))>lum(pix(&p,w,cx,y+ph+3)),"shadow is weighted downwards");
        assert_eq!(pix(&p,w,x-128,y),[255,255,255],"no halo beyond token support");
    }

    /// How much of each segment is lit, at the middle row.
    fn lit(p: &[u8], w: u32, h: u32, scale: u32) -> Vec<u32> {
        let fg = hex3(&state().active_theme.colours.on_surface);
        let (px0, py0, ..) = pill_rect(w, h, scale);
        (0..SEGMENTS).map(|i| segment_rect(px0, py0, i, scale)).map(|(x, y, sw, sh)| (x..x + sw).filter(|xx| pix(p, w, *xx, y + sh / 2) == fg).count() as u32 / scale).collect()
    }

    #[test]
    fn bl9946_sixteen_segments_follow_the_level() {
        for scale in [1u32, 2] {
            for (v, full, part) in [(0u8, 0usize, 0u32), (25, 4, 0), (50, 8, 0), (55, 8, 7), (100, 16, 0)] {
                let (p, w, h) = vol(v, false, scale);
                let lit = lit(&p, w, h, scale);
                assert!(lit[..full].iter().all(|n| *n >= SEG_W - 1), "volume {v} at {scale}x: {lit:?}");
                if full < 16 {
                    assert!(lit[full].abs_diff(part) <= 1, "volume {v} at {scale}x: the part segment {lit:?}");
                    assert!(lit[full + 1..].iter().all(|n| *n == 0), "volume {v} at {scale}x: {lit:?}");
                    // an unlit segment is still there
                    let (px0, py0, ..) = pill_rect(w, h, scale);
                    let (x, y, sw, sh) = segment_rect(px0, py0, 15, scale);
                    assert!(lum(pix(&p, w, x + sw / 2, y + sh / 2)) > lum(pix(&p, w, x + sw / 2, y - 6 * scale)) + 40, "unlit segment visible at {v}");
                }
            }
        }
        // the last segment ends a padding short of the capsule's round end
        let (x, _, sw, _) = segment_rect(0, 0, SEGMENTS - 1, 1);
        assert_eq!(PILL_W - x - sw, 19);
    }

    #[test]
    fn the_body_is_solid_and_neutral_whatever_is_behind_it() {
        // a saturated blue desktop must not show through (the owner: no glass on the displays)
        for (ink, want) in [("#F4F6F9", BODY_DARK), ("#1D1D1F", BODY_LIGHT)] {
            let mut s = state();
            s.active_theme.colours.on_surface = ink.into();
            s.volume_osd = Some(VolumeOsd { at: std::time::Instant::now() - std::time::Duration::from_millis(500), volume: 50, muted: false, drawn: false });
            let mut p = [20u8, 60, 220, 255].repeat(1920 * 1080);
            super::super::draw_level_osd(&mut p, 1920, 1080, 1, &s);
            let (x, y, pw, _) = pill_rect(1920, 1080, 1);
            assert_eq!(pix(&p, 1920, x + pw / 2, y + 8), want, "under {ink} text");
        }
    }

    #[test]
    fn mute_empties_the_bar_and_changes_the_icon() {
        let (a, w, h) = vol(60, false, 1);
        let (b, ..) = vol(60, true, 1);
        let (x, y, ..) = pill_rect(w, h, 1);
        let icon = |p: &[u8]| (0..20u32).flat_map(|dy| (0..20u32).map(move |dx| (dx, dy))).map(|(dx, dy)| pix(p, w, x + 16 + dx, y + 14 + dy)).collect::<Vec<_>>();
        assert_ne!(icon(&a), icon(&b), "the muted speaker is a different picture");
        assert_eq!(lit(&b, w, h, 1), [0; 16], "muted: no fill");
    }

    #[test]
    fn the_icon_has_ink_and_louder_means_more_waves() {
        let ink = |g: Glyph| {
            let mut p = vec![0u8; 20 * 20 * 4];
            draw_glyph(&mut p, 20, 20, 1, 0, 0, g, [255, 255, 255], 1.0);
            p.chunks(4).filter(|c| c[0] > 0).count()
        };
        let s: Vec<usize> = [0, 30, 60, 80].iter().map(|v| ink(Glyph::Speaker(Speaker::of(*v, false)))).collect();
        assert!(s[0] > 20 && s.windows(2).all(|p| p[0] < p[1]), "{s:?}");
        assert!(ink(Glyph::Sun) > 40);
        assert!(ink(Glyph::Keyboard) > 40);
    }

    /// BL9917: the display shows the bar's speaker, whole, at every level, its body in the same place. SANKASI_BL9917_OSD=<file.png> keeps
    /// the five pills (2x) for a look.
    #[test]
    fn bl9917_the_speaker_is_the_bars_at_every_level() {
        let (white, black) = ([255u8; 3], vec![0u8; 40 * 40 * 4]);
        for scale in [1u32, 2] {
            let side = ICON * scale;
            let draw = |s: Speaker| {
                let mut p = black[..(side * side * 4) as usize].to_vec();
                draw_glyph(&mut p, side, side, scale, 0, 0, Glyph::Speaker(s), white, 1.0);
                p.chunks(4).map(|c| c[0]).collect::<Vec<u8>>()
            };
            let body = draw(Speaker::Waves(0));
            for s in [Speaker::Muted, Speaker::Waves(0), Speaker::Waves(1), Speaker::Waves(2), Speaker::Waves(3)] {
                let art = speaker::render(s, ICON as f32 / speaker::width(1.0), white, scale as f32).unwrap();
                let (got, want) = (draw(s), art.pixels().iter().map(|p| p.alpha() as u32).sum::<u32>());
                let got_sum: u32 = got.iter().map(|v| *v as u32).sum();
                assert!(got_sum.abs_diff(want) <= want / 50, "{s:?} at {scale}x is drawn whole: {got_sum} of {want}");
                if s != Speaker::Muted {
                    let left = |p: &[u8]| (0..side).flat_map(|y| (0..7 * scale).map(move |x| (x, y))).map(|(x, y)| p[(y * side + x) as usize]).collect::<Vec<u8>>();
                    assert_eq!(left(&got), left(&body), "{s:?} at {scale}x");
                }
            }
        }
        let Ok(path) = std::env::var("SANKASI_BL9917_OSD") else { return };
        let mut sheet = tiny_skia::Pixmap::new(520, 5 * 110).unwrap();
        for (i, (v, m)) in [(60u8, true), (0, false), (20, false), (45, false), (90, false)].into_iter().enumerate() {
            let (p, w, h) = vol(v, m, 2);
            let (x, y, ..) = pill_rect(w, h, 2);
            for dy in 0..110u32 {
                for dx in 0..520u32 {
                    let c = pix(&p, w, x - 4 + dx, y - 7 + dy);
                    sheet.pixels_mut()[((i as u32 * 110 + dy) * 520 + dx) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(c[0], c[1], c[2], 255).unwrap();
                }
            }
        }
        sheet.save_png(path).unwrap();
    }

    #[test]
    fn at_scale_two_the_pill_has_the_same_proportions() {
        let (p2, w2, h2) = vol(50, false, 2);
        let (x2, y2, pw2, ph2) = pill_rect(w2, h2, 2);
        assert_eq!((pw2, ph2), (512, 96));
        assert_eq!(pix(&p2,w2,x2,y2),reference_shadow_pixel(w2,h2,2,x2,y2));
    }

    #[test]
    fn brightness_uses_the_same_pill_and_place_as_volume() {
        let (w, h) = (1920u32, 1080u32);
        let mut s = state();
        s.brightness_osd = Some(BrightnessOsd { at: std::time::Instant::now() - std::time::Duration::from_millis(500), brightness: 40, keyboard: false, drawn: false });
        let mut p = vec![255u8; (w * h * 4) as usize];
        super::super::draw_level_osd(&mut p, w, h, 1, &s);
        let (x, y, pw, ph) = pill_rect(w, h, 1);
        assert!(lum(pix(&p, w, x + 3, y + ph / 2)) < 500);
        assert_eq!(pix(&p,w,x+pw+20,y+ph/2),reference_shadow_pixel(w,h,1,x+pw+20,y+ph/2));
    }

    #[test]
    fn the_workspace_pill_wraps_its_text_in_the_same_glass() {
        let (w, h) = (1920u32, 1080u32);
        let s = state();
        let mut p = vec![255u8; (w * h * 4) as usize];
        draw_text_pill(&mut p, w, h, 1, &s, "Workspace 2 of 4", 1.0);
        assert_eq!(pix(&p, w, 0, 56), [255, 255, 255]);
        let mid = pix(&p, w, w / 2 - 60, 56 + 4);
        assert!(lum(mid) < 500, "glass left of the text: {mid:?}");
    }

    #[test]
    fn a_half_faded_pill_is_fainter() {
        let draw = |a: f32| {
            let (w, h) = (1920u32, 1080u32);
            let mut p = vec![255u8; (w * h * 4) as usize];
            draw_level_pill(&mut p, w, h, 1, &state(), Glyph::Sun, 0.5, a);
            let (x, y, _, ph) = pill_rect(w, h, 1);
            lum(pix(&p, w, x + 3, y + ph / 2))
        };
        assert!(draw(1.0) < draw(0.5) && draw(0.5) < draw(0.1));
        assert_eq!(draw(0.0), 765);
    }
}

#[cfg(test)]
#[path = "bl1843_hud_tests.rs"]
mod bl1843_hud_tests;

#[cfg(test)]
#[path = "bl2974_tests.rs"]
mod bl2974_tests;

#[cfg(test)]
mod bl3456_tests {
    use super::*;
    use crate::state::{CompositorState, HudKind, HudOsd, TrackToast, SessionLockState};

    fn new_state_with_track_toast(lock: SessionLockState) -> CompositorState {
        let mut state = CompositorState::new_test();
        state.session_lock_state = lock;
        state.hud_osd = Some(HudOsd {
            kind: HudKind::Track(TrackToast {
                title: "Test Song".into(),
                artist: "Test Artist".into(),
                cover: None,
            }),
            at: std::time::Instant::now(),
            drawn: false,
        });
        state
    }

    #[test]
    fn bl3456_media_toast_suppressed_when_locked() {
        let state = new_state_with_track_toast(SessionLockState::Locked);
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let result = draw_hud_core(&mut px, w, h, 1, &state, 1.0, 1.0, false);
        assert!(
            result.is_none(),
            "BL3456: media OSD toast must be suppressed when session is locked"
        );
    }

    #[test]
    fn bl3456_media_toast_suppressed_when_locking() {
        let state = new_state_with_track_toast(SessionLockState::Locking);
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let result = draw_hud_core(&mut px, w, h, 1, &state, 1.0, 1.0, false);
        assert!(
            result.is_none(),
            "BL3456: media OSD toast must be suppressed when session is locking"
        );
    }

    #[test]
    fn bl3456_media_toast_visible_when_unlocked() {
        let state = new_state_with_track_toast(SessionLockState::Unlocked);
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let result = draw_hud_core(&mut px, w, h, 1, &state, 1.0, 1.0, false);
        assert!(
            result.is_some(),
            "BL3456: media OSD toast must be visible when session is unlocked"
        );
    }

    #[test]
    fn bl3456_non_track_osd_not_affected_by_lock() {
        let mut state = CompositorState::new_test();
        state.session_lock_state = SessionLockState::Locked;
        state.hud_osd = Some(HudOsd {
            kind: HudKind::Layout("US".into()),
            at: std::time::Instant::now(),
            drawn: false,
        });
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let result = draw_hud_core(&mut px, w, h, 1, &state, 1.0, 1.0, false);
        assert!(
            result.is_some(),
            "BL3456: non-track OSD (layout) must still render when locked"
        );
    }
}
