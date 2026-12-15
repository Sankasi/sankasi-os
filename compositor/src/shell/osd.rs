//! On-screen displays drawn by the compositor itself (volume, brightness, workspace): one glass pill, one placement, one
//! timing. Values come from design/tokens.json (radius pill, tint alpha 0.88 of the chrome glass, e3 shadow) and the motion
//! registry (`overlay.level` fade, see `state::osd_opacity`).
//!
//! The pill is 240 x 44 logical px, centred 56 px below the top of the output: [icon 20] [level bar] [label]. The icon is
//! a vector glyph (speaker with waves, sun), the bar is a 6 px pill track with an accent fill, the label is the
//! percentage. Every edge is anti-aliased with a signed-distance coverage, so it is crisp at any output scale.

use super::{blend_px, draw_aa_text, hex3, inter_font_weight};
use crate::state::CompositorState;
use sankasi_toolkit::speaker::{self, Speaker};

/// Logical px: pill size, offset below the output top, inner padding, icon box, gap, label width, bar height.
pub const PILL_W: u32 = 240;
pub const PILL_H: u32 = 44;
pub const PILL_TOP: u32 = 56;
const PAD: u32 = 16;
const ICON: u32 = 20;
const GAP: u32 = 12;
const LABEL_W: u32 = 40;
const BAR_H: u32 = 6;
/// BL2256: Glass tint alpha of the HUD material (depth-text-glass.md §4.1): the pill lets ~22 % of the desktop through.
pub const TINT_ALPHA: f32 = 0.78;

/// Which glyph leads the pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    /// BL9917: the system's one speaker, as in the bar.
    Speaker(Speaker),
    Sun,
}

/// The pill rectangle in device px (x, y, w, h) for an output of `w` device px.
pub fn pill_rect(w: u32, scale: u32) -> (u32, u32, u32, u32) {
    let (pw, ph) = (PILL_W * scale, PILL_H * scale);
    (w.saturating_sub(pw) / 2, PILL_TOP * scale, pw, ph)
}

