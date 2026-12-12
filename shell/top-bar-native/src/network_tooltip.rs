//! BL1182: the network tooltip's bounded, native text buffer.
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

pub const NAMESPACE: &str = "sankasi-network-tooltip";
pub const HEIGHT: u32 = 24;
/// Horizontal text inset of the capsule (px, logical).
pub const INSET: u32 = 12;
/// Opacity of the frosted body (0-255): readable text over any backdrop, still translucent glass.
pub const BODY_ALPHA: u8 = 224;

/// A tooltip is its own buffer: drawing below a 28px bar clips every pixel.
/// Keep the complete connection description when it fits, otherwise truncate at
/// a Unicode boundary so even a narrow output keeps its side gutters.
pub fn render(label: &str, screen_width: u32, scale: f32, theme: &Theme) -> (String, u32, Pixmap) {
    let mut text = TextRenderer::new(12.0);
    text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
    let limit = screen_width.saturating_sub(16).max(1);
    let available = limit.saturating_sub(2 * INSET) as f32;
    let mut shown = label.to_owned();
    if text.measure_width(&shown) > available {
        // Bound shaping work for long profile names: search Unicode boundaries
        // instead of removing and reshaping one character at a time on the UI thread.
        let ends: Vec<usize> = label
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(label.len()))
            .collect();
        let (mut lo, mut hi) = (0, ends.len());
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if text.measure_width(&format!("{}…", &label[..ends[mid]])) <= available {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        shown = format!("{}…", &label[..ends[lo]]);
    }
    let width = (text.measure_width(&shown).ceil() as u32 + 2 * INSET)
        .min(limit)
        .max(1);
    let mut pm = Pixmap::new(
        (width as f32 * scale).round().max(1.0) as u32,
        (HEIGHT as f32 * scale).round().max(1.0) as u32,
    )
    .unwrap();
    // BL5289: the tooltip is a small frosted capsule (translucent panel body, full-round ends) wearing the same Liquid Glass edge as
    // the bar capsules (draw::liquid_capsule_edge: specular upper rim, soft lower inner shadow), not an opaque dark rectangle.
    let mut path = PathBuilder::new();
    let w = pm.width() as f32;
    let h = pm.height() as f32;
    let r = (h / 2.0).min(w / 2.0);
    path.move_to(r, 0.0);
    path.line_to(w - r, 0.0);
    path.quad_to(w, 0.0, w, r);
    path.quad_to(w, h, w - r, h);
    path.line_to(r, h);
    path.quad_to(0.0, h, 0.0, r);
    path.quad_to(0.0, 0.0, r, 0.0);
    path.close();
    let mut paint = Paint::default();
    paint.anti_alias = true;
    paint.set_color(Color::from_rgba8(
        theme.panel[0],
        theme.panel[1],
        theme.panel[2],
        BODY_ALPHA,
    ));
    pm.fill_path(
        &path.finish().unwrap(),
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    liquid_edge(&mut pm, theme.dark, scale);
    let buffer = text.shape_line(&shown);
    // TextRenderer consumes a baseline origin. Caption is 12px/16px;
    // place its ascent inside the buffer rather than clipping it at the top.
    text.draw_buffer_scaled(
        &mut pm,
        &buffer,
        (INSET as f32 * scale).round() as i32,
        (16.0 * scale).round() as i32,
        theme.fg,
        scale,
    );
    (shown, width, pm)
}

/// BL5289: the Liquid Glass edge of the full-round capsule filling `pm` (the same weights as draw::liquid_capsule_edge, which the lib half of
/// this crate cannot reach): a 1.5 px specular upper rim (white, full facing the top, 0.25 below) and a soft lower inner shadow over 6 px.
pub fn liquid_edge(pm: &mut Pixmap, dark: bool, scale: f32) {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let (rim, shadow) = if dark { (0.30f32, 0.20f32) } else { (0.55, 0.12) };
    let rad = h as f32 / 2.0;
    let data = pm.data_mut();
    for py in 0..h {
        for px in 0..w {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            // distance inside the capsule (positive inside) from the pill's centre segment
            let cx = fx.clamp(rad, (w as f32 - rad).max(rad));
            let d = rad - ((fx - cx).powi(2) + (fy - rad).powi(2)).sqrt();
            if d <= 0.0 {
                continue;
            }
            let ny = (fy - rad) / rad; // -1 top .. 1 bottom
            let (c, a) = if d <= 1.5 * scale {
                (255.0, rim * (0.25 + 0.75 * (-ny * 1.4).clamp(0.0, 1.0)))
            } else if ny > 0.0 && d <= 6.0 * scale {
                (0.0, shadow * (1.0 - d / (6.0 * scale)) * ny.clamp(0.0, 1.0))
            } else {
                continue;
            };
            let i = ((py * w + px) * 4) as usize;
            let pa = data[i + 3] as f32;
            if pa == 0.0 {
                continue;
            }
            for k in 0..3 {
                data[i + k] = (data[i + k] as f32 * (1.0 - a) + c * (pa / 255.0) * a).round().min(pa) as u8;
            }
        }
    }
}

pub fn left(anchor: f32, width: u32, screen_width: u32) -> i32 {
    (anchor - width as f32 / 2.0)
        .round()
        .clamp(8.0, screen_width.saturating_sub(width + 8).max(8) as f32) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bl1182_native_tooltip_keeps_text_inside_its_own_scaled_buffer() {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.5, 2.0] {
                let (shown, width, pm) =
                    render("Wi-Fi: Café 東京 (connected)", 1280, scale, &theme);
                assert_eq!(shown, "Wi-Fi: Café 東京 (connected)");
                assert!(width > 100 && pm.height() == (HEIGHT as f32 * scale).ceil() as u32);
                // BL5289 (supersedes the opaque-rectangle padding check): a frosted capsule. Body is translucent, ends are round
                // (corner pixels clear), the upper rim is brighter than the body and the text sits inside the INSET gutters.
                let (pw, ph) = (pm.width(), pm.height());
                let corner = pm.pixel(0, 0).unwrap();
                assert_eq!(corner.alpha(), 0, "capsule corner must be clear at {scale}x");
                let mid = pm.pixel((5.0 * scale) as u32, ph / 2).unwrap();
                assert!(mid.alpha() >= 200, "body must be frosted-opaque enough to read");
                let gutter = (4.0_f32 * scale).round() as u32;
                for y in (ph / 4)..(ph * 3 / 4) {
                    for x in (ph / 2 - gutter)..(ph / 2 - 1) {
                        let p = pm.pixel(x, y).unwrap();
                        assert!(
                            !(p.red() == theme.fg[0] && p.green() == theme.fg[1] && p.blue() == theme.fg[2] && p.alpha() == 255),
                            "no glyph ink inside the left capsule gutter at {scale}x"
                        );
                    }
                }
                if theme.dark {
                    let rim = (pw / 4..pw * 3 / 4)
                        .map(|x| pm.pixel(x, 1).unwrap().demultiply())
                        .map(|p| p.red() as u32 + p.green() as u32 + p.blue() as u32)
                        .max()
                        .unwrap();
                    let mid = mid.demultiply();
                    let body = mid.red() as u32 + mid.green() as u32 + mid.blue() as u32;
                    assert!(rim > body, "liquid edge: upper rim ({rim}) brighter than body ({body}) at {scale}x");
                }
                let fg = theme.fg;
                assert!(
                    pm.pixels()
                        .iter()
                        .filter(|p| p.alpha() == 255
                            && p.red() == fg[0]
                            && p.green() == fg[1]
                            && p.blue() == fg[2])
                        .count()
                        > 10,
                    "tooltip text must paint visible native glyphs: dark={} scale={} fg={:?}",
                    theme.dark,
                    scale,
                    fg
                );
                let (shown, width, _) = render(&"é東京".repeat(100), 240, scale, &theme);
                assert!(shown.ends_with('…') && width <= 224);
                assert!(left(239.0, width, 240) + width as i32 <= 232);
                assert!(left(0.0, width, 240) >= 8);
            }
        }
    }
}
