//! BL9345 (astra48/power-radio-mark): the selected power profile's radio is a solid white 16 px disc with a dark mark inside; the
//! others are a hollow clear-glass ring only (1.5 px of white at 0.45), painted through the production row painter.

use super::*;
use crate::power_feedback::RowFrame;
use tiny_skia::{Color, Pixmap};

const PW: f32 = 280.0;
const PAD: f32 = 8.0;
const GREY: u8 = 96;

fn render(scale: f32, checks: [f32; 3]) -> (Pixmap, crate::popover_data::PowerLayout) {
    let theme = sankasi_ui::theme::Theme::dark();
    let lay = crate::popover_data::power_layout(true, false);
    let mut pm = Pixmap::new((PW * scale) as u32, (340.0 * scale) as u32).unwrap();
    pm.fill(Color::from_rgba8(GREY, GREY, GREY, 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    draw_power_profiles(&mut pm, &mut text, &theme, &lay, PAD, PW, checks, None, -1, false, &|_| RowFrame::default(), None, scale, None, None);
    (pm, lay)
}

fn lum(pm: &Pixmap, x: f32, y: f32, scale: f32) -> u8 {
    pm.pixel((x * scale).round() as u32, (y * scale).round() as u32).unwrap().demultiply().green()
}

/// The radio's centre, logical: its right edge 16 px in from the row's.
fn centre(lay: &crate::popover_data::PowerLayout, i: usize) -> (f32, f32) {
    let r = &lay.profiles[i];
    (PAD + (PW - PAD * 2.0) - 16.0 - POWER_RADIO_R, r.top + r.h / 2.0)
}

#[test]
fn bl9345_selected_is_a_filled_white_disc_with_a_dark_mark_unselected_a_hollow_ring() {
    assert_eq!(POWER_RADIO_R * 2.0, 16.0, "16 px radio");
    for scale in [1.0_f32, 2.0] {
        let (pm, lay) = render(scale, [0.0, 1.0, 0.0]);
        // selected (Balanced): white across the disc away from its centre, and a dark mark at the centre
        let (cx, cy) = centre(&lay, 1);
        for (dx, dy) in [(-4.5, -4.0), (4.5, 4.0), (0.0, -6.0), (0.0, 6.0)] {
            assert!(lum(&pm, cx + dx, cy + dy, scale) >= 240, "{scale}x: the selected disc is solid white at ({dx},{dy})");
        }
        let darkest = (-3..=3).flat_map(|a| (-3..=3).map(move |b| (a as f32, b as f32)))
            .map(|(a, b)| lum(&pm, cx + a, cy + b, scale)).min().unwrap();
        assert!(darkest <= 80, "{scale}x: a dark mark inside the selected disc (darkest {darkest})");
        // unselected (Performance, Power Saver): the inside is the backdrop, the ring is a faint white line
        for i in [0, 2] {
            let (cx, cy) = centre(&lay, i);
            for (dx, dy) in [(0.0, 0.0), (-4.0, 0.0), (4.0, 0.0), (0.0, 4.0)] {
                let v = lum(&pm, cx + dx, cy + dy, scale);
                assert!(v.abs_diff(GREY) <= 6, "{scale}x row {i}: hollow inside at ({dx},{dy}): {v}");
            }
            let ring = (0..8).map(|k| lum(&pm, cx + POWER_RADIO_R - 0.75 + (k as f32 - 4.0) * 0.25, cy, scale)).max().unwrap();
            let a = (ring as f32 - GREY as f32) / (255.0 - GREY as f32);
            assert!(a >= 0.25 && a <= 0.55, "{scale}x row {i}: ring reads {a:.2} of white (0.45 at 1.5 px)");
        }
    }
}
