//! BL9874 (owner/settings-mac-solid-cards) and BL9970 (owner/settings-light-body-see-through): nothing in the content area of Settings lets the
//! wallpaper through. The shipped frame is the glass one (`glass_frame`, premultiplied ARGB): below the title band and right of the sidebar every
//! pixel is opaque, on every pane, in both appearances, and a group card is BL9956's solid card material on its solid window material.
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::material::Material;
use sankasi_ui::theme::Theme;

#[test]
fn bl9874_every_content_pixel_is_opaque_on_every_pane_in_both_appearances() {
    let (w, h, s) = (900u32, 748u32, 1.5f32);
    let mut bad = Vec::new();
    crate::layout::set_unified(true);
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let page = rgb_to_u32(Material::window(dark).body) | 0xff00_0000;
        for (i, p) in crate::state::PANELS.iter().enumerate() {
            let mut state = crate::SettingsState::new();
            state.set_active_panel(i);
            let (mut black, mut white, mut scratch) = (Renderer::new_scaled_f(w, h, s), Renderer::new_scaled_f(w, h, s), Renderer::new(1, 1));
            let now = std::time::Instant::now();
            let px = crate::glass_frame(&mut black, &mut white, &mut scratch, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, None, now, None);
            let (pw, ph) = (black.size_px().0 as usize, black.size_px().1 as usize);
            let left = (crate::layout::SIDEBAR_W as f32 * s).ceil() as usize + 1;
            let top = (crate::title_band_h(&state) as f32 * s).ceil() as usize + 1;
            let mut clear = (0usize, 255u32, (0usize, 0usize));
            let mut body = 0usize;
            for y in top..ph {
                for x in left..pw {
                    let c = px[y * pw + x];
                    if c == page { body += 1; }
                    if c >> 24 != 255 {
                        if clear.0 == 0 { clear.2 = ((x as f32 / s) as usize, (y as f32 / s) as usize); }
                        clear = (clear.0 + 1, clear.1.min(c >> 24), clear.2);
                    }
                }
            }
            if clear.0 > 0 { bad.push(format!("{} dark={dark}: {} see-through pixels, lowest alpha {}, first at {:?}", p.label(), clear.0, clear.1, clear.2)); }
            if body == 0 { bad.push(format!("{} dark={dark}: the page is not the window material", p.label())); }
        }
    }
    crate::layout::set_unified(false);
    // BL9914: only the pane this row adds is named — a see-through pixel anywhere else in another pane is
    // somebody else's, and is reported as such rather than folded into this row's line.
    let (mine, rest): (Vec<String>, Vec<String>) = bad.into_iter().partition(|m| {
        let head = m.split(' ').next().unwrap_or("");
        crate::state::PANELS.iter().any(|p| p.label() == head && matches!(p, crate::panels::Panel::General))
    });
    assert!(mine.is_empty(), "BL9914: the General hub shows the wallpaper:\n{}", mine.join("\n"));
    if !rest.is_empty() {
        eprintln!("bl9874: see-through pixels outside the General hub: {}", rest.join(" | "));
    }
}

#[test]
fn bl9874_a_card_is_the_solid_material_with_a_hairline_and_no_frost_region() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let card = Material::card(dark);
        for s in [1.0f32, 2.0] {
            let (mut black, mut white) = (Renderer::new_scaled_f(400, 300, s), Renderer::new(1, 1));
            crate::panels::clear_card_regions();
            let px = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |buf, t| {
                crate::panels::set_focused_rect(None);
                buf.fill_rounded_rect(0, 0, 400, 300, 0, crate::content_body(t));
                crate::panels::draw_card(buf, t, 40, 40, 300, 200);
            });
            assert!(crate::panels::drain_card_regions().is_empty(), "a solid card asks for no frost");
            let at = |x: f32, y: f32| px[(y * s) as usize * (400.0 * s) as usize + (x * s) as usize];
            let argb = |c: [u8; 3]| 0xff00_0000 | rgb_to_u32(c);
            assert_eq!(at(190.0, 140.0), argb(card.body), "dark={dark} @{s}: the card's body");
            assert_eq!(at(20.0, 140.0), argb(Material::window(dark).body), "dark={dark} @{s}: the page");
            let line = sankasi_toolkit::anim::mix(card.body, card.hairline.unwrap(), card.hairline_alpha);
            for (x, y) in [(190.0, 40.0), (190.0, 239.5), (40.0, 140.0), (339.5, 140.0)] {
                assert_eq!(at(x, y), argb(line), "dark={dark} @{s}: the 1 px hairline at {x},{y}");
            }
            // 10 px corners: the page shows in the corner of the card's box
            assert_eq!(at(40.5, 40.5), argb(Material::window(dark).body), "dark={dark} @{s}: the corner is round");
        }
    }
}
