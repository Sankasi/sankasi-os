//! Measure the production ring raster at integer and fractional output scales.
use super::*;
#[test]
fn bl1279_focus_band_is_two_pixels_inset_and_two_pixels_wide() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let ring = sankasi_toolkit::focus::focus_ring_pair(&theme).map_or_else(|| sankasi_toolkit::controls::focus_ring_outer(&theme), |p| p.1);
            let mut pm = Pixmap::new((60.0 * scale) as u32, (48.0 * scale) as u32).unwrap();
            draw_button_states(
                &mut pm,
                10.0,
                8.0,
                28.0,
                28.0,
                ButtonState {
                    focused: true,
                    ..Default::default()
                },
                theme.hover,
                theme.panel,
                ring,
                scale,
            );
            let x = (24.0 * scale) as u32;
            let coverage: f32 = (0..(22.0 * scale) as u32)
                .map(|y| pm.pixel(x, y).unwrap().alpha() as f32 / 255.0)
                .sum();
            assert!(
                (coverage / scale - 2.0).abs() < 0.03,
                "{scale}x: measured top band {coverage}"
            );
            let first = (0..pm.height())
                .find(|&y| pm.pixel(x, y).unwrap().alpha() > 0)
                .unwrap();
            assert!(
                // BL5202: the outer stroke is centred 3.5 px in (it was 2.5), so the band begins 3 px inside the y=8 control
                (first as f32 / scale - 11.0).abs() <= 1.0 / scale,
                "outer ring begins 3px inside the y=8 control"
            );
            assert_eq!(
                pm.pixel((12.0 * scale) as u32, (10.0 * scale) as u32)
                    .unwrap()
                    .alpha(),
                0,
                "radius excludes the inset corner"
            );
            let solid = pm.pixels().iter().find(|p| p.alpha() == 255).unwrap();
            assert_eq!([solid.red(), solid.green(), solid.blue()], ring);
            let mut disabled = pm.clone();
            disabled.fill(tiny_skia::Color::TRANSPARENT);
            draw_button_states(
                &mut disabled,
                10.0,
                8.0,
                28.0,
                28.0,
                ButtonState {
                    focused: true,
                    disabled: true,
                    ..Default::default()
                },
                theme.hover,
                theme.panel,
                ring,
                scale,
            );
            assert!(
                disabled.data().iter().all(|v| *v == 0),
                "disabled control has no ring"
            );
            println!(
                "BL1279 scale={scale} dark={} measured_top_band={:.3}px",
                theme.dark,
                coverage / scale
            );
        }
    }
}
