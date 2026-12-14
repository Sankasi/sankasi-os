use super::*;
use cosmic_text::{fontdb, Family, Weight};

const CLOCK: &str = "Fri 27 Nov 2026 — 18:45";

/// No host font discovery or process environment changes: the competing face is
/// the toolkit's existing bundled DejaVu Sans Mono fallback.
fn competing_sans() -> TextRenderer {
    let mut text = TextRenderer::new(13.0);
    let db = text.font_system.db_mut();
    db.load_font_data(
        include_bytes!("../../../crates/sankasi-toolkit/src/fallback_font.ttf").to_vec(),
    );
    db.set_sans_serif_family("DejaVu Sans Mono");
    let generic = db
        .query(&fontdb::Query {
            families: &[Family::SansSerif],
            ..fontdb::Query::default()
        })
        .expect("the competing generic face is available");
    assert!(
        db.face(generic)
            .unwrap()
            .families
            .iter()
            .any(|(name, _)| name == "DejaVu Sans Mono"),
        "the generic family must really select the competing font"
    );
    text
}

#[test]
fn bl1300_date_time_attributes_and_shaped_faces_explicitly_select_inter() {
    let mut text = competing_sans();
    for weight in [Weight::NORMAL, Weight::MEDIUM, Weight::SEMIBOLD] {
        let buffer = text.shape_line_weight(CLOCK, weight);
        assert_eq!(
            buffer.lines[0].attrs_list().defaults().family,
            Family::Name("Inter")
        );
        let glyphs: Vec<_> = buffer
            .layout_runs()
            .flat_map(|run| run.glyphs.iter())
            .collect();
        assert!(!glyphs.is_empty(), "must shape the actual date/time text");
        for glyph in glyphs {
            let face = text.font_system.db().face(glyph.font_id).unwrap();
            assert!(
                face.families.iter().any(|(name, _)| name == "Inter"),
                "date/time selected {:?} instead of bundled Inter",
                face.families
            );
            assert_eq!(
                face.weight.0, weight.0,
                "keep the requested static Inter weight"
            );
        }
    }
    // The OpenType tabular clock path must use that same explicit family.
    // BL9365: clock digits now use SEMIBOLD (600) instead of MEDIUM (500).
    for digit in '0'..='9' {
        let glyph = text.tabular_digit(digit);
        let face = text.font_system.db().face(glyph.font_id).unwrap();
        assert!(face.families.iter().any(|(name, _)| name == "Inter"));
        assert_eq!(face.weight.0, 600, "BL9365: clock digits use semibold weight");
    }
}

#[test]
fn bl1300_real_clock_pixels_and_advances_ignore_the_generic_sans_default() {
    let mut bundled = TextRenderer::new(13.0);
    let mut competing = competing_sans();
    for clock in [
        CLOCK,
        "Wednesday, 30 September 2026 11:11",
        "Sun 08 Feb 08:08",
    ] {
        assert_eq!(
            bundled.measure_tabular(clock),
            competing.measure_tabular(clock),
            "the date/time hit region must use Inter's actual advances"
        );
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let mut expected =
                Pixmap::new((480.0 * scale).ceil() as u32, (56.0 * scale).ceil() as u32).unwrap();
            let mut actual = expected.clone();
            // These are the same physical-origin calls used by both bar clocks.
            bundled.draw_tabular_scaled(
                &mut expected,
                clock,
                (8.0 * scale).round() as i32,
                (24.0 * scale).round() as i32,
                [255; 3],
                scale,
            );
            competing.draw_tabular_scaled(
                &mut actual,
                clock,
                (8.0 * scale).round() as i32,
                (24.0 * scale).round() as i32,
                [255; 3],
                scale,
            );
            assert!(expected.pixels().iter().filter(|p| p.alpha() > 0).count() > 100);
            assert_eq!(
                actual.data(),
                expected.data(),
                "Inter clock changed with generic sans: {clock}, {scale}x"
            );
        }
    }
}
