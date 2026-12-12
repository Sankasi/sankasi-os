//! BL5292 (defect/11-terminal, 2026-12-11-1732 review): the tab strip, the split controls and the body are one frosted material, and the two
//! split buttons are one joined glass capsule, not detached bordered tiles. Rendered through the shipped painters (draw_frame_hover on the
//! glass pass, draw_strip_buttons_in).
use super::*;

/// The joined capsule spans both split buttons (so the gap between them is inside it) and sits inside the strip, 28 px tall.
#[test]
fn bl5292_split_buttons_are_one_joined_capsule() {
    for w in [900u32, 1280] {
        let bar_h = tabs::tab_bar_h();
        let (gx, gy, gw, gh) = split_group_rect(w, bar_h);
        let (sx, _, _, _) = tabs::strip_button_rect_in(w, tabs::StripButton::SplitStacked, bar_h);
        let (px, _, pw, _) = tabs::strip_button_rect_in(w, tabs::StripButton::Split, bar_h);
        assert!(gx <= sx + 2 && gx + gw as i32 >= px + pw as i32 - 2, "the capsule covers both buttons");
        assert_eq!(gh, 28);
        assert!(gy >= 0 && gy + gh as i32 <= bar_h as i32, "inside the strip");
        let gap_x = sx + tabs::STRIP_BTN as i32 + 1; // between the two 32 px targets
        assert!(gap_x > gx && gap_x < gx + gw as i32, "the gap between the buttons is inside the one capsule");
    }
}

/// Drawn: the capsule body is continuous across the gap (the pixel in the gap is lit like the halves), with a lit upper rim.
#[test]
fn bl5292_the_joined_capsule_is_continuous_and_has_a_lit_rim() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let config = TermConfig::default();
    let tabs = TabManager::new(&config);
    let w = 900u32;
    let bar_h = tabs::tab_bar_h();
    let mut buf = Renderer::new(w, bar_h);
    let bg = [20u8, 22, 28];
    buf.clear(bg);
    draw_strip_buttons_in(&mut buf, &theme, &mut font, &tabs, bg, bar_h);
    let (gx, gy, gw, gh) = split_group_rect(w, bar_h);
    let px = |x: i32, y: i32| buf.pixels()[(y as u32 * w + x as u32) as usize] & 0x00FF_FFFF;
    let bgp = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
    let (sx, _, _, _) = tabs::strip_button_rect_in(w, tabs::StripButton::SplitStacked, bar_h);
    let gap = px(sx + tabs::STRIP_BTN as i32 + 1, gy + 6);
    let left = px(gx + 5, gy + gh as i32 - 5);
    assert_ne!(gap, bgp, "the gap between the halves is capsule body");
    assert_ne!(left, bgp, "the half is capsule body");
    let lum = |p: u32| ((p >> 16) & 0xFF) + ((p >> 8) & 0xFF) + (p & 0xFF);
    let rim = (gx + gw as i32 / 4..gx + gw as i32 * 3 / 4).map(|x| lum(px(x, gy))).max().unwrap();
    assert!(rim > lum(gap), "the upper rim ({rim}) is lighter than the body ({})", lum(gap));
    // outside the capsule nothing is drawn
    assert_eq!(px(gx - 8, gy + gh as i32 / 2), bgp);
}

/// On the glass pass the tab strip is frosted like the body (translucent, not an opaque slab) and the body stays dense enough to read.
#[test]
fn bl5292_the_strip_and_the_body_are_both_frosted_on_the_glass_pass() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let config = TermConfig::default();
    let tabs = TabManager::new(&config);
    let (mut black, mut white) = (Renderer::new(1280, 800), Renderer::new(1, 1));
    let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| draw_frame_hover(b, t, &mut font, &tabs, None, std::time::Instant::now()));
    let a = |x: usize, y: usize| frame[y * 1280 + x] >> 24;
    let strip = a(700, 6);
    let body = a(640, 400);
    assert!((100..235).contains(&strip), "the strip is frosted glass, alpha {strip}");
    assert!((100..235).contains(&body), "the body is dense frosted glass, alpha {body}");
    assert!(body >= (BACKING_TERMINAL_CANVAS * 255.0) as u32 - 6, "the body stays dense for dense output, alpha {body}");
}
