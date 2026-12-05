//! BL4034: volume popover duplicate percentage removal — render/pixel test.
//! Verifies that the shipped pane at 900×508 scale 2 shows the percentage only
//! inline on the heading row ("Volume · 50%") and not duplicated above the slider track.

use crate::draw::draw_volume_master;
use crate::text::TextRenderer;
use crate::volume_slider::{value_slot, VOLUME_POPUP_W};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// BL4034: render/pixel test at scale 2 verifying no duplicate percentage above the slider track.
#[test]
fn bl4034_volume_popover_no_duplicate_percent_above_track() {
    let theme = Theme::dark();
    let scale = 2.0f32;
    let width = VOLUME_POPUP_W; // 200 px compact path
    let height = 508.0f32;
    let mut pm = Pixmap::new((width * scale) as u32, (height * scale) as u32).unwrap();
    let mut text = TextRenderer::new(scale);
    draw_volume_master(&mut text, &mut pm, &theme, width, 50, false, scale);

    // Pixmap::new initialises to transparent black (0,0,0,0). Text is drawn in
    // theme.fg (white on dark). We detect text pixels as any non-black pixel.
    let is_text = |r: u8, g: u8, b: u8| -> bool {
        r > 30 || g > 30 || b > 30
    };

    // The value slot area is above the slider track row. After BL4034 this area
    // must be empty of percentage text — only the heading row should contain "50%".
    let (_, slot_y, _, slot_h) = value_slot(width);
    let mut text_pixels = 0u32;
    let sy_start = (slot_y * scale) as u32;
    let sy_end = ((slot_y + slot_h) * scale) as u32;
    for py in sy_start..sy_end.min(pm.height()) {
        for px_x in 0..pm.width() {
            let p = pm.pixel(px_x, py).unwrap();
            if is_text(p.red(), p.green(), p.blue()) {
                text_pixels += 1;
            }
        }
    }
    assert_eq!(
        text_pixels, 0,
        "BL4034: value slot area above track must have no text pixels (duplicate %), found {text_pixels}"
    );

    // Verify the heading row DOES contain text (the inline "Volume · 50%").
    // Heading is drawn at y=PAD (16) with title_h=24 logical px.
    let pad = 16.0f32;
    let title_h = 24.0f32;
    let heading_top = (pad * scale) as u32;
    let heading_bottom = ((pad + title_h) * scale) as u32;
    let mut heading_text = 0u32;
    for py in heading_top..heading_bottom.min(pm.height()) {
        for px_x in 0..pm.width() {
            let p = pm.pixel(px_x, py).unwrap();
            if is_text(p.red(), p.green(), p.blue()) {
                heading_text += 1;
            }
        }
    }
    assert!(
        heading_text > 10,
        "BL4034: heading row must contain inline percentage text, found only {heading_text} text pixels"
    );
}
/// BL3734 (design, owner no-gloss rule; BL1521), at scale 2 (a 32 px logical icon is 64 px): an orange first-party tile with a white glyph stays orange and
/// untouched through the result-icon painter; a glossy third-party icon (the same tile with a smooth white shine over its top) comes out with the shine
/// gone and the orange body and the white glyph kept.
#[test]
fn bl3734_a_first_party_orange_tile_stays_orange_and_a_glossy_third_party_icon_loses_only_its_shine() {
    let scale = 2.0f32;
    let n = (32.0 * scale) as u32;
    let orange = [230u8, 120, 30];
    let mut tile = Pixmap::new(n, n).unwrap();
    let glyph = |x: u32, y: u32| (n * 2 / 5..n * 3 / 5).contains(&x) && (n * 2 / 5..n * 3 / 5).contains(&y);
    for (i, p) in tile.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i as u32 % n, i as u32 / n);
        *p = if glyph(x, y) { tiny_skia::ColorU8::from_rgba(255, 255, 255, 255) } else { tiny_skia::ColorU8::from_rgba(orange[0], orange[1], orange[2], 255) }.premultiply();
    }
    let theme = Theme::dark();
    let panel = |pm: &mut Pixmap| pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let rgb = |pm: &Pixmap, x: u32, y: u32| { let p = pm.pixel(x, y).unwrap(); [p.red(), p.green(), p.blue()] };
    // first-party: identical to the source, orange kept
    for id in ["sankasi-files", "org.sankasi.launcher", "org.sankasi.notes"] {
        let mut out = Pixmap::new(n, n).unwrap();
        panel(&mut out);
        crate::app_icons::blit_result_icon(&mut out, &tile, id, 0, 0);
        assert_eq!(rgb(&out, 3, 3), orange, "{id}: the tile keeps its orange");
        assert_eq!(rgb(&out, n / 2, n / 2), [255, 255, 255], "{id}: and its white glyph");
    }
    // third-party and glossy: a smooth white shine over the top 40 % of the tile
    let mut glossy = tile.clone();
    for (i, p) in glossy.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i as u32 % n, i as u32 / n);
        if y < n * 2 / 5 && !glyph(x, y) {
            let t = 0.55 * (1.0 - y as f32 / (n as f32 * 0.4));
            let c = |b: u8| (b as f32 + (255.0 - b as f32) * t).round() as u8;
            *p = tiny_skia::ColorU8::from_rgba(c(orange[0]), c(orange[1]), c(orange[2]), 255).premultiply();
        }
    }
    let mut out = Pixmap::new(n, n).unwrap();
    panel(&mut out);
    crate::app_icons::blit_result_icon(&mut out, &glossy, "org.mozilla.firefox", 0, 0);
    let (shine, body, white) = (rgb(&out, 3, 3), rgb(&out, 3, n - 4), rgb(&out, n / 2, n / 2));
    let near = |a: [u8; 3], b: [u8; 3], tol: i32| (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= tol);
    assert!(near(shine, orange, 24), "the shine at the top of the tile is gone, the orange is back: {shine:?}");
    assert!(near(body, orange, 2), "the body is untouched: {body:?}");
    assert_eq!(white, [255, 255, 255], "the white glyph is kept");
    assert!(shine[0] as i32 - shine[2] as i32 > 120, "and it is still orange, not grey: {shine:?}");
}
