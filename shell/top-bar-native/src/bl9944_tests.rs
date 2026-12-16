//! BL9944: a popover paints nothing outside its rounded corners (the compositor frosts whatever its client covers, so a stray
//! pixel there is a sliver of saturated wallpaper beside the corner).
use super::*;
use tiny_skia::Pixmap;

#[test]
fn bl9944_a_popover_paints_nothing_outside_its_rounded_corners() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        // the two shadows draw_popup uses
        let shadow = if theme.dark { (1.0, 2.0, 0.24) } else { (14.0, 28.0, 0.28) };
        for scale in [1.0_f32, 1.5, 2.0] {
            for (material, r) in [("control_centre", crate::control_center::RADIUS), ("popover", 10.0)] {
                let (w, h) = (340.0_f32, 420.0_f32);
                let mut pm = Pixmap::new((w * scale) as u32, (h * scale) as u32).unwrap();
                popover_body_shadow(&mut pm, (w, h), r, shadow, scale);
                draw_popup_chrome_for(&mut pm, &theme, r, scale, material);
                let (pw, ph) = (pm.width(), pm.height());
                let rp = r * scale;
                for y in 0..ph {
                    for x in 0..pw {
                        let (dx, dy) = ((x.min(pw - 1 - x)) as f32 + 0.5, (y.min(ph - 1 - y)) as f32 + 0.5);
                        // one pixel past the arc, so the arc's own soft edge does not count
                        if dx < rp && dy < rp && ((rp - dx).powi(2) + (rp - dy).powi(2)).sqrt() > rp + 1.0 {
                            let a = pm.pixel(x, y).unwrap().alpha();
                            assert_eq!(a, 0, "{material} (dark {}) at {scale}x: pixel ({x}, {y}) outside the corner has alpha {a}", theme.dark);
                        }
                    }
                }
                assert!(pm.pixel(pw / 2, ph / 2).unwrap().alpha() > 60, "the panel itself is there");
            }
        }
    }
}
