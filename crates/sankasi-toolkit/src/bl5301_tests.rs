//! BL5301 (loop #86 review, "dropdown steppers remain coarse and pixelated"): the popup capsule's
//! chevrons are one continuous anti-aliased stroke per arm — the old glyph was nine discrete r=0.8
//! dots per arm, which at capsule size read as a coarse, pixelated stepper beside the text.

use crate::controls::{capsule_face, capsule_ink, draw_popup_capsule};
use crate::render::{Renderer, u32_to_rgb};
use sankasi_ui::theme::Theme;

/// The physical pixel at logical (x, y) of a buffer drawn at `scale`.
fn rgb_at(buf: &Renderer, scale: f32, x: f32, y: f32) -> [u8; 3] {
    let (bw, bh) = buf.size_px();
    let px = (x * scale).round() as i32;
    let py = (y * scale).round() as i32;
    if px < 0 || py < 0 || (px as u32) >= bw || (py as u32) >= bh {
        return [0, 0, 0];
    }
    u32_to_rgb(buf.pixels()[(py as u32 * bw + px as u32) as usize])
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

/// A capsule the size of the settings popup triggers' (22 x 20) at (10, 10) on a clear background
/// that is neither the face nor the ink.
fn capsule_buffer(theme: &Theme, scale: f32) -> Renderer {
    let mut buf = Renderer::new_scaled_f(42, 40, scale);
    buf.clear([12, 12, 12]);
    draw_popup_capsule(&mut buf, theme, 10, 10, 22, 20);
    buf
}

/// Walk both chevrons' arms along their centre lines: every sample must be ink or a blend of ink
/// and face — never the bare face, which is what the old discrete-dot glyph left between its dots.
#[test]
fn bl5301_capsule_chevrons_are_continuous_strokes() {
    for scale in [1.0, 2.0, 3.0] {
        for theme in [Theme::dark(), Theme::light()] {
            let buf = capsule_buffer(&theme, scale);
            let face = capsule_face(&theme);
            // The capsule (10, 10, 22, 20): the chevrons sit at y + 0.30 h and y + 0.70 h, arms
            // (w / 4.5).min(4) wide and (h * 0.14).min(2) tall.
            let (cx, arm, span) = (21.0, 4.0, 2.0);
            let mut gaps = 0usize;
            for (cyv, up) in [(16.0, true), (24.0, false)] {
                let (y0, y1) = if up { (cyv + span, cyv - span) } else { (cyv - span, cyv + span) };
                for i in 0..=24 {
                    let t = i as f32 / 24.0;
                    let yy = y0 + (y1 - y0) * t;
                    for xx in [cx - arm + arm * t, cx + arm - arm * t] {
                        if near(rgb_at(&buf, scale, xx, yy), face, 6) {
                            gaps += 1;
                        }
                    }
                }
            }
            assert_eq!(gaps, 0, "BL5301: at scale {scale} the chevron stroke is continuous ({gaps} face-coloured gaps)");
        }
    }
}

/// The stroke's edges soften: inside the capsule's face there are pixels that are neither the face
/// nor the ink (partial coverage) at every scale — a hard-edged glyph would leave none.
#[test]
fn bl5301_capsule_chevron_edges_are_anti_aliased() {
    for scale in [1.0, 2.0] {
        for theme in [Theme::dark(), Theme::light()] {
            let buf = capsule_buffer(&theme, scale);
            let face = capsule_face(&theme);
            let ink = capsule_ink(face, &theme);
            let (bw, _) = buf.size_px();
            let clear = [12, 12, 12];
            // The capsule's interior, two pixels in from its rim so the face's own anti-aliased
            // edge stays out of the count.
            let (x0, x1) = ((12.0 * scale).ceil() as u32, (30.0 * scale).floor() as u32);
            let (y0, y1) = ((12.0 * scale).ceil() as u32, (28.0 * scale).floor() as u32);
            let mut partial = 0usize;
            for py in y0..y1 {
                for px in x0..x1 {
                    let p = u32_to_rgb(buf.pixels()[(py * bw + px) as usize]);
                    if !near(p, face, 8) && !near(p, ink, 8) && !near(p, clear, 8) {
                        partial += 1;
                    }
                }
            }
            assert!(partial >= 8, "BL5301: at scale {scale} the chevron has anti-aliased edges ({partial} partial px)");
        }
    }
}