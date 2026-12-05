//! The popover material (docs/design/depth-text-glass-rev1.md section 2.1) for the confirmation dialog and the context menu: what is
//! under the panel blurred, a tint of the popover colour over it, luminance-only noise, a rounded edge. Works on physical pixels.

use sankasi_toolkit::render::Renderer;

/// Blur radius of the material in logical px (the spec's 18 px blur is a gaussian sigma of about 9; three box passes of this radius match it).
const BLUR_R: i32 = 6;
/// Noise amplitude: alpha 0.014, clamped to +-(alpha x 0.5), as 8-bit levels.
const NOISE_LEVELS: f32 = 0.014 * 0.5 * 255.0;

fn box_blur(px: &mut [[f32; 3]], w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = px.to_vec();
    // horizontal
    for y in 0..h {
        for x in 0..w {
            let (lo, hi) = (x.saturating_sub(r), (x + r).min(w - 1));
            let mut s = [0.0f32; 3];
            for k in lo..=hi {
                for c in 0..3 {
                    s[c] += px[y * w + k][c];
                }
            }
            let n = (hi - lo + 1) as f32;
            tmp[y * w + x] = [s[0] / n, s[1] / n, s[2] / n];
        }
    }
    // vertical
    for y in 0..h {
        for x in 0..w {
            let (lo, hi) = (y.saturating_sub(r), (y + r).min(h - 1));
            let mut s = [0.0f32; 3];
            for k in lo..=hi {
                for c in 0..3 {
                    s[c] += tmp[k * w + x][c];
                }
            }
            let n = (hi - lo + 1) as f32;
            px[y * w + x] = [s[0] / n, s[1] / n, s[2] / n];
        }
    }
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// Paint the material over the logical rectangle `(x, y, w, h)` of corner radius `radius`. `alpha` 0..1 scales the whole panel in (the entry fade).
pub fn frost(buf: &mut Renderer, rect: (i32, i32, i32, i32), radius: f32, tint: [u8; 3], tint_alpha: f32, alpha: f32) {
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(rect.0), buf.px(rect.1));
    let (x1, y1) = (buf.px(rect.0 + rect.2), buf.px(rect.1 + rect.3));
    let (cx0, cy0, cx1, cy1) = (x0.max(0), y0.max(0), x1.min(bw as i32), y1.min(bh as i32));
    if cx1 <= cx0 || cy1 <= cy0 || alpha <= 0.0 {
        return;
    }
    let (w, h) = ((cx1 - cx0) as usize, (cy1 - cy0) as usize);
    let pixels = buf.pixels_mut();
    let mut region: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    let mut orig: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    for y in cy0..cy1 {
        for x in cx0..cx1 {
            let p = pixels[(y as u32 * bw + x as u32) as usize];
            let c = [((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32];
            region.push(c);
            orig.push(c);
        }
    }
    let r = (buf_scale(x1 - x0, rect.2) * BLUR_R as f32).round().max(1.0) as usize;
    for _ in 0..3 {
        box_blur(&mut region, w, h, r);
    }
    let k = buf_scale(x1 - x0, rect.2);
    let rad = (radius * k).min(((x1 - x0).min(y1 - y0)) as f32 / 2.0);
    let (hx, hy) = ((x1 - x0) as f32 / 2.0 - rad, (y1 - y0) as f32 / 2.0 - rad);
    let (mx, my) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    for y in cy0..cy1 {
        for x in cx0..cx1 {
            let (fx, fy) = (x as f32 + 0.5 - mx, y as f32 + 0.5 - my);
            let (qx, qy) = (fx.abs() - hx, fy.abs() - hy);
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad;
            let cov = (0.5 - d).clamp(0.0, 1.0) * alpha;
            if cov <= 0.0 {
                continue;
            }
            let i = (y - cy0) as usize * w + (x - cx0) as usize;
            let n = hash(x, y) * NOISE_LEVELS;
            let mut out = [0u8; 3];
            for c in 0..3 {
                let frosted = region[i][c] * (1.0 - tint_alpha) + tint[c] as f32 * tint_alpha + n;
                out[c] = (orig[i][c] * (1.0 - cov) + frosted * cov).clamp(0.0, 255.0).round() as u8;
            }
            pixels[(y as u32 * bw + x as u32) as usize] = ((out[0] as u32) << 16) | ((out[1] as u32) << 8) | out[2] as u32;
        }
    }
}

fn buf_scale(phys: i32, logical: i32) -> f32 {
    if logical <= 0 { 1.0 } else { phys as f32 / logical as f32 }
}
