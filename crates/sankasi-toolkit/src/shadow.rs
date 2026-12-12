//! Simple drop-shadow primitive for card elevation.
//!
//! Draws a soft rounded-rect shadow beneath a surface by blending a dark
//! colour at reduced alpha into the buffer. Used by settings panels and
//! other card-based UI to convey elevation without compositor-level blur.

use crate::render::Renderer;

/// Draw a soft drop shadow as a rounded rectangle blended into `buf`.
///
/// * `x`, `y` – top-left of the shadow (typically offset +2,+2 from the card).
/// * `w`, `h` – dimensions of the shadow rect.
/// * `radius` – corner radius in logical pixels.
/// * `_spread` – reserved for future spread control (currently unused).
/// * `color` – RGB colour of the shadow (usually `[0, 0, 0]`).
/// * `alpha` – opacity multiplier 0.0–1.0.
pub fn draw_shadow(
    buf: &mut Renderer,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    radius: f32,
    _spread: u32,
    color: [u8; 3],
    alpha: f32,
) {
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
    if a == 0 || w == 0 || h == 0 {
        return;
    }
    let r = radius.round().clamp(0.0, (w.min(h) / 2) as f32) as u32;
    // Capture dimensions before taking the mutable pixel borrow.
    let (bw_u, bh_u) = buf.size();
    let bw = bw_u as i32;
    let bh = bh_u as i32;
    // Blend each pixel inside the rounded rect. For performance we use the
    // simple per-pixel alpha blend rather than a Gaussian blur — the visual
    // result is a flat tinted rounded rect which is sufficient for card
    // elevation cues at the sizes used in settings panels.
    let px = buf.pixels_mut();
    for dy in 0..h as i32 {
        for dx in 0..w as i32 {
            let px_x = x + dx;
            let px_y = y + dy;
            if px_x < 0 || px_y < 0 || px_x >= bw || px_y >= bh {
                continue;
            }
            // Rounded-corner distance check.
            let inside = if r > 0 {
                let cx = if dx < r as i32 {
                    r as i32 - dx
                } else if dx >= w as i32 - r as i32 {
                    dx - (w as i32 - r as i32 - 1)
                } else {
                    0
                };
                let cy = if dy < r as i32 {
                    r as i32 - dy
                } else if dy >= h as i32 - r as i32 {
                    dy - (h as i32 - r as i32 - 1)
                } else {
                    0
                };
                (cx * cx + cy * cy) <= (r * r) as i32
            } else {
                true
            };
            if !inside {
                continue;
            }
            let idx = (px_y * bw + px_x) as usize;
            let dst = px[idx];
            let dr = ((dst >> 16) & 0xFF) as u8;
            let dg = ((dst >> 8) & 0xFF) as u8;
            let db = (dst & 0xFF) as u8;
            // Alpha blend: out = src * a/255 + dst * (1 - a/255)
            let af = a as u32;
            let inv = 255 - af;
            let nr = ((color[0] as u32 * af + dr as u32 * inv) / 255) as u8;
            let ng = ((color[1] as u32 * af + dg as u32 * inv) / 255) as u8;
            let nb = ((color[2] as u32 * af + db as u32 * inv) / 255) as u8;
            px[idx] = ((nr as u32) << 16) | ((ng as u32) << 8) | (nb as u32);
        }
    }
}