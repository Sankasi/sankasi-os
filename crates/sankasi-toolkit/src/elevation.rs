//! The elevation shadow for toolkit apps (BL2227, depth-text-glass.md section 1.1): the canonical contact and ambient layers of
//! `sankasi_ui::theme::elevation_layers_for(level, theme.dark)` drawn under a rounded rectangle, multiplying the backdrop by the
//! theme's shadow token (never black), following the rectangle's contour and cut out of its own interior.

use crate::render::{rgb_to_u32, u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

/// erfc to 1.5e-7 (Abramowitz and Stegun 7.1.26).
fn erfc(x: f32) -> f32 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
    let e = poly * (-z * z).exp();
    if x >= 0.0 { e } else { 2.0 - e }
}

/// Signed distance from (`px`, `py`) to the rounded rectangle `(x0, y0, x1, y1)` of corner radius `r`: negative inside.
fn rounded_sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Draw elevation `level` under the logical rectangle (`x`, `y`, `w`, `h`) of corner radius `radius`, at `strength` 0..1 of the
/// token alphas (a hover lift eases it between e0 and e1). The dark look reads the layers' `a`, the light look `a_light`.
#[allow(clippy::too_many_arguments)]
pub fn shadow(buf: &mut Renderer, theme: &Theme, level: u32, x: i32, y: i32, w: i32, h: i32, radius: f32, strength: f32) {
    if strength <= 0.003 || w <= 0 || h <= 0 {
        return;
    }
    let Some(layers) = sankasi_ui::theme::elevation_layers_for(level, theme.dark) else { return };
    if layers.is_empty() {
        return;
    }
    let tint = theme.token("shadow").unwrap_or([2, 3, 4]);
    let (bw, bh) = buf.size_px();
    let (x0, y0, x1, y1) = (buf.px(x), buf.px(y), buf.px(x + w), buf.px(y + h));
    let k = (x1 - x0) as f32 / w as f32;
    let rk = (radius * k).min(((x1 - x0).min(y1 - y0)) as f32 / 2.0);
    let reach = layers.iter().map(|l| (l.y + 1.5 * l.blur) * k).fold(0.0f32, f32::max).ceil() as i32 + 1;
    let (lo_x, hi_x) = ((x0 - reach).max(0), (x1 + reach).min(bw as i32));
    let (lo_y, hi_y) = ((y0 - reach).max(0), (y1 + reach).min(bh as i32));
    let st = strength.clamp(0.0, 1.0);
    let px = buf.pixels_mut();
    for py in lo_y..hi_y {
        for pxx in lo_x..hi_x {
            let (fx, fy) = (pxx as f32 + 0.5, py as f32 + 0.5);
            // the interior is the card's own: nothing is drawn under it (a half pixel of overlap keeps its antialiased edge)
            let d0 = rounded_sdf(fx, fy, x0 as f32, y0 as f32, x1 as f32, y1 as f32, rk);
            if d0 < -1.0 {
                continue;
            }
            let mut keep = 1.0f32;
            for l in &layers {
                let sigma = (l.blur * k / 2.0).max(0.01);
                let d = rounded_sdf(fx, fy - l.y * k, x0 as f32, y0 as f32, x1 as f32, y1 as f32, rk);
                let cov = 0.5 * erfc(d / (std::f32::consts::SQRT_2 * sigma));
                keep *= 1.0 - l.a * st * cov;
            }
            let a = 1.0 - keep;
            if a <= 0.001 {
                continue;
            }
            let i = (py as u32 * bw + pxx as u32) as usize;
            let c = u32_to_rgb(px[i]);
            let m = |v: u8, t: u8| (v as f32 * (1.0 - a + a * t as f32 / 255.0)).round().clamp(0.0, 255.0) as u8;
            px[i] = rgb_to_u32([m(c[0], tint[0]), m(c[1], tint[1]), m(c[2], tint[2])]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the design team's e1, written out independently of the tokens: the light look (depth-text-glass.md section 1.1: y, blur, alpha) and the dark look (dark-elevation.md addendum 2, BL4082:
    /// contact 1 / 2 / 0.18, ambient 4 / 12 / 0.16). Each entry is (y, blur, alpha).
    const SPEC_E1_LIGHT: [(f32, f32, f32); 2] = [(1.0, 2.0, 0.10), (2.0, 6.0, 0.08)];
    const SPEC_E1_DARK: [(f32, f32, f32); 2] = [(1.0, 2.0, 0.18), (4.0, 12.0, 0.16)];

    /// The analytic darkening of channel value `bg` (shadow tint channel `tint`) `d` physical px below a wide card's bottom edge.
    pub(crate) fn spec_drop(bg: u8, tint: u8, d: f32, k: f32, dark: bool, strength: f32) -> i32 {
        let mut keep = 1.0f32;
        for (oy, blur, a) in if dark { SPEC_E1_DARK } else { SPEC_E1_LIGHT } {
            let sigma = blur * k / 2.0;
            let cov = 0.5 * erfc((d + 0.5 - oy * k) / (std::f32::consts::SQRT_2 * sigma));
            keep *= 1.0 - a * strength * cov;
        }
        let a = 1.0 - keep;
        bg as i32 - (bg as f32 * (1.0 - a + a * tint as f32 / 255.0)).round() as i32
    }

    #[test]
    fn the_e1_shadow_matches_the_spec_layers_at_2_and_6_px_in_both_looks() {
        for (name, dark) in [("dark", true), ("light", false)] {
            let theme = Theme::named(name);
            assert_eq!(theme.dark, dark);
            for scale_u in [1u32, 2] {
                let scale = scale_u as f32;
                for strength in [1.0f32, 0.5] {
                    let mut buf = Renderer::new_scaled(200, 160, scale_u);
                    let bg = if dark { [90u8, 96, 104] } else { [236, 238, 242] };
                    buf.clear(bg);
                    shadow(&mut buf, &theme, 1, 40, 30, 120, 70, 12.0, strength);
                    let tint = theme.token("shadow").unwrap();
                    let (bw, _) = buf.size_px();
                    let bottom = (100.0 * scale) as u32;
                    for dpx in [2u32, 6] {
                        let d = dpx as f32 * scale;
                        let got = bg[0] as i32 - u32_to_rgb(buf.pixels()[((bottom + d as u32) * bw + (100.0 * scale) as u32) as usize])[0] as i32;
                        let want = spec_drop(bg[0], tint[0], d, scale, dark, strength);
                        assert!((got - want).abs() <= 1, "{name} x{scale} strength {strength}: {dpx} px below the edge the spec darkens by {want}, the card by {got}");
                    }
                }
            }
        }
    }

    #[test]
    fn at_rest_nothing_is_drawn_and_the_card_interior_is_never_touched() {
        let theme = Theme::named("dark");
        let mut buf = Renderer::new_scaled(200, 160, 1);
        buf.clear([50, 50, 50]);
        let before = buf.pixels().to_vec();
        shadow(&mut buf, &theme, 1, 40, 30, 120, 70, 12.0, 0.0);
        assert_eq!(buf.pixels(), &before[..], "e0: no shadow at all");
        shadow(&mut buf, &theme, 1, 40, 30, 120, 70, 12.0, 1.0);
        let (bw, _) = buf.size_px();
        assert_eq!(buf.pixels()[(60 * bw + 100) as usize], before[(60 * bw + 100) as usize], "the interior is cut out");
        assert_ne!(buf.pixels()[(102 * bw + 100) as usize], before[(102 * bw + 100) as usize], "and the shadow is there below it");
    }
}
