//! Real headline shaping and pixels, shared production entry point on every output.
use super::*;
#[test]
fn bl1376_real_headline_ink_ellipsizes_at_480_and_fits_between_clusters() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut text = crate::text::TextRenderer::new(13.0);
        let long = "Wide application name WWWW ".repeat(20);
        let mut image = Pixmap::new((1000.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        draw_centre_title_tr(
            &mut text, &mut image, 8.0, 0.0, 900.0, 28.0, &long, [255; 3], scale,
        );
        let points: Vec<_> = image
            .pixels()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alpha() > 0)
            .map(|(i, _)| i as u32 % image.width())
            .collect();
        assert!(!points.is_empty());
        assert!(
            *points.iter().max().unwrap() < (488.0 * scale).ceil() as u32,
            "actual headline ink must fit 480 logical pixels"
        );
        let fitted = crate::bar::fit_centre_title(&long, 480.0, &|s| {
            crate::text::TextRenderer::new(13.0).measure_headline(s)
        });
        assert!(fitted.ends_with('…'));
        let mut expected = image.clone();
        expected.fill(tiny_skia::Color::TRANSPARENT);
        draw_centre_title_tr(
            &mut text,
            &mut expected,
            8.0,
            0.0,
            900.0,
            28.0,
            &fitted,
            [255; 3],
            scale,
        );
        assert_eq!(
            image.data(),
            expected.data(),
            "real ellipsis glyphs, not hard clipping"
        );
        let shaped = text.shape_headline("Application — Sankasi OS");
        assert_eq!(shaped.metrics().font_size, 13.0);
        assert_eq!(shaped.metrics().line_height, 20.0);
        for glyph in shaped.layout_runs().flat_map(|run| run.glyphs.iter()) {
            assert_eq!(
                text.font_system.db().face(glyph.font_id).unwrap().weight,
                cosmic_text::Weight::SEMIBOLD
            );
        }
    }
    let mut text = crate::text::TextRenderer::new(13.0);
    let measure = std::cell::RefCell::new(&mut text);
    for width in [720.0, 1280.0, 3840.0] {
        let mut layout = crate::bar::BarLayout::default();
        layout.compute(
            width,
            28.0,
            &[],
            &"Application ".repeat(100),
            &|s| measure.borrow_mut().measure_headline(s),
            0,
            "us",
            &[],
            crate::bar::ClockFormat::default(),
        );
        if width >= 1280.0 {
            assert!(
                layout
                    .elements
                    .iter()
                    .any(|(element, ..)| matches!(element, crate::bar::Element::CentreTitle { .. })),
                "a wide bar must retain its title"
            );
        }
        for (element, x, _, w) in &layout.elements {
            if matches!(element, crate::bar::Element::CentreTitle { .. }) {
                assert!(*w <= 480.0);
                for (other, ox, _, ow) in &layout.elements {
                    if !matches!(other, crate::bar::Element::CentreTitle { .. }) {
                        assert!(
                            *x + *w <= *ox + 0.01 || *ox + *ow <= *x + 0.01,
                            "title must never overlap either cluster"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn bl1376_idle_title_uses_the_actual_muted_role() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut image = Pixmap::new(200, 28).unwrap();
        draw_centre_title_tr(
            &mut text,
            &mut image,
            0.0,
            0.0,
            200.0,
            28.0,
            "Sankasi OS",
            centre_title_ink(&theme, false),
            1.0,
        );
        // BL5286 (newer): the idle title is the muted ink pulled toward the primary one, not the raw token (weak contrast on the bar)
        let muted = centre_title_ink(&theme, false);
        assert!(image.pixels().iter().filter(|p| p.alpha() == 255).any(|p| {
            let p = p.demultiply();
            [p.red(), p.green(), p.blue()] == muted
        }));
        assert_ne!(
            centre_title_ink(&theme, false),
            centre_title_ink(&theme, true)
        );
    }
}
