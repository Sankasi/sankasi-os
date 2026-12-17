//! BL5292 (11-terminal, loop 62): the terminal body is a rounded glass card with clear gutters, the BL5590 liquid edge and a soft top light;
//! the split controls sit right after the + button instead of at the window's far right. Rendered through the production painter, in both themes.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use std::time::Instant;

const K: i32 = 2;
const KEY: [u8; 3] = [255, 255, 255];

fn at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize])
}

fn frame(theme: &Theme) -> Renderer {
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    tabs.new_tab(&config);
    sankasi_toolkit::window_focus::set_glass_key(Some(KEY));
    let mut buf = Renderer::new_scaled(900, 508, 2);
    draw_frame_hover(&mut buf, theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
    sankasi_toolkit::window_focus::set_glass_key(None);
    buf
}

#[test]
fn bl5292_the_body_is_a_rounded_card_with_clear_gutters_and_a_top_light() {
    for theme in [Theme::dark(), Theme::light()] {
        let buf = frame(&theme);
        let (cx, cy, cw, ch) = terminal_card_rect(900, 508);
        let _ = (cx, cw, ch);
        // BL5292 loop #74: the body is one glass material from the first text row to the card's bottom edge — the review's "wallpaper gutters
        // break enclosure continuity": the console's separately rounded inset is gone, the body runs to the card edge (BL9041's 12 px clear
        // gutter to the window edge stays). The wash is the Obsidian tint at its share over the white key (the frost shows through the rest)
        let want_at = |y: i32| crate::term::TerminalState::lay_wash(KEY, y, crate::tabs::grid_top() as i32, 508 - 1);
        assert_eq!(at(&buf, 6 * K, 300 * K), KEY, "dark={} the side margin is clear glass", theme.dark);
        assert_eq!(at(&buf, 450 * K, (508 - 6) * K), KEY, "dark={}: the owner's 12 px clear gutter at the bottom edge stays (BL9041)", theme.dark);
        // (the body's wash now runs from under the strip straight to the window's bottom edge, so it reaches there)
        // (the very last row carries the enclosure's bottom shadow; the wash reaches the row just above it)
        // the light look's canvas is the white key itself: there the wash row equals the key, so only the dark look probes it
        if theme.dark {
            // probed 20 logical rows above the bottom: the last rows carry the enclosure's bottom shadow
        assert_eq!(at(&buf, 450 * K, (508 - 20) * K), want_at(508 - 20), "dark={}: the body's wash runs to the window's bottom edge", theme.dark);
        let dark = TerminalState::body_wash_alpha(508 - 20, crate::tabs::grid_top() as i32, crate::TERMINAL_CARD_BOTTOM);
        assert!(dark >= 0.60 && dark < 1.0 && at(&buf, 450 * K, (508 - 20) * K) != KEY, "the dense end of the wash is dense glass, not a slab: {dark:.2}");
        }
        // the body is the wash inside the card
        let body = at(&buf, 450 * K, (cy + 200) * K);
        assert_eq!(body, want_at(cy + 200), "BL5292 loop #74: the card body is the tinted glass wash");
        assert!(body != KEY, "the body is not the clear key: it carries a wash");
        // BL5292 loop 2026-12-15-0051: the 56-row top light is GONE — on the solid
        // card it read as a bright horizontal seam. The body just under the top edge
        // must equal the body colour (no fading white wash lifts it).
        let lum = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32;
        if theme.dark {
            // loop #78: the row under the top edge IS the body's wash at its row (no fading white lift) and is darker than the clear key —
            // the gradient's first rows are dense (WASH_TOP), so two different rows need not match in luminance any more.
            assert_eq!(at(&buf, 450 * K, (cy + 6) * K), want_at(cy + 6), "BL5292: the row under the top edge is the body's wash");
            assert!(lum(at(&buf, 450 * K, (cy + 6) * K)) < lum(KEY), "BL5292: no top-light seam under the card's top edge");
        }
        let _ = cw;
    }
}

#[test]
fn bl5292_the_split_controls_sit_right_after_the_new_tab_button() {
    for theme in [Theme::dark(), Theme::light()] {
        let config = TermConfig::default();
        let mut tabs = TabManager::new_with_size(&config, 1900, 508);
        tabs.new_tab(&config);
        sankasi_toolkit::window_focus::set_glass_key(Some(KEY));
        let mut buf = Renderer::new_scaled(1900, 508, 1);
        draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, Instant::now());
        sankasi_toolkit::window_focus::set_glass_key(None);
        let (nx, _, nw, _) = tabs.new_tab_rect(1900);
        let (sx, _, sw, _) = tabs::strip_button_rect(1900, tabs::StripButton::SplitStacked);
        let (px, _, _, _) = tabs::strip_button_rect(1900, tabs::StripButton::Split);
        tabs::set_split_anchor(None);
        let far_right = tabs::strip_button_rect(1900, tabs::StripButton::SplitStacked).0;
        assert!(sx >= nx + nw as i32, "the split controls are right of the + button, not on it: {sx} vs {nx}+{nw}");
        assert!(sx - (nx + nw as i32) <= 16, "dark={} the split controls are within 16 px of the + button: gap {}", theme.dark, sx - (nx + nw as i32));
        assert!(px >= sx + sw as i32, "the two split buttons do not overlap");
        assert!(far_right - sx > 1000, "they are nowhere near the window's far right any more ({far_right} vs {sx})");
    }
}
