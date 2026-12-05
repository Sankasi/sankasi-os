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
        let surface = t.token("surface").unwrap_or(t.panel);
        // the surface, directly (padding defines the content: no border inset 8 px in)
        assert_eq!(at(W - 12, PREVIEW_H - 12), surface, "{mode}: the content area is the surface token");
        // the accent strip: exactly 48 wide, filled, flush at the padding
        assert_eq!(at(PREVIEW_PAD + 24, PREVIEW_H / 2), ACCENT, "{mode}: the strip is the accent fill");
        assert_eq!(at(PREVIEW_PAD + PREVIEW_ACCENT_W - 2, PREVIEW_H / 2), ACCENT);
        assert_eq!(at(PREVIEW_PAD + PREVIEW_ACCENT_W + 2, PREVIEW_H / 2), surface, "{mode}: it ends at 48 px, with no stroke of its own");
        assert_eq!(at(PREVIEW_PAD + 1, PREVIEW_H / 2), ACCENT, "{mode}: no border at its left edge");
        assert_eq!(at(PREVIEW_PAD - 2, PREVIEW_H / 2), surface, "{mode}: nothing outside it");
        // one border: the outermost row is the edge_definition stroke at its alpha; the row inside it is the surface again (no second ring)
        let edge = sankasi_toolkit::anim::mix(surface, t.token("edge_definition").unwrap_or(t.fg), a);
        let near = |p: [u8; 3], q: [u8; 3]| p.iter().zip(q).all(|(x, y)| (*x as i32 - y as i32).abs() <= 3);
        assert!(near(at(W / 2, 0), edge), "{mode}: the 1 px border {:?} vs {edge:?}", at(W / 2, 0));
        assert!(near(at(W / 2, 1), surface) && near(at(W / 2, 2), surface) && near(at(W / 2, 3), surface), "{mode}: no inner border");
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
        // upper half is dark, lower half is light (horizontal split)
        assert!(near(at(W / 2, 4), d.token("surface").unwrap_or(d.panel)), "x{scale}: upper half is dark");
        assert!(near(at(W / 2, PREVIEW_H - 4), l.token("surface").unwrap_or(l.panel)), "x{scale}: lower half is light");
        // both halves span the full width (not a diagonal)
        assert!(near(at(4, PREVIEW_H / 4), d.token("surface").unwrap_or(d.panel)), "x{scale}: upper-left is dark");
        assert!(near(at(W - 4, PREVIEW_H / 4), d.token("surface").unwrap_or(d.panel)), "x{scale}: upper-right is dark");
        assert!(near(at(4, PREVIEW_H * 3 / 4), l.token("surface").unwrap_or(l.panel)), "x{scale}: lower-left is light");
        assert!(near(at(W - 4, PREVIEW_H * 3 / 4), l.token("surface").unwrap_or(l.panel)), "x{scale}: lower-right is light");
        // the divider at mid-height differs from both halves
        let mid = PREVIEW_H / 2;
        let divider = at(W / 2, mid);
        assert!(!near(divider, at(W / 2, mid - 6)), "x{scale}: the divider row is not the upper half");
        assert!(!near(divider, at(W / 2, mid + 6)), "x{scale}: the divider row is not the lower half");
        // the divider runs the full width, level
        assert_eq!(at(14, mid), at(W - 14, mid), "x{scale}: the divider runs the full width");
    }
}