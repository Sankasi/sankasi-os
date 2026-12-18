//! BL9937 (design review 15 Dec: "why is the notification count in icons not centered?"): the one count badge, as on macOS: a pill 18 px
//! tall that is a circle for one character and grows to the LEFT for more (6 px of padding at each side of the number), with a white
//! semibold 12 px number whose INK is centred in it. The number was laid at the pill's left edge (`draw_text_centred_weight` centres
//! vertically only) and stood by the font's ascent, not by what is drawn.

use crate::text::TextRenderer;
use cosmic_text::{Buffer, Metrics, Weight};
use tiny_skia::Pixmap;

pub const H: f32 = 14.0;
pub const PAD_X: f32 = 4.0;
pub const FONT: f32 = 10.0;
pub const WHITE: [u8; 3] = [255, 255, 255];

/// The coverage from which a pixel counts as ink: a faint antialiased fringe does not pull the number off centre.
const VISIBLE: u8 = 64;

/// The box (x0, y0, x1, y1) the glyphs of `buffer` cover, in frame pixels, when it is drawn at (0, 0).
fn ink_box(text: &mut TextRenderer, buffer: &Buffer, scale: f32) -> Option<(i32, i32, i32, i32)> {
    let mut b: Option<(i32, i32, i32, i32)> = None;
    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            let phys = glyph.physical((0.0, 0.0), scale);
            let Some(img) = text.swash_cache.get_image_uncached(&mut text.font_system, phys.cache_key) else { continue };
            let (w, h) = (img.placement.width as i32, img.placement.height as i32);
            if w == 0 || h == 0 {
                continue;
            }
            let (x, y) = (phys.x + img.placement.left, phys.y - img.placement.top);
            let step = img.data.len() / (w * h) as usize; // a mask, or three subpixels, or a colour a pixel
            for (i, px) in img.data.chunks_exact(step.max(1)).enumerate() {
                if px[px.len() / 2] < VISIBLE {
                    continue;
                }
                let (gx, gy) = (x + i as i32 % w, y + i as i32 / w);
                b = Some(b.map_or((gx, gy, gx + 1, gy + 1), |o| (o.0.min(gx), o.1.min(gy), o.2.max(gx + 1), o.3.max(gy + 1))));
            }
        }
    }
    b
}

/// BL9938: `label` with its ink box centred on (cx, cy), in the renderer's own metrics.
pub fn ink_centred(pm: &mut Pixmap, text: &mut TextRenderer, cx: f32, cy: f32, label: &str, weight: Weight, ink: [u8; 3], scale: f32) {
    let buffer = text.shape_line_weight(label, weight);
    if let Some((x0, y0, x1, y1)) = ink_box(text, &buffer, scale) {
        let (ox, oy) = ((cx * scale - (x0 + x1) as f32 / 2.0).round() as i32, (cy * scale - (y0 + y1) as f32 / 2.0).round() as i32);
        text.draw_buffer_scaled(pm, &buffer, ox, oy, ink, scale);
    }
}

/// BL9938: `label` from `x`, its capitals centred on the line `cy` (whatever it has below the baseline), in the renderer's own metrics.
pub fn line_centred(pm: &mut Pixmap, text: &mut TextRenderer, x: f32, cy: f32, label: &str, weight: Weight, ink: [u8; 3], scale: f32) {
    let caps = text.shape_line_weight("H", weight);
    let Some((_, y0, _, y1)) = ink_box(text, &caps, scale) else { return };
    let buffer = text.shape_line_weight(label, weight);
    text.draw_buffer_scaled(pm, &buffer, (x * scale).round() as i32, (cy * scale - (y0 + y1) as f32 / 2.0).round() as i32, ink, scale);
}

