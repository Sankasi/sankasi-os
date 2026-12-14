//! Independent bundled-font shaping and actual raster comparison for §1.3.
use super::*;

#[test]
fn bl1378_real_clock_pixels_are_thirteen_medium_tabular_and_primary_ink() {
    // BL9365: clock digits now use SEMIBOLD; load Inter-SemiBold for reference comparison.
    let bytes = include_bytes!("../../../crates/sankasi-toolkit/fonts/Inter-SemiBold.ttf");
    let face = rustybuzz::Face::from_slice(bytes, 0).unwrap();
    let out = std::env::temp_dir().join(format!("sankasi-bl1378-clock-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let mut records = Vec::new();
    for theme in [
        sankasi_ui::theme::Theme::dark(),
        sankasi_ui::theme::Theme::light(),
    ] {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for label in ["Mon 24 Nov 11:11", "Mon 24 Nov 88:88", "Fri 27 Nov 8:08 PM"] {
                let mut text = TextRenderer::new(19.0);
                let mut actual =
                    Pixmap::new((320.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
                text.draw_clock_centred(
                    &mut actual,
                    label,
                    (0.0, 0.0, 320.0, 28.0),
                    theme.fg,
                    scale,
                );
                assert_eq!(
                    text.metrics.font_size, 19.0,
                    "clock must preserve body metrics"
                );
                let mut oracle = TextRenderer::new(13.0);
                // BL9365: clock digits now use SEMIBOLD; template must match.
                let template = oracle.shape_line_weight("0", cosmic_text::Weight::SEMIBOLD);
                let template = template.layout_runs().next().unwrap().glyphs[0].clone();
                let mut input = rustybuzz::UnicodeBuffer::new();
                input.push_str(label);
                input.guess_segment_properties();
                let shaped = rustybuzz::shape(
                    &face,
                    &["tnum=1".parse().unwrap(), "lnum=1".parse().unwrap()],
                    input,
                );
                let unit = 13.0 / face.units_per_em() as f32;
                let width = shaped
                    .glyph_positions()
                    .iter()
                    .map(|p| p.x_advance as f32 * unit)
                    .sum::<f32>();
                let ox = ((320.0 - width) / 2.0 * scale).round() as i32;
                let oy = ((28.0 - 13.0) / 2.0 * scale + 13.0 * 0.8 * scale).round() as i32;
                let mut expected = Pixmap::new(actual.width(), actual.height()).unwrap();
                let mut x = 0.0;
                for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                    let mut glyph = template.clone();
                    glyph.glyph_id = info.glyph_id as u16;
                    glyph.x = x;
                    glyph.y = 0.0;
                    glyph.w = pos.x_advance as f32 * unit;
                    glyph.x_offset = pos.x_offset as f32 / face.units_per_em() as f32;
                    glyph.y_offset = pos.y_offset as f32 / face.units_per_em() as f32;
                    oracle.draw_glyph_scaled(&mut expected, &glyph, ox, oy, theme.fg, scale);
                    x += glyph.w;
                }
                assert!(actual.pixels().iter().filter(|p| p.alpha() > 0).count() > 80);
                assert!(actual.data()==expected.data(),"actual clock pixels must match explicit 13px Inter Medium tnum reference at {scale}");
                let mut regular = Pixmap::new(actual.width(), actual.height()).unwrap();
                let buffer = oracle.shape_line(label);
                oracle.draw_buffer_scaled(&mut regular, &buffer, ox, oy, theme.fg, scale);
                assert!(
                    actual.data() != regular.data(),
                    "regular body glyphs cannot satisfy the clock reference"
                );
                assert!(actual
                    .pixels()
                    .iter()
                    .any(|p| p.alpha() > 240 && p.demultiply().red().abs_diff(theme.fg[0]) <= 1));
                let ink = actual.pixels().iter().filter(|p| p.alpha() > 0).count();
                let cores = actual.pixels().iter().filter(|p| p.alpha() > 240).count();
                records.push(serde_json::json!({"dark":theme.dark,"scale":scale,"label":label,
                    "ink_pixels":ink,"core_pixels":cores,"exact_medium_reference_match":actual.data()==expected.data()}));
                if scale == 2.0 && label == "Mon 24 Nov 11:11" {
                    actual
                        .save_png(out.join(format!(
                            "clock-{}-2x.png",
                            if theme.dark { "dark" } else { "light" }
                        )))
                        .unwrap();
                }
            }
        }
    }
    std::fs::write(
        out.join("clock-measurements.json"),
        serde_json::to_vec_pretty(&records).unwrap(),
    )
    .unwrap();
    eprintln!("BL1378 clock evidence {}", out.display());
}
