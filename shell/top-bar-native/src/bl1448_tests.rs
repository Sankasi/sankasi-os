/// BL1448: bottom hairline opacity must be 0.4 not 0.5. Headless pixel test
/// renders the top bar material in both dark and light themes, samples the
/// bottom-edge row, and asserts the rendered colour matches a 0.4 blend of
/// the border token over the bar background (not 0.5).
use super::*;
use sankasi_ui::theme::Theme;

#[test]
fn bl1448_bottom_hairline_colour_matches_0_4_blend_not_0_5() {
    for theme_fn in [Theme::dark, Theme::light] {
        let mut theme = theme_fn();
        theme.reduce_transparency = true;
        let scale = 2.0_f32;
        let pw = 320.0_f32;
        let ph = 28.0_f32;
        let bw = (pw * scale) as u32;
        let bh = (ph * scale) as u32;
        let mut pm = Pixmap::new(bw, bh).unwrap();
        draw_bar_material(&theme, false, &mut pm, pw, ph, scale);

        // The bottom hairline is drawn at y = ph - 1.0 logical pixels.
        // With reduce_transparency=true the bar is opaque, so the hairline
        // is composited as: result = border * 0.4 + background * 0.6.
        let bottom_y = bh - 1;
        let border = theme.x.get("border").copied().unwrap_or(theme.line);
        let edge_alpha = material_value("chrome", "edge_alpha", theme.dark, 0.4);

        // Sample the bar background one row above the hairline.
        let bg_y = bh - 2;
        let mid_x = (pw * 0.5 * scale) as u32;
        let bg_px = pm.pixel(mid_x, bg_y).expect("BL1448: background pixel");
        let bg = [bg_px.red(), bg_px.green(), bg_px.blue()];

        // Compute expected colour at 0.4 and 0.5 blends.
        let blend = |alpha: f32| -> [u8; 3] {
            [
                (border[0] as f32 * alpha + bg[0] as f32 * (1.0 - alpha)).round() as u8,
                (border[1] as f32 * alpha + bg[1] as f32 * (1.0 - alpha)).round() as u8,
                (border[2] as f32 * alpha + bg[2] as f32 * (1.0 - alpha)).round() as u8,
            ]
        };
        let expected_04 = blend(edge_alpha);
        let expected_05 = blend(0.5);

        // Sample multiple x positions along the bottom edge.
        for x_frac in [0.1_f32, 0.25, 0.5, 0.75, 0.9] {
            let x = ((pw * x_frac) * scale) as u32;
            let px = pm.pixel(x, bottom_y).expect("BL1448: bottom edge pixel");
            let actual = [px.red(), px.green(), px.blue()];

            // Distance from actual to each expected blend.
            let dist_04: f64 = actual.iter().zip(expected_04.iter())
                .map(|(a, e)| (*a as f64 - *e as f64).powi(2))
                .sum::<f64>()
                .sqrt();
            let dist_05: f64 = actual.iter().zip(expected_05.iter())
                .map(|(a, e)| (*a as f64 - *e as f64).powi(2))
                .sum::<f64>()
                .sqrt();

            assert!(
                dist_04 <= dist_05 + 2.0,
                "BL1448: {} theme bottom hairline at x={} colour {:?} must be \
                 closer to 0.4 blend {:?} (dist={:.1}) than to 0.5 blend {:?} (dist={:.1})",
                if theme.dark { "dark" } else { "light" },
                x, actual, expected_04, dist_04, expected_05, dist_05
            );
        }
    }
}

#[test]
fn bl1448_chrome_edge_alpha_token_resolves_to_0_4() {
    // Verify the token itself resolves to 0.4, not 0.5, for both themes.
    for dark in [true, false] {
        let alpha = material_value("chrome", "edge_alpha", dark, 0.4);
        assert!(
            (alpha - 0.4).abs() < 1e-6,
            "BL1448: chrome edge_alpha for {} theme must be 0.4, got {}",
            if dark { "dark" } else { "light" },
            alpha
        );
        // Explicitly assert it is NOT 0.5.
        assert!(
            (alpha - 0.5).abs() > 0.05,
            "BL1448: chrome edge_alpha must NOT be 0.5, got {}",
            alpha
        );
    }
}

#[test]
fn bl1448_inactive_bar_bottom_hairline_differs_from_active() {
    // Inactive monitors use 0.6 opacity on the hairline per spec §1.4,
    // while active uses the chrome edge_alpha token (0.4). Render both
    // states and assert the bottom-edge pixels differ, confirming
    // distinct opacity paths.
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let scale = 2.0_f32;
    let pw = 320.0_f32;
    let ph = 28.0_f32;
    let bw = (pw * scale) as u32;
    let bh = (ph * scale) as u32;

    let render = |inactive: bool| -> Vec<u8> {
        let mut pm = Pixmap::new(bw, bh).unwrap();
        draw_bar_material(&theme, inactive, &mut pm, pw, ph, scale);
        pm.take()
    };

    let active_px = render(false);
    let inactive_px = render(true);

    let bottom_y = bh - 1;
    let mid_x = (pw * 0.5 * scale) as u32;
    let stride = bw * 4;

    let idx = (bottom_y * stride + mid_x * 4) as usize;
    let active_col = [active_px[idx], active_px[idx + 1], active_px[idx + 2]];
    let inactive_col = [inactive_px[idx], inactive_px[idx + 1], inactive_px[idx + 2]];

    // The two colours must differ: 0.6 vs 0.4 opacity produces distinct
    // blended results over the same bar background.
    assert_ne!(
        active_col, inactive_col,
        "BL1448: inactive bottom hairline {:?} must differ from active {:?} \
         (0.24 vs 0.4 opacity)",
        inactive_col, active_col
    );

    // BL2406: the inactive hairline is dimmer: 0.24 of the border token against 0.4, so over this dark bar it is nearer the bar's own
    // colour than the active one (BL1448 had read the 0.6 as brighter than active).
    let active_lum = active_col[0] as f64 * 0.299 + active_col[1] as f64 * 0.587 + active_col[2] as f64 * 0.114;
    let inactive_lum = inactive_col[0] as f64 * 0.299 + inactive_col[1] as f64 * 0.587 + inactive_col[2] as f64 * 0.114;
    assert!(
        inactive_lum < active_lum,
        "BL2406: inactive hairline luminance ({:.1}) must be below active ({:.1}) \
         (60% of the active opacity)",
        inactive_lum, active_lum
    );
}