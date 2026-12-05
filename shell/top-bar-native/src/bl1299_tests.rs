//! BL1299: check the real centre-title shaping and rasterisation, without Wayland.
use super::*;
use crate::text::TextRenderer;
use cosmic_text::Weight;

#[test]
fn bl1299_centre_title_paints_the_real_semibold_face_at_every_output_scale() {
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let mut text = TextRenderer::new(13.0);
            let title = "Files — Sankasi OS";
            let mut actual = Pixmap::new((300.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
            actual.fill(tiny_skia::Color::from_rgba8(
                theme.bg[0],
                theme.bg[1],
                theme.bg[2],
                255,
            ));
            let blank = actual.clone();
            let mut expected = blank.clone();
            let mut regular = blank.clone();
            // Render through the same title entry point used on both output paths.
            draw_centre_title_tr(
                &mut text,
                &mut actual,
                8.0,
                0.0,
                284.0,
                28.0,
                title,
                theme.fg,
                scale,
            );
            for (weight, destination) in [
                (Weight::SEMIBOLD, &mut expected),
                (Weight::NORMAL, &mut regular),
            ] {
                let shaped = text.shape_line_weight(title, weight);
                let glyphs: Vec<_> = shaped
                    .layout_runs()
                    .flat_map(|run| run.glyphs.iter())
                    .collect();
                assert!(!glyphs.is_empty(), "the test must shape real title glyphs");
                for glyph in glyphs {
                    let face = text.font_system.db().face(glyph.font_id).unwrap();
                    assert_eq!(
                        face.weight, weight,
                        "cosmic-text must resolve the actual static Inter face"
                    );
                    assert!(face.families.iter().any(|(family, _)| family == "Inter"));
                }
                // Independent baseline from the title element's 13px font and 28px height.
                let baseline = ((28.0 - 13.0) / 2.0 + 13.0 * 0.8) * scale;
                text.draw_buffer_scaled(
                    destination,
                    &shaped,
                    (8.0 * scale).round() as i32,
                    baseline.round() as i32,
                    theme.fg,
                    scale,
                );
            }
            assert_ne!(
                actual.data(),
                blank.data(),
                "title must paint visible glyphs"
            );
            assert_eq!(
                actual.data(),
                expected.data(),
                "title must paint Semibold 600 at {scale}x"
            );
            assert_ne!(
                actual.data(),
                regular.data(),
                "Regular 400 must produce different title pixels at {scale}x"
            );
            // Drawing a headline must leave ordinary body text at Regular 400.
            let body = text.shape_line("Body and clock");
            assert!(body
                .layout_runs()
                .flat_map(|run| run.glyphs.iter())
                .all(
                    |glyph| text.font_system.db().face(glyph.font_id).unwrap().weight
                        == Weight::NORMAL
                ));
        }
    }
}
