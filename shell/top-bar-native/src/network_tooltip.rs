//! BL1182: the network tooltip's bounded, native text buffer.
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

pub const NAMESPACE: &str = "sankasi-network-tooltip";
pub const HEIGHT: u32 = 24;

/// A tooltip is its own buffer: drawing below a 28px bar clips every pixel.
/// Keep the complete connection description when it fits, otherwise truncate at
/// a Unicode boundary so even a narrow output keeps its side gutters.
pub fn render(label: &str, screen_width: u32, scale: f32, theme: &Theme) -> (String, u32, Pixmap) {
    let mut text = TextRenderer::new(12.0);
    text.metrics = cosmic_text::Metrics::new(12.0, 16.0);
    let limit = screen_width.saturating_sub(16).max(1);
    let available = limit.saturating_sub(16) as f32;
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
    let width = (text.measure_width(&shown).ceil() as u32 + 16)
        .min(limit)
        .max(1);
    let mut pm = Pixmap::new(
        (width as f32 * scale).round().max(1.0) as u32,
        (HEIGHT as f32 * scale).round().max(1.0) as u32,
    )
    .unwrap();
    let mut path = PathBuilder::new();
    let r = (6.0 * scale).min(pm.width() as f32 / 2.0);
    let w = pm.width() as f32;
    let h = pm.height() as f32;
    path.move_to(r, 0.0);
    path.line_to(w - r, 0.0);
    path.quad_to(w, 0.0, w, r);
    path.line_to(w, h - r);
    path.quad_to(w, h, w - r, h);
    path.line_to(r, h);
    path.quad_to(0.0, h, 0.0, h - r);
    path.line_to(0.0, r);
    path.quad_to(0.0, 0.0, r, 0.0);
    path.close();
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(
        theme.panel[0],
        theme.panel[1],
        theme.panel[2],
        255,
    ));
    pm.fill_path(
        &path.finish().unwrap(),
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    let buffer = text.shape_line(&shown);
    // TextRenderer consumes a baseline origin. Caption is 12px/16px;
    // place its ascent inside the buffer rather than clipping it at the top.
    text.draw_buffer_scaled(
        &mut pm,
        &buffer,
        (8.0 * scale).round() as i32,
        (16.0 * scale).round() as i32,
        theme.fg,
        scale,
    );
    (shown, width, pm)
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
                for y in (0..(3.0_f32 * scale).round() as u32)
                    .chain((22.0_f32 * scale).round() as u32..pm.height())
                {
                    for x in (8.0_f32 * scale).round() as u32
                        ..pm.width() - (8.0_f32 * scale).round() as u32
                    {
                        let p = pm.pixel(x, y).unwrap();
                        assert_eq!(
                            [p.red(), p.green(), p.blue(), p.alpha()],
                            [theme.panel[0], theme.panel[1], theme.panel[2], 255],
                            "caption must retain top/bottom padding at {scale}x"
                        );
                    }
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