/// The badge of `label`: its right end at `right`, its centre line at `cy` (logical px). `ink` is the number's colour. Returns the
/// pill's (x, y, w, h).
pub fn paint(pm: &mut Pixmap, text: &mut TextRenderer, right: f32, cy: f32, label: &str, colour: [u8; 3], ink: [u8; 3], opacity: f32, scale: f32) -> (f32, f32, f32, f32) {
    let (metrics, shadow) = (text.metrics, text.glass_shadow);
    text.metrics = Metrics::new(FONT, 16.0);
    text.glass_shadow = false; // the pill is opaque: the number needs no halo
    let buffer = text.shape_line_weight(label, Weight::SEMIBOLD);
    let ink_px = ink_box(text, &buffer, scale);
    let iw = ink_px.map_or(0.0, |b| (b.2 - b.0) as f32 / scale);
    let w = if label.chars().count() <= 1 { H } else { (iw + 2.0 * PAD_X).ceil().max(H) };
    let (x, y) = (right - w, cy - H / 2.0);
    crate::draw::fill_rounded_rect(pm, x, y, w, H, H / 2.0, colour, opacity, scale);
    if let Some((x0, y0, x1, y1)) = ink_px {
        let ox = ((x + w / 2.0) * scale - (x0 + x1) as f32 / 2.0).round() as i32;
        let oy = (cy * scale - (y0 + y1) as f32 / 2.0).round() as i32;
        text.draw_buffer_scaled(pm, &buffer, ox, oy, ink, scale);
    }
    (text.metrics, text.glass_shadow) = (metrics, shadow);
    (x, y, w, H)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 3] = [0xE5, 0x48, 0x4D];

    /// BL9937: the number's ink box is centred in its pill, both ways, within half a logical pixel, on its own and over an icon's corner.
    #[test]
    fn bl9937_the_number_is_centred_in_its_pill() {
        let mut text = TextRenderer::new(13.0);
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for label in ["1", "3", "9", "12", "99", "9+", "99+"] {
                for (right, cy) in [(50.0_f32, 20.0_f32), (49.5, 13.25)] {
                    let mut pm = Pixmap::new((60.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
                    let (x, y, w, h) = paint(&mut pm, &mut text, right, cy, label, RED, WHITE, 1.0, scale);
                    // the box of the ink: a quarter of the way from the pill to white, or more
                    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
                    for py in 0..pm.height() {
                        for px in 0..pm.width() {
                            let p = pm.pixel(px, py).unwrap();
                            if p.alpha() == 255 && p.green() >= 118 {
                                (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px + 1), y1.max(py + 1));
                            }
                        }
                    }
                    assert!(x1 > x0, "{label}: no number drawn at {scale}");
                    let (dx, dy) = ((x0 + x1) as f32 / 2.0 / scale - (x + w / 2.0), (y0 + y1) as f32 / 2.0 / scale - (y + h / 2.0));
                    assert!(dx.abs() <= 0.51 && dy.abs() <= 0.51, "{label} x{scale}: off centre by {dx:.2}, {dy:.2}");
                    let side = x0 as f32 / scale - x;
                    assert!(side >= 4.0, "{label} x{scale}: {side:.1} px beside the number");
                }
            }
        }
    }

    /// BL9937: one character makes a circle, more a pill that grows to the left; the right end stays.
    #[test]
    fn bl9937_the_pill_grows_to_the_left() {
        let mut text = TextRenderer::new(13.0);
        let mut pm = Pixmap::new(60, 40).unwrap();
        let mut w = |l: &str| { let r = paint(&mut pm, &mut text, 50.0, 20.0, l, RED, WHITE, 1.0, 1.0); assert_eq!((r.0 + r.2, r.3), (50.0, H)); r.2 };
        assert_eq!((w("1"), w("9")), (H, H));
        let (two, plus) = (w("12"), w("99+"));
        assert!(two > H && plus > two, "{two} {plus}");
    }

    /// Writes the badges at scale 2 to `BL9937_OUT`/badges.png, to look at.
    #[test]
    #[ignore = "writes a picture"]
    fn bl9937_preview() {
        let Ok(dir) = std::env::var("BL9937_OUT") else { return };
        let mut text = TextRenderer::new(13.0);
        let mut pm = Pixmap::new(1200, 160).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(30, 40, 70, 255));
        for (i, l) in ["1", "9", "12", "99", "9+", "99+"].iter().enumerate() {
            paint(&mut pm, &mut text, 45.0 + i as f32 * 48.0, 20.0, l, RED, WHITE, 1.0, 4.0);
        }
        pm.save_png(format!("{dir}/badges.png")).unwrap();
    }
}
