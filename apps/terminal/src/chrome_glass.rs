//! BL3909 (design spec 1): the tab strip is chrome glass. The window tells the compositor where the strip is (`Window::set_vibrancy`,
//! material 2, chrome: the `material.chrome` token, blur 14, saturation 1.0, `title_bar` tint at 0.72 dark / 0.78 light) and presents the
//! frame with alpha: the strip's background is transparent (the compositor draws the blurred desktop there) and only the tabs, the
//! buttons and the lines lie on it. As in Files' sidebar (`apps/files/src/vibrant.rs`) the strip is drawn twice, on black and on white;
//! the difference of the two is the coverage and the black one the premultiplied colour. Anything an overlay drew over the strip after
//! it (a focus ring, the palette) is kept opaque.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

use crate::tabs::{self, TabManager};

/// The strip's vibrancy region (x, y, w, h, material 2), logical px, for a window `w` wide.
pub fn region(w: u32) -> (i32, i32, u32, u32, u32) {
    (0, 0, w, tabs::tab_bar_h(), sankasi_toolkit::vibrancy::MATERIAL_CHROME)
}

/// Turn the finished opaque frame `frame` (0x00RRGGBB) into a premultiplied ARGB frame whose tab strip is transparent behind what the
/// strip draws.
pub fn matte_strip(frame: &mut Renderer, theme: &Theme, font: &mut FontCache, tabs: &TabManager,
    hover: Option<&sankasi_toolkit::anim::HoverAnim>, now: std::time::Instant) {
    let (w, _) = frame.size();
    let bar_h = tabs::tab_bar_h();
    let kf = frame.scale_f();
    // BL5222/BL5292: the strip the frame paints is the `surface` token; the matte compares against it (the stale `titlebar` made every pixel "drawn by
    // something else", so the whole strip stayed opaque)
    let strip_bg = theme.token("surface").unwrap_or(theme.panel);
    let mut render = |fill: [u8; 3]| -> Vec<u32> {
        let mut s = Renderer::new_scaled_f(w, bar_h, kf);
        crate::titlerow::with_rim(|| crate::draw_strip_layer(&mut s, theme, font, tabs, fill, hover, now));
        s.pixels().to_vec()
    };
    let (flat, black, white) = (render(strip_bg), render([0, 0, 0]), render([255, 255, 255]));
    let (pw, _) = frame.size_px();
    let rows = frame.px(bar_h as i32).max(0) as u32;
    let px = frame.pixels_mut();
    for p in px.iter_mut() {
        *p |= 0xFF00_0000;
    }
    for row in 0..rows {
        for col in 0..pw {
            let i = (row * pw + col) as usize;
            // something other than the strip drew here (a ring, the palette): it stays as it is, opaque
            if (px[i] & 0x00FF_FFFF) != (flat[i] & 0x00FF_FFFF) {
                continue;
            }
            let (b, wh) = (black[i], white[i]);
            let ch = |v: u32, s: u32| (v >> s) & 0xFF;
            let a = (0..3).map(|k| 255 - (ch(wh, 16 - 8 * k) as i32 - ch(b, 16 - 8 * k) as i32)).sum::<i32>() / 3;
            let a = a.clamp(0, 255) as u32;
            let c = |s: u32| ch(b, s).min(a);
            px[i] = (a << 24) | (c(16) << 16) | (c(8) << 8) | c(0);
        }
    }
}

/// A close cross centred on the logical pixel (`cx`, `cy`): two diagonals of 7 px extent drawn as 1.5 px antialiased strokes in `color` at
/// `alpha` (design spec 1). Drawn at the buffer's physical resolution.
pub fn draw_close_cross(buf: &mut Renderer, cx: i32, cy: i32, color: [u8; 3], alpha: f32) {
    draw_close_cross_sized(buf, cx, cy, 3.0, color, alpha);
}

