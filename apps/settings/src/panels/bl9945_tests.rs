//! BL9945: the Network pane's cards have one continuous outline, corners included (PC5 showed four loose lines).
use super::*;

#[test]
fn bl9945_a_network_cards_outline_goes_round_its_corners() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let mut buf = Renderer::new_scaled_f(400, 160, scale);
            buf.clear([90, 96, 110]);
            set_drawable_bottom(160);
            draw_network_frosted_card(&mut buf, &theme, 20, 20, 340, 88);
            // the same card without its outline: what the outline adds is the difference
            let mut fill = Renderer::new_scaled_f(400, 160, scale);
            fill.clear([90, 96, 110]);
            let (tint, alpha) = if theme.dark { ([40, 42, 52], 0.42) } else { ([220, 222, 228], 0.48) };
            sankasi_toolkit::glass::blend_rounded(&mut fill, 20, 20, 340, 88, 12, tint, alpha);
            let w = buf.size_px().0;
            let (px, plain) = (buf.pixels().to_vec(), fill.pixels().to_vec());
            let added = |x: f32, y: f32| {
                let i = (y as u32 * w + x as u32) as usize;
                let sum = |v: u32| sankasi_toolkit::render::u32_to_rgb(v).iter().map(|&c| c as i32).sum::<i32>();
                sum(px[i]) - sum(plain[i])
            };
            assert_eq!(added(190.0 * scale, 60.0 * scale), 0, "the card's inside is only its fill");
            let edge = added(190.0 * scale, 20.0 * scale);
            assert!(edge > 60, "the straight edge stands out: {edge}");
            let r = 12.0 * scale;
            for (cx, cy, sx, sy) in [(32.0, 32.0, -1.0, -1.0), (348.0, 32.0, 1.0, -1.0), (32.0, 96.0, -1.0, 1.0), (348.0, 96.0, 1.0f32, 1.0f32)] {
                for deg in (0..=90).step_by(5) {
                    let (sin, cos) = (deg as f32).to_radians().sin_cos();
                    // the line's strongest pixel at this point of the arc (a diagonal shares its strength with the pixels beside it)
                    let (ax, ay) = ((cx * scale + sx * cos * (r - 0.5)).floor(), (cy * scale + sy * sin * (r - 0.5)).floor());
                    let best = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))).map(|(i, j)| added(ax + i as f32, ay + j as f32)).max().unwrap();
                    assert!(best * 2 >= edge, "dark {} at {scale}x, corner ({cx}, {cy}), {deg} degrees: {best} of {edge}", theme.dark);
                }
            }
        }
    }
}
