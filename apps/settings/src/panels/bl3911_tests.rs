//! BL3911 (design spec 6): the Dark / Light / Auto preview cards: PREVIEW_H (80) px tall, one 1 px border (no inner border), content inset 8 px on the
//! theme's surface, a 48 px wide filled accent strip with no border. BL3751 / BL4037: auto is now a horizontal split (dark top, light bottom)
//! with a 1 px divider, not a diagonal blend. Replaces the mock desktop of BL1790, BL2093, BL2426 and BL2498.
use super::*;

const ACCENT: [u8; 3] = [200, 40, 120];
const W: i32 = 160;

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = b.size_px();
    sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * w + x as u32) as usize])
}

fn card(mode: &str, scale: u32) -> Renderer {
    let mut buf = Renderer::new_scaled(W as u32 + 40, PREVIEW_H as u32 + 40, scale);
    buf.clear([255, 0, 255]);
    draw_theme_preview(&mut buf, mode, ACCENT, 20, 20, W, PREVIEW_H);
    buf
}

/// BL3911 / BL3751: PREVIEW_H is 80 px (was 120 before BL4037 shrank previews).
#[test]
fn bl3911_preview_height_is_80() {
    assert_eq!(PREVIEW_H, 80, "BL3751: PREVIEW_H must be 80 px after BL4037 shrink");
}

#[test]
fn bl3911_cards_have_a_48_px_borderless_accent_strip_and_one_border() {
    assert_eq!(PREVIEW_ACCENT_W, 48);
    for (mode, t, a) in [("dark", Theme::dark(), 0.10f32), ("light", Theme::light(), 0.14)] {
        let buf = card(mode, 1);
        let at = |dx: i32, dy: i32| px(&buf, 20 + dx, 20 + dy);
        // BL9005 (BL5421/BL5299, later than BL3911): the card is a miniature glass window: its content area is the glass fill
        // (half-e1 lift on dark, panel/bg mix on light) at 80 %, the accent strip is the accent at 70 % over it
        let surface = at(W - 6, PREVIEW_H - 12);
        let near = |p: [u8; 3], q: [u8; 3]| p.iter().zip(q).all(|(x, y)| (*x as i32 - y as i32).abs() <= 8);
        assert!(near(at(W - 6, 40), surface) && near(at(W - 6, PREVIEW_H - 12), surface), "{mode}: the content area right of the text lines is one flat glass fill"); // BL9005
        let _ = a;
        let strip = sankasi_toolkit::anim::mix(surface, ACCENT, 0.70);
        assert!(near(at(PREVIEW_PAD + 24, PREVIEW_H / 2), strip), "{mode}: the strip is the accent at 70 %: {:?} vs {strip:?}", at(PREVIEW_PAD + 24, PREVIEW_H / 2));
        assert!(near(at(PREVIEW_PAD + PREVIEW_ACCENT_W - 2, PREVIEW_H / 2), strip));
        assert!(near(at(PREVIEW_PAD + PREVIEW_ACCENT_W + 2, PREVIEW_H / 2), surface), "{mode}: it ends at 48 px, with no stroke of its own");
        assert!(near(at(PREVIEW_PAD + 1, PREVIEW_H / 2), strip), "{mode}: no border at its left edge");
        assert!(near(at(PREVIEW_PAD - 2, PREVIEW_H / 2), surface), "{mode}: nothing outside it");
        // one border: the outermost row is the edge stroke; two rows inside it is the surface again (no second ring)
        assert!(!near(at(W / 2, 0), surface), "{mode}: the 1 px border {:?}", at(W / 2, 0));
        assert!(near(at(W / 2, 3), surface) && near(at(W / 2, 4), surface), "{mode}: no inner border");
    }
}

/// BL3751 / BL4037: the Auto preview is a 50/50 horizontal split (dark above, light below) with a 1 px divider,
/// not a diagonal blend. The divider runs the full width at mid-height.
#[test]
fn bl3911_auto_is_a_horizontal_split_with_divider() {
    let (d, l) = (Theme::dark(), Theme::light());
    for scale in [1u32, 2] {
        let buf = card("auto", scale);
        let s = scale as i32;
        let at = |dx: i32, dy: i32| px(&buf, (20 + dx) * s, (20 + dy) * s);
        let near = |p: [u8; 3], q: [u8; 3]| p.iter().zip(q).all(|(x, y)| (*x as i32 - y as i32).abs() <= 3);
        // BL9005 (BL5421): each half is the pixel of the Dark / Light preview at the same place (the glass fills), not the surface token
        let (dk, lt) = (card("dark", scale), card("light", scale));
        let dark_at = |dx: i32, dy: i32| px(&dk, (20 + dx) * s, (20 + dy) * s);
        let light_at = |dx: i32, dy: i32| px(&lt, (20 + dx) * s, (20 + dy) * s);
        let _ = (&d, &l);
        assert!(near(at(W / 2, 4), dark_at(W / 2, 4)), "x{scale}: upper half is dark");
        assert!(near(at(W / 2, PREVIEW_H - 4), light_at(W / 2, PREVIEW_H - 4)), "x{scale}: lower half is light");
        assert!(near(at(4, PREVIEW_H / 4), dark_at(4, PREVIEW_H / 4)), "x{scale}: upper-left is dark");
        assert!(near(at(W - 4, PREVIEW_H / 4), dark_at(W - 4, PREVIEW_H / 4)), "x{scale}: upper-right is dark");
        assert!(near(at(4, PREVIEW_H * 3 / 4), light_at(4, PREVIEW_H * 3 / 4)), "x{scale}: lower-left is light");
        assert!(near(at(W - 4, PREVIEW_H * 3 / 4), light_at(W - 4, PREVIEW_H * 3 / 4)), "x{scale}: lower-right is light");
        // the divider at mid-height differs from both halves
        let mid = PREVIEW_H / 2;
        let divider = at(W / 2, mid);
        assert!(!near(divider, at(W / 2, mid - 6)), "x{scale}: the divider row is not the upper half");
        assert!(!near(divider, at(W / 2, mid + 6)), "x{scale}: the divider row is not the lower half");
        // the divider runs the full width, level
        assert_eq!(at(14, mid), at(W - 14, mid), "x{scale}: the divider runs the full width");
    }
}