/// BL4108: the cross with arms of half-length `half` logical px (the tab close glyph is 8 px: `half` 4).
pub fn draw_close_cross_sized(buf: &mut Renderer, cx: i32, cy: i32, half: f32, color: [u8; 3], alpha: f32) {
    let k = buf.scale_f() as f32;
    let (pw, ph) = buf.size_px();
    let (c, m) = ((cx as f32 + 0.5) * k, (cy as f32 + 0.5) * k);
    let r = half * k;
    let half_w = 0.75 * k;
    let seg = |p: (f32, f32), a: (f32, f32), b: (f32, f32)| -> f32 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (qx, qy) = (a.0 + t * dx, a.1 + t * dy);
        ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt()
    };
    let (x0, x1) = (((c - r - 2.0 * k).floor() as i32).max(0), ((c + r + 2.0 * k).ceil() as i32).min(pw as i32));
    let (y0, y1) = (((m - r - 2.0 * k).floor() as i32).max(0), ((m + r + 2.0 * k).ceil() as i32).min(ph as i32));
    let pixels = buf.pixels_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let d = seg(p, (c - r, m - r), (c + r, m + r)).min(seg(p, (c - r, m + r), (c + r, m - r)));
            let cov = (half_w + 0.5 - d).clamp(0.0, 1.0) * alpha;
            if cov <= 0.0 {
                continue;
            }
            let i = (y as u32 * pw + x as u32) as usize;
            let dst = pixels[i];
            let mix = |s: u32, v: u8| {
                let d = ((dst >> s) & 0xFF) as f32;
                (d + (v as f32 - d) * cov).round() as u32
            };
            pixels[i] = (dst & 0xFF00_0000) | (mix(16, color[0]) << 16) | (mix(8, color[1]) << 8) | mix(0, color[2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Theme, TabManager, FontCache) {
        let theme = Theme::dark();
        let config = crate::config::TermConfig::default();
        let mut tabs = TabManager::new(&config);
        tabs.new_tab(&config);
        let font = FontCache::with_family(config.font_size, &config.font_family);
        (theme, tabs, font)
    }

    /// BL3909: the strip declares a chrome (material 2) region over the whole strip, and its matte is transparent where only the strip's
    /// background is, with the tab title, the close cross and the 40 % lower edge lying on it as partial or full alpha.
    #[test]
    fn bl3909_the_tab_strip_is_a_chrome_glass_region_with_a_transparent_background() {
        let (theme, tabs, mut font) = fixture();
        assert_eq!(region(800), (0, 0, 800, tabs::tab_bar_h(), 2), "material 2 (chrome) over the whole strip");
        let mut buf = Renderer::new(800, 600);
        crate::draw_frame(&mut buf, &theme, &mut font, &tabs);
        matte_strip(&mut buf, &theme, &mut font, &tabs, None, std::time::Instant::now());
        let (w, _) = buf.size();
        let a = |x: u32, y: u32| buf.pixels()[(y * w + x) as usize] >> 24;
        // the strip's empty background (right of the tabs, above the lower edge) is alpha 0
        assert_eq!(a(w / 2 + 100, 8), 0, "the strip background lets the glass show");
        // the close cross of the active tab is on it (opaque centre, 90 %)
        let cy = 18u32;
        let (tx, tw) = tabs.strip_layout_in(w, tabs::strip_inset())[0];
        let cx = (tx + tw as i32 - 15) as u32;
        assert!(a(cx, cy) >= 200, "the cross lies on the glass: {}", a(cx, cy));
        // the lower edge is the `divider` at 30 % in the dark theme (BL4108)
        let edge = a(w / 2 + 100, tabs::tab_bar_h() - 1);
        assert!((70..=85).contains(&edge), "the 1 px lower edge is a 30 % alpha line: {edge}");
        // below the strip everything is opaque
        assert_eq!(a(w / 2, tabs::tab_bar_h() + 20), 255);
    }

    /// BL3909 (design spec 1): the close cross is a 1.5 px stroke: about 1.5 px of ink across a diagonal, at 90 %.
    #[test]
    fn bl3909_the_close_cross_is_a_one_and_a_half_px_stroke_at_ninety_percent() {
        for scale in [1.0f32, 2.0] {
            let mut buf = Renderer::new_scaled_f(40, 40, scale);
            buf.clear([0, 0, 0]);
            draw_close_cross(&mut buf, 20, 20, [255, 255, 255], 0.90);
            let (pw, _) = buf.size_px();
            // ink summed along the row 2 px above the centre crosses one diagonal's stroke twice (both diagonals): each is about
            // 1.5 px wide measured across the horizontal, i.e. 1.5 * sqrt(2) = 2.1 px of coverage at 90 %
            let y = ((20.5 - 2.0) * scale) as u32;
            let mut sum = 0.0f32;
            for x in 0..pw {
                sum += (buf.pixels()[(y * pw + x) as usize] & 0xFF) as f32 / 255.0;
            }
            let per_stroke_logical = sum / 2.0 / 0.90 / scale;
            assert!((1.6..=2.7).contains(&per_stroke_logical), "scale {scale}: a diagonal's horizontal ink is {per_stroke_logical} px (1.5 px stroke = 2.1)");
            // 90 % opacity: the peak is not full white
            let peak = (0..pw).map(|x| buf.pixels()[(y * pw + x) as usize] & 0xFF).max().unwrap();
            assert!(peak <= (0.90f32 * 255.0).round() as u32 + 1 && peak > 200, "peak {peak}");
        }
    }
}
