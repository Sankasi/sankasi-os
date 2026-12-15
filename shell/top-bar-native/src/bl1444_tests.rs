//! BL1444: clock and date text names the Inter family explicitly; Latin UI text stays Inter.
//! BL9791 (owner/toolkit-font-fallback) supersedes "no host fonts": the database also loads the
//! host's fonts so non-Latin clusters fall back to a covering face instead of tofu.
use crate::text::TextRenderer;

#[test]
fn bl1444_clock_and_date_glyphs_resolve_to_bundled_inter_only() {
    let mut text = TextRenderer::new(13.0);
    // BL9791: the bundled Inter faces plus the host's fallback fonts
    assert!(text.face_count() > 3, "the host's fallback fonts are loaded (BL9791)");
    for label in ["Mon 24 Nov 11:11", "Fri 27 Nov 8:08 PM", "12:34"] {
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

/// BL9791: a Tamil window title shapes to real Tamil glyphs (a covering fallback
/// face, glyph id != 0), not Inter's .notdef tofu boxes; Latin stays Inter.
#[test]
fn bl9791_tamil_title_shapes_to_a_covering_fallback_face() {
    let mut text = TextRenderer::new(13.0);
    let title = "(26) Viral ஆகும்";
    let buffer = text.shape_line_weight(title, cosmic_text::Weight::NORMAL);
    let mut tamil = 0;
    let mut latin = 0;
    for run in buffer.layout_runs() {
        for g in run.glyphs {
            let fam = text.glyph_family(g.font_id);
            let is_tamil_cluster = title[g.start..].chars().next().is_some_and(|c| ('\u{0b80}'..='\u{0bff}').contains(&c));
            if is_tamil_cluster {
                tamil += 1;
                assert_ne!(g.glyph_id, 0, "Tamil cluster at {} is tofu (.notdef)", g.start);
                assert!(!fam.iter().any(|f| f == "Inter"), "Tamil must not come from Inter: {fam:?}");
            } else if fam.iter().any(|f| f == "Inter") {
                latin += 1;
            }
        }
    }
    assert!(tamil >= 3, "the Tamil clusters shaped to fallback glyphs ({tamil})");
    assert!(latin >= 5, "the Latin part stays Inter ({latin})");
}

#[test]
fn bl1444_clock_text_source_requests_the_inter_family_by_name() {
    let src = include_str!("text.rs");
    assert!(src.contains("Family::Name(\"Inter\")"), "clock text attributes must name Inter");
    assert!(!src.contains("Family::SansSerif") && !src.contains("Family::SystemUi"), "no generic sans-serif request");
}
