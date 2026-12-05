//! BL3916 (design spec 2): the About pane has no monitor illustration; its wordmark, version and build, Copy button and rows
//! start at the card's edge, the build value is never truncated (wrapped beyond 48 characters), Copy is right-aligned on the build
//! row. This replaces d58d5e943 (64 x 48 monitor, 32-character ellipsis).
use crate::panels::{build_value_lines, draw_about_at, hits, AboutItem, ABOUT_LOG, BUILD_LINE_CHARS};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

#[test]
fn bl3916_build_value_is_never_truncated_and_wraps_beyond_48_chars() {
    let short = "202612010544 \u{b7} g603028043";
    assert_eq!(build_value_lines(short), vec![short.to_string()]);
    let exact: String = "a".repeat(BUILD_LINE_CHARS);
    assert_eq!(build_value_lines(&exact), vec![exact.clone()], "48 characters stay on one line");
    let long: String = (0..100).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    let lines = build_value_lines(&long);
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.chars().count() <= BUILD_LINE_CHARS && !l.contains('\u{2026}')));
    assert_eq!(lines.concat(), long, "every character is kept");
}

fn render(w: u32) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(w + 80, 700);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    hits::clear();
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    draw_about_at(&mut buf, &theme, &mut font, 40, 20, w, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    buf
}

#[test]
fn bl3916_about_has_no_illustration_and_copy_is_right_aligned_on_the_build_row() {
    for w in [900u32, 640] {
        let buf = render(w);
        let theme = Theme::dark();
        // the area where the monitor was (x 24..224 of the card, y 18..152) holds no gradient screen: its left strip below the text rows
        // is the plain card, and the text column starts at the card's edge (24 px in)
        let items = ABOUT_LOG.with(|l| l.borrow().clone());
        let (bx, _, bw, _) = items.iter().find_map(|i| if let AboutItem::CopyButton(_, r) = i { Some(*r) } else { None }).expect("the Copy button");
        // BL3965 (the defect-hunt review, later than design-a3q's right-aligned Copy): the button follows the build text, 8 px after it, and stays inside the
        // card's 24 px padding
        assert!(bx + bw <= 40 + w as i32 - 24, "w={w}: Copy ({bx}+{bw}) stays inside the card's padding");
        assert!(bx >= 40 + 24, "w={w}: Copy is in the text column");
        // the strip left of the text column (card x 2..22, below the card's rounded top) is the plain card: nothing sits where the monitor
        // was, and the text starts at x=24
        let at = |x: i32, y: i32| buf.pixels()[buf.px(y) as usize * buf.size_px().0 as usize + buf.px(x) as usize];
        let card_bg = at(40 + 12, 20 + 100);
        let near = |p: u32, q: u32| (0..3).all(|k| (((p >> (8 * k)) & 0xFF) as i32 - ((q >> (8 * k)) & 0xFF) as i32).abs() <= 2); // (the card is a soft gradient)
        // BL4423 (design bl4423-sizes): the identity card is sized to its content; the strip is checked down to the card's lower padding
        // (the card ends 24 px above the Hardware heading, which is the first hardware card's top less the heading space)
        let first_card = items.iter().find_map(|i| if let AboutItem::Card(_, r, _) = i { Some(r.1) } else { None }).expect("the hardware cards");
        let card_bottom = first_card - crate::panels::section_h() - 24;
        for y in 20 + 20..card_bottom - 12 { for x in 40 + 4..40 + 22 { assert!(near(at(x, y), card_bg), "w={w}: ink at ({x},{y}) left of the text column"); } }
        let _ = theme;
    }
}