/// Rect (x, y, w, h) of the level track inside a pill at `(px, py)`, device px.
pub fn track_rect(px: u32, py: u32, scale: u32) -> (u32, u32, u32, u32) {
    let x = px + (PAD + ICON + GAP) * scale;
    let w = (PILL_W - 2 * PAD - ICON - 2 * GAP - LABEL_W) * scale;
    (x, py + (PILL_H - BAR_H) * scale / 2, w, BAR_H * scale)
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
    if let Glyph::Speaker(s) = g {
        return draw_speaker(px, w, h, scale, x, y, s, c, alpha);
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

/// Paint the glass pill shell (shadow, tint, 1 px border) at `r`; returns the foreground colour.
fn draw_pill_shell(px: &mut [u8], w: u32, h: u32, scale: u32, r: (u32, u32, u32, u32), state: &CompositorState, alpha: f32) -> [u8; 3] {
    draw_card_shell(px, w, h, scale, r, state, alpha, r.3 as f32 / 2.0)
}

/// The glass shell with its own corner radius (a pill is half its height).
#[allow(clippy::too_many_arguments)]
fn draw_card_shell(px: &mut [u8], w: u32, h: u32, scale: u32, r: (u32, u32, u32, u32), state: &CompositorState, alpha: f32, rad: f32) -> [u8; 3] {
    let theme = &state.active_theme.colours;
    let (bg, edge, fg) = (hex3(&theme.surface), hex3(&theme.outline), hex3(&theme.on_surface));
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(px,w,h,crate::windows::motion::FRect {
            x:r.0 as f64,y:r.1 as f64,w:r.2 as f64,h:r.3 as f64,
        },rad as f64,3,state.windows_dark,scale.max(1) as f64,super::SsdLook::for_state(state).shadow_tint,alpha as f64);
    }
    let rect = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
    // BL2232: the pill is its capsule fill and the e3 shadow, no inner edge line (depth-text-glass.md section 3.1: material.hud has none)
    let _ = edge;
    fill_rr(px, w, h, rect, rad, bg, alpha * TINT_ALPHA);
    fg
}

/// A level pill: glyph, bar filled to `fraction`, label at the right. `alpha` is the overlay.level fade (0..1).
#[allow(clippy::too_many_arguments)]
pub fn draw_level_pill(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, glyph: Glyph, fraction: f32, label: &str, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let r = pill_rect(w, scale);
    if r.0 + r.2 > w || r.1 + r.3 > h {
        return;
    }
    let fg = draw_pill_shell(px, w, h, scale, r, state, alpha);
    let accent = hex3(&state.active_theme.colours.accent);
    let s = scale;
    draw_glyph(px, w, h, s, r.0 + PAD * s, r.1 + (PILL_H - ICON) * s / 2, glyph, fg, alpha);
    let (tx, ty, tw, th) = track_rect(r.0, r.1, s);
    let (tf, rad) = ((tx as f32, ty as f32, tw as f32, th as f32), th as f32 / 2.0);
    fill_rr(px, w, h, tf, rad, fg, alpha * 0.22);
    let fill_w = (tw as f32 * fraction.clamp(0.0, 1.0)).round();
    if fill_w >= 1.0 {
        // the fill keeps the full round cap: at least as wide as the bar is tall
        fill_rr(px, w, h, (tf.0, tf.1, fill_w.max(tf.3), tf.3), rad, accent, alpha);
    }
    let size = 13.0 * s as f32;
    let font = inter_font_weight(500.0);
    let lw = text_width(&font, label, size);
    let lx = (r.0 + (PILL_W - PAD - LABEL_W) * s + LABEL_W * s).saturating_sub(lw);
    draw_aa_text(px, w, h, lx, r.1 + (PILL_H * s).saturating_sub(size as u32) / 2 - s / 2, label, [fg[0], fg[1], fg[2], (255.0 * alpha).round() as u8], &font, size);
}

/// A text pill (workspace switch): the same shell, centred text.
pub fn draw_text_pill(px: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, text: &str, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let size = 15.0 * scale as f32;
    let font = inter_font_weight(500.0);
    let tw = text_width(&font, text, size);
    let (pw, ph) = (tw + 2 * 20 * scale, PILL_H * scale);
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

/// BL2351: the HUD pill alone for the GPU: a premultiplied image of the pill (tint, icon and text) with its place in the frame, the
/// shadow and the frosted backdrop left to the GPU's glass pass (blur 24, saturation 0.8 and the grain of the `hud` material), as the
/// switcher's panel is. None while no HUD is up.
pub fn hud_image(state: &CompositorState, w: u32, h: u32, scale: u32) -> Option<(crate::state::Rect, Vec<u8>, u32, u32)> {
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
    Some((r, out, r.width, r.height))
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
    let tint = sankasi_ui::theme::tokens()["material"]["hud"]["tint_alpha"][if state.windows_dark { "dark" } else { "light" }].as_f64().unwrap_or(0.78) as f32;
    if backdrop && !state.display_modes.reduced_transparency {
        // depth-text-glass.md 4.1: the HUD material frosts what is under it (blur 24, saturation 0.8, grain) before the tint
        let panel = crate::state::Rect { x: rect.0.round() as i32, y: rect.1.round() as i32, width: rect.2.round() as u32, height: rect.3.round() as u32 };
        super::switcher::frost_material_rr(px, w, h, panel, sh / 2.0, super::glass::material_blur("hud") * s, "hud", state.windows_dark, alpha);
    }
    fill_rr(px, w, h, rect, sh / 2.0, surface, alpha * if state.display_modes.reduced_transparency { 1.0 } else { tint });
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

/// The media-key toast: the HUD material (blur 24, saturation 0.8, tint 0.78) in a 14 px rounded rectangle, the cover at the left, the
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
        let panel = crate::state::Rect { x: rect.0.round() as i32, y: rect.1.round() as i32, width: rect.2.round() as u32, height: rect.3.round() as u32 };
        super::switcher::frost_material_rr(px, w, h, panel, radius, super::glass::material_blur("hud") * s, "hud", state.windows_dark, alpha);
    }
    let tint = sankasi_ui::theme::tokens()["material"]["hud"]["tint_alpha"][if state.windows_dark { "dark" } else { "light" }].as_f64().unwrap_or(0.78) as f32;
    fill_rr(px, w, h, rect, radius, surface, alpha * if state.display_modes.reduced_transparency { 1.0 } else { tint });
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
        super::super::draw_volume_osd(&mut p, w, h, scale, &s);
        (p, w, h)
    }
    // The full e3 ambient stack reaches rounded corners and above the pill.
    // Compare those pixels to raw design data, rather than assuming no shadow.
    fn reference_shadow_pixel(w:u32,h:u32,scale:u32,x:u32,y:u32)->[u8;3] {
        let t=sankasi_ui::theme::tokens();
        let layers=Box::leak(t["elevation"]["levels"]["3"].as_array().unwrap().iter().map(|l|
            (l["y_dark"].as_f64().or(l["y"].as_f64()).unwrap(),l["blur_dark"].as_f64().or(l["blur"].as_f64()).unwrap(),l["a"].as_f64().unwrap())).collect::<Vec<_>>().into_boxed_slice());
        let (rx,ry,rw,rh)=pill_rect(w,scale);let k=scale as f64;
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
    fn the_pill_is_centred_240_by_44_with_round_ends_and_a_clear_corner() {
        let (p, w, h) = vol(50, false, 1);
        let (x, y, pw, ph) = pill_rect(w, 1);
        assert_eq!((pw, ph, y), (240, 44, 56));
        assert_eq!(x * 2 + pw, w, "centred");
        // the square corner of the box is untouched (rounded ends), the middle of the left end is glass
        assert_eq!(pix(&p,w,x,y),reference_shadow_pixel(w,h,1,x,y),"rounded corner contains only canonical shadow, not panel fill");
        assert!(lum(pix(&p, w, x + 3, y + ph / 2)) < 500, "left end is glass");
        assert!(lum(pix(&p, w, x + pw / 2, y + 3)) < 500, "top edge inside is glass");
        // BL2232: no inner edge line: the top row of the pill is the same fill as the rows inside it (the 1 px border is gone)
        assert_eq!(pix(&p, w, x + pw / 2, y), pix(&p, w, x + pw / 2, y + 4));
    }

    #[test]
    fn the_shadow_matches_e3_depth_and_bounded_ambient_support() {
        let (p, w, h) = vol(50, false, 1);
        let (x, y, pw, ph) = pill_rect(w, 1);
        let cx = x + pw / 2;
        assert!(lum(pix(&p, w, cx, y + ph + 3)) < 765, "soft shadow under the pill");
        assert_eq!(pix(&p,w,cx,y-8),reference_shadow_pixel(w,h,1,cx,y-8),"exact ambient e3 above the pill");
        assert!(lum(pix(&p,w,cx,y-8))>lum(pix(&p,w,cx,y+ph+3)),"shadow is weighted downwards");
        assert_eq!(pix(&p,w,x-128,y),[255,255,255],"no halo beyond token support");
    }

    #[test]
    fn the_bar_fill_follows_the_level_and_has_a_track() {
        let accent = hex3(&state().active_theme.colours.accent);
        for (v, lo, hi) in [(0u8, 0.0f32, 0.0f32), (25, 0.2, 0.3), (50, 0.45, 0.55), (100, 0.99, 1.0)] {
            let (p, w, _) = vol(v, false, 1);
            let (px0, py0, ..) = pill_rect(w, 1);
            let (tx, ty, tw, th) = track_rect(px0, py0, 1);
            let filled = (tx..tx + tw).filter(|&x| pix(&p, w, x, ty + th / 2) == accent).count() as f32 / tw as f32;
            assert!(filled >= lo - 0.03 && filled <= hi + 0.03, "volume {v}: filled {filled}");
            // the empty part of the track is visible against the glass (not equal to the tint beside it)
            if v < 100 {
                assert_ne!(pix(&p, w, tx + tw - 4, ty + th / 2), pix(&p, w, tx + tw - 4, ty - 6), "track visible at {v}");
            }
        }
    }

    #[test]
    fn mute_empties_the_bar_and_changes_the_icon() {
        let (a, w, _) = vol(60, false, 1);
        let (b, ..) = vol(60, true, 1);
        let (x, y, ..) = pill_rect(w, 1);
        let icon = |p: &[u8]| (0..20u32).flat_map(|dy| (0..20u32).map(move |dx| (dx, dy))).map(|(dx, dy)| pix(p, w, x + 16 + dx, y + 12 + dy)).collect::<Vec<_>>();
        assert_ne!(icon(&a), icon(&b), "the muted speaker is a different picture");
        let accent = hex3(&state().active_theme.colours.accent);
        let (tx, ty, tw, th) = track_rect(x, y, 1);
        assert!((tx..tx + tw).all(|xx| pix(&b, w, xx, ty + th / 2) != accent), "muted: no fill");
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
            let (p, w, _) = vol(v, m, 2);
            let (x, y, ..) = pill_rect(w, 2);
            for dy in 0..110u32 {
                for dx in 0..520u32 {
                    let c = pix(&p, w, x - 20 + dx, y - 11 + dy);
                    sheet.pixels_mut()[((i as u32 * 110 + dy) * 520 + dx) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(c[0], c[1], c[2], 255).unwrap();
                }
            }
        }
        sheet.save_png(path).unwrap();
    }

    #[test]
    fn at_scale_two_the_pill_has_the_same_proportions() {
        let (p1, w1, _) = vol(50, false, 1);
        let (p2, w2, h2) = vol(50, false, 2);
        let (x1, y1, ..) = pill_rect(w1, 1);
        let (x2, y2, pw2, ph2) = pill_rect(w2, 2);
        assert_eq!((pw2, ph2), (480, 88));
        assert_eq!(lum(pix(&p1, w1, x1 + 3, y1 + 22)) / 8, lum(pix(&p2, w2, x2 + 6, y2 + 44)) / 8);
        assert_eq!(pix(&p2,w2,x2,y2),reference_shadow_pixel(w2,h2,2,x2,y2));
    }

    #[test]
    fn brightness_uses_the_same_pill_and_place_as_volume() {
        let (w, h) = (1920u32, 1080u32);
        let mut s = state();
        s.brightness_osd = Some(BrightnessOsd { at: std::time::Instant::now() - std::time::Duration::from_millis(500), brightness: 40, drawn: false });
        let mut p = vec![255u8; (w * h * 4) as usize];
        super::super::draw_brightness_osd(&mut p, w, h, 1, &s);
        let (x, y, pw, ph) = pill_rect(w, 1);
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
            draw_level_pill(&mut p, w, h, 1, &state(), Glyph::Sun, 0.5, "50%", a);
            lum(pix(&p, w, pill_rect(w, 1).0 + 3, 56 + 22))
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
