//! BL4345: Settings > About shows the owner's logo, 96 px, centred above the identity card.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl4345_the_about_pane_shows_the_96_px_logo_centred_above_the_identity_card() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(900, 700, scale);
        buf.clear(theme.bg);
        panels::draw_about(&mut buf, &theme, &mut font, 40, 40, 700);
        let (w, _) = buf.size_px();
        let sat = |x: u32, y: u32| { let p = buf.pixels()[(y * w + x) as usize]; let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255); r.max(g).max(b) - r.min(g).min(b) > 100 };
        let k = scale;
        // BL4394: the mark is a flat 80 px (was 96 px); the mark is centred at x+w/2 with its top at y+8
        let cx = (40.0 + 700.0 / 2.0) * k;
        let (x0, x1, y0, y1) = ((cx - 45.0 * k) as u32, (cx + 45.0 * k) as u32, (48.0 * k) as u32, ((48.0 + 85.0) * k) as u32);
        let n = (y0..y1).map(|y| (x0..x1).filter(|x| sat(*x, y)).count()).sum::<usize>();
        assert!(n as f32 > 1000.0 * k * k, "the knot is drawn at the top, centred, at {scale}x: {n} saturated pixels");
    }
}
