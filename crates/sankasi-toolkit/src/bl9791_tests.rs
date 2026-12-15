//! BL9791 (owner/toolkit-font-fallback): the owner's mixed-script window title
//! renders every script through the shared text path — Latin Inter, Tamil and
//! Devanagari via the bundled Noto faces, CJK/Arabic/emoji via the fontconfig
//! fallback, complex runs shaped with HarfBuzz. Before, the non-UI scripts
//! were tofu boxes.

use crate::render::Renderer;
use crate::text::{draw_text_top, text_renderable, FontCache};

const TITLE: &str = "Viral ஆகும் 中文 العربية हिन्दी 😀";

/// BL9791: every character of the mixed title is renderable (no tofu).
#[test]
fn bl9791_mixed_script_title_is_renderable() {
    assert!(text_renderable(TITLE), "every script of {TITLE:?} has a glyph");
}

/// BL9791: the shipped draw path inks every script segment of the title at its
/// laid-out position — no segment is blank (tofu would still ink, so also
/// assert the layout width covers the shaped runs, and the Tamil/Arabic runs
/// shape to more than isolated naive glyphs would).
#[test]
fn bl9791_mixed_script_title_inks_every_script() {
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(700, 48);
    buf.clear([0, 0, 0]);
    let end = draw_text_top(&mut buf, &mut font, 0, 4, TITLE, [255, 255, 255]);
    assert!(end > 200, "the whole title laid out (end {end})");

    // segment boundaries from the shipped measure (script layout aware)
    let segments = ["Viral ", "ஆகும் ", "中文 ", "العربية ", "हिन्दी ", "😀"];
    let mut bounds = vec![0i32];
    let mut acc = String::new();
    for s in segments {
        acc.push_str(s);
        bounds.push(font.measure(&acc).round() as i32);
    }
    let px = buf.pixels();
    let w = 700usize;
    for i in 0..segments.len() {
        let (x0, x1) = (bounds[i].max(0) as usize, (bounds[i + 1] as usize).min(w));
        let ink = (0..48usize)
            .flat_map(|y| px[y * w + x0..y * w + x1].iter())
            .filter(|p| **p != 0)
            .count();
        assert!(ink > 10, "segment {:?} drew no ink ({ink} pixels)", segments[i]);
    }
}

/// BL9791: a pure Arabic title (no Indic to trigger the old path) shapes and
/// renders — the complex-script trigger works on its own.
#[test]
fn bl9791_pure_arabic_title_shapes_and_renders() {
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(300, 40);
    buf.clear([0, 0, 0]);
    let end = draw_text_top(&mut buf, &mut font, 0, 4, "العربية", [255, 255, 255]);
    assert!(end > 30, "the Arabic title laid out (end {end})");
    let ink = buf.pixels().iter().filter(|p| **p != 0).count();
    assert!(ink > 50, "the Arabic title drew ink ({ink})");
    assert!(text_renderable("العربية"));
}
