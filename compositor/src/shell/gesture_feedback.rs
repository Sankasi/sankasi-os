//! BL2649: the drawing of the touchpad gesture feedback: the 24 px accent arrow, the scale badge (caption 11 px on `surface_glass_hover`) and the 32 px
//! progress ring in an accent stroke.
use super::sysui::token;
use crate::gesture_feedback::{Dir, GestureFeedback};
use crate::state::CompositorState;
use std::time::Instant;

fn blend(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x as u32 >= w || y as u32 >= h || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    let a = a.clamp(0.0, 1.0);
    for k in 0..3 {
        pixels[i + k] = (c[k] as f32 * a + pixels[i + k] as f32 * (1.0 - a)).round() as u8;
    }
    pixels[i + 3] = 255;
}

/// The distance from (`px`, `py`) to the segment (`a`, `b`).
fn seg(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * abx + (py - a.1) * aby) / (abx * abx + aby * aby).max(1e-6)).clamp(0.0, 1.0);
    ((px - (a.0 + t * abx)).powi(2) + (py - (a.1 + t * aby)).powi(2)).sqrt()
}

/// The arrow: a 24 x 24 px glyph centred on (`cx`, `cy`) pointing `dir`: a shaft and a head, stroke 2.4 px with round ends, accent.
pub fn draw_arrow(pixels: &mut [u8], w: u32, h: u32, scale: u32, cx: f32, cy: f32, dir: Dir, colour: [u8; 3], opacity: f32) {
    let s = scale.max(1) as f32;
    let (dx, dy) = match dir {
        Dir::Left => (-1.0f32, 0.0f32),
        Dir::Right => (1.0, 0.0),
        Dir::Up => (0.0, -1.0),
        Dir::Down => (0.0, 1.0),
    };
    let (nx, ny) = (-dy, dx);
    let p = |along: f32, across: f32| (cx + (dx * along + nx * across) * s, cy + (dy * along + ny * across) * s);
    // tail to tip over 20 units, the head's wings 7 back and 7 out
    let (tail, tip) = (p(-10.0, 0.0), p(10.0, 0.0));
    let wings = [p(3.0, -7.0), p(3.0, 7.0)];
    let half = 1.2 * s;
    let r = (12.0 * s).ceil() as i32 + 2;
    for y in (cy as i32 - r)..=(cy as i32 + r) {
        for x in (cx as i32 - r)..=(cx as i32 + r) {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = seg(fx, fy, tail, tip).min(seg(fx, fy, tip, wings[0])).min(seg(fx, fy, tip, wings[1]));
            blend(pixels, w, h, x, y, colour, (half + 0.5 - d).clamp(0.0, 1.0) * opacity);
        }
    }
}

/// The ring: 32 px across, a 2 px accent stroke from 12 o'clock clockwise by `progress` of the turn.
pub fn draw_ring(pixels: &mut [u8], w: u32, h: u32, scale: u32, cx: f32, cy: f32, progress: f32, colour: [u8; 3], opacity: f32) {
    let s = scale.max(1) as f32;
    let (outer, inner) = (16.0 * s, 14.0 * s);
    let r = outer.ceil() as i32 + 1;
    for y in (cy as i32 - r)..=(cy as i32 + r) {
        for x in (cx as i32 - r)..=(cx as i32 + r) {
            let (fx, fy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (fx * fx + fy * fy).sqrt();
            let band = (outer + 0.5 - d).clamp(0.0, 1.0).min((d - inner + 0.5).clamp(0.0, 1.0));
            if band <= 0.0 {
                continue;
            }
            // clockwise from 12 o'clock, 0..1
            let turn = (fy.atan2(fx) + std::f32::consts::FRAC_PI_2).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            if turn <= progress.clamp(0.0, 1.0) || progress >= 1.0 {
                blend(pixels, w, h, x, y, colour, band * opacity);
            }
        }
    }
}

/// `surface_glass_hover` of the look as (colour, alpha): the token is an rgba() string.
fn glass_hover(state: &CompositorState) -> ([u8; 3], f32) {
    let mode = if state.windows_dark { "dark" } else { "light" };
    let t = sankasi_ui::theme::tokens()["text_roles"][mode]["surface_glass_hover"].as_str().unwrap_or("rgba(255,255,255,0.06)");
    let inner = t.trim_start_matches("rgba(").trim_end_matches(')');
    let v: Vec<f32> = inner.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    if v.len() == 4 { ([v[0] as u8, v[1] as u8, v[2] as u8], v[3]) } else { ([255, 255, 255], 0.06) }
}

/// Draw whatever of the feedback is showing at `now`.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, now: Instant) {
    let g: &GestureFeedback = &state.gesture_feedback;
    if g.haptic {
        return;
    }
    let s = scale.max(1);
    let (lw, _) = state.output.logical_size();
    let k = w as f32 / lw.max(1) as f32;
    let accent = token(state, "accent");
    if let Some(a) = g.swipe.as_ref() {
        draw_arrow(pixels, w, h, s, a.origin.0 as f32 * k, a.origin.1 as f32 * k, a.dir, accent, g.arrow_opacity(now));
    }
    if let (Some(b), o) = (g.pinch.as_ref(), g.badge_opacity(now)) {
        if o > 0.0 {
            let text = format!("{}%", b.percent);
            let px = 11.0 * s as f32;
            let font = super::inter_font_weight(400.0);
            let tw = {
                use ab_glyph::{Font, ScaleFont};
                let sc = font.as_scaled(px);
                text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum::<f32>()
            };
            let (pad_x, pad_y) = (6.0 * s as f32, 3.0 * s as f32);
            let (bw, bh) = (tw + 2.0 * pad_x, px * 1.25 + 2.0 * pad_y);
            let x = (b.pos.0 as f32 * k + 16.0 * s as f32).clamp(0.0, (w as f32 - bw).max(0.0));
            let y = (b.pos.1 as f32 * k + 16.0 * s as f32).clamp(0.0, (h as f32 - bh).max(0.0));
            let (c, a) = glass_hover(state);
            // the badge sits on the glass-hover wash over a solid pane so the digits read on any wallpaper
            super::capture_ui::round(pixels, w, h, (x as u32, y as u32, bw as u32, bh as u32), 6 * s, token(state, "surface"), o * 0.9);
            super::capture_ui::round(pixels, w, h, (x as u32, y as u32, bw as u32, bh as u32), 6 * s, c, a * o);
            let ink = token(state, "text_primary");
            super::draw_aa_text(pixels, w, h, (x + pad_x) as u32, (y + pad_y) as u32, &text, [ink[0], ink[1], ink[2], (o * 255.0) as u8], &font, px);
        }
    }
    if let Some((progress, o)) = g.ring(now) {
        if o > 0.0 {
            if let Some(h0) = g.hold.as_ref() {
                draw_ring(pixels, w, h, s, h0.origin.0 as f32 * k, h0.origin.1 as f32 * k, progress, accent, o);
            }
        }
    }
}
