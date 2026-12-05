//! BL1444: clock and date text names the Inter family explicitly; no system sans-serif fallback.
use crate::text::TextRenderer;

#[test]
fn bl1444_clock_and_date_glyphs_resolve_to_bundled_inter_only() {
    let mut text = TextRenderer::new(13.0);
    // the private database holds only the three bundled Inter faces
    assert_eq!(text.face_count(), 3, "no host fonts may be loaded");
    for label in ["Mon 24 Nov 11:11", "Fri 27 Nov 8:08 PM", "12:34", "\u{0aa4}Date"] {
        for weight in [cosmic_text::Weight::NORMAL, cosmic_text::Weight::MEDIUM, cosmic_text::Weight::SEMIBOLD] {
            let buffer = text.shape_line_weight(label, weight);
            let mut n = 0;
            for run in buffer.layout_runs() {
                for g in run.glyphs {
                    n += 1;
                    let fam = text.glyph_family(g.font_id);
                    assert!(fam.iter().any(|f| f == "Inter"), "{label:?} glyph {:?} resolved to {fam:?}, not Inter", g.start);
                }
            }
            assert!(n > 0, "{label:?} shaped no glyphs");
        }
    }
}

#[test]
fn bl1444_clock_text_source_requests_the_inter_family_by_name() {
    let src = include_str!("text.rs");
    assert!(src.contains("Family::Name(\"Inter\")"), "clock text attributes must name Inter");
    assert!(!src.contains("Family::SansSerif") && !src.contains("Family::SystemUi"), "no generic sans-serif request");
}
