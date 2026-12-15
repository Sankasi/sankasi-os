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
        let want = crate::term::TerminalState::body_solid(&theme); // BL9810: solid body
        let _ = want;
        // the side and bottom gutters are the window's own glass (the key: transparent in the presented frame), not the wash
        // design card-glass spec §2.1 (BL9041): the gutters are 12 px; the probes sit inside them
        assert_eq!(at(&buf, 6 * K, 300 * K), KEY, "dark={} the left gutter is clear (12px, design §2.1)", theme.dark);
        assert_eq!(at(&buf, 450 * K, (cy + ch as i32 + 6) * K), KEY, "the bottom gutter is clear (12px, design §2.1)");
        // the card's corner is rounded away
        assert_eq!(at(&buf, (cx + 1) * K, (cy + 1) * K), KEY, "the card's top-left corner is rounded (a rectangular slab would paint it)");
        // the body is the wash inside the card
        let body = at(&buf, 450 * K, (cy + 200) * K);
        assert_eq!(body, want, "BL9810: the card body is the SOLID body colour");
        // BL5292 loop 2026-12-15-0051: the 56-row top light is GONE — on the solid
        // card it read as a bright horizontal seam. The body just under the top edge
        // must equal the body colour (no fading white wash lifts it).
        let lum = |c: [u8; 3]| c[0] as i32 + c[1] as i32 + c[2] as i32;
        if theme.dark {
            assert_eq!(lum(at(&buf, 450 * K, (cy + 6) * K)), lum(body), "BL5292: no top-light seam under the card's top edge");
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
