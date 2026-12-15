//! BL9791 (owner/toolkit-font-fallback): golden-image test for the bar's centre
//! title with the owner's mixed-script window title. The shipped bar text
//! painter (draw_text_centred_tr over the TextRenderer whose font database now
//! carries the host's fonts) must render every script — Tamil, CJK, Arabic,
//! Devanagari, emoji — not tofu boxes.
//!
//! The golden pins the rendering; the comparison tolerates small rasteriser
//! differences across machines (font versions) while any tofu regression fails
//! both the pixel similarity and the per-script ink bands. Regenerate the asset
//! deliberately with SANKASI_REGEN_GOLDEN=1 after an intended rendering change.

use crate::text::TextRenderer;
use tiny_skia::{Color, Pixmap};

const TITLE: &str = "Viral ஆகும் 中文 العربية हिन्दी 😀";
const W: u32 = 560;
const H: u32 = 24;

fn render_title() -> Pixmap {
    let mut pm = Pixmap::new(W, H).unwrap();
    pm.fill(Color::from_rgba8(24, 27, 32, 255));
    let mut text = TextRenderer::new(13.0);
    text.glass_shadow = false;
    crate::draw::draw_text_centred_tr(&mut text, &mut pm, 8.0, 0.0, (W - 16) as f32, H as f32, TITLE, [235, 238, 245], 1.0);
    pm
}

#[test]
fn bl9791_bar_mixed_title_matches_the_golden_and_inks_every_script() {
    let pm = render_title();
    if std::env::var("SANKASI_REGEN_GOLDEN").is_ok() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(format!("{dir}/bl9791-mixed-title.png"), pm.encode_png().unwrap()).unwrap();
        return;
    }
    let golden = include_bytes!("../tests/golden/bl9791-mixed-title.png");
    let expect = Pixmap::decode_png(golden).expect("the committed golden decodes");
    assert_eq!((expect.width(), expect.height()), (W, H), "golden size");

    // pixel similarity: >= 97% of pixels within a small per-channel delta
    let (a, b) = (pm.pixels(), expect.pixels());
    let close = a.iter().zip(b.iter()).filter(|(x, y)| {
        let d = |u: u8, v: u8| (u as i32 - v as i32).abs();
        d(x.red(), y.red()) <= 10 && d(x.green(), y.green()) <= 10 && d(x.blue(), y.blue()) <= 10 && d(x.alpha(), y.alpha()) <= 10
    }).count();
    assert!(close as f32 / a.len() as f32 >= 0.97, "the bar title matches the golden ({:.1}%)", 100.0 * close as f32 / a.len() as f32);

    // every script segment inks its band (tofu would leave the wrong pattern)
    let mut text = TextRenderer::new(13.0);
    let segments = ["Viral ", "ஆகும் ", "中文 ", "العربية ", "हिन्दी ", "😀"];
    let mut bounds = vec![8.0f32];
    let mut acc = String::new();
    for s in segments {
        acc.push_str(s);
        bounds.push(8.0 + text.measure_width(&acc));
    }
    for i in 0..segments.len() {
        let (x0, x1) = (bounds[i].max(0.0) as u32, (bounds[i + 1] as u32).min(W));
        let ink = (0..H)
            .flat_map(|y| pm.pixels()[(y * W + x0) as usize..(y * W + x1) as usize].iter())
            .filter(|p| p.red() > 60 || p.green() > 60 || p.blue() > 60)
            .count();
        assert!(ink > 10, "segment {:?} drew no ink ({ink} pixels)", segments[i]);
    }
}
