//! BL860: real Store frames must keep accessibility surfaces opaque.
use super::*;

#[test]
fn bl860_high_contrast_never_requests_translucent_sidebar_material() {
    for name in ["hc_dark", "hc_light"] {
        let theme = Theme::named(name);
        assert!(theme.hc);
        assert!(
            !theme.reduce_transparency,
            "exercise high contrast independently of the Reduce transparency flag"
        );
        assert!(
            !design::vibrancy_allowed(&theme),
            "{name}: high contrast must keep the sidebar opaque even without Reduce transparency"
        );
    }
}

#[test]
fn bl860_accessibility_sidebar_pixels_are_the_solid_surface_without_glass_lift() {
    for mut theme in [
        Theme::dark(),
        Theme::light(),
        Theme::named("hc_dark"),
        Theme::named("hc_light"),
    ] {
        theme.reduce_transparency = true;
        let state = StoreState::new_for_test();
        let mut renderer = Renderer::new(800, 600);
        draw_frame(&mut renderer, &theme, &mut FontCache::new(13.0), &state);
        let surface = theme.token("sidebar").unwrap_or(theme.bg);
        for y in [4, 400, 560] {
            assert_eq!(
                sankasi_toolkit::render::u32_to_rgb(renderer.pixels()[y * 800 + 5]),
                surface,
                "accessibility fallback must paint the actual flat sidebar surface, y={y}"
            );
        }
    }
}

#[test]
fn bl860_the_presented_frame_is_the_solid_body_in_both_titlebar_modes() {
    // BL5293 (owner's solid rule of 15 Dec; review loop #90 and #117 top-10 #1): the Store window is a solid body —
    // the loop declares no vibrancy region and presents the frame as opaque XRGB. Both title-bar modes therefore
    // carry the solid body in the content column: a glass frame keying a band to the desktop (12-store-grid.png)
    // would paint the key colour instead and fail this check.
    for unified in [false, true] {
        browse_model::set_unified(unified);
        let title_h = if unified { ui_titlebar::TITLE_H as u32 } else { 0 };
        for theme in [Theme::dark(), Theme::light(), Theme::named("hc_dark"), Theme::named("hc_light")] {
            let (w, h) = (800, 600);
            let state = StoreState::new_for_test();
            let mut font = FontCache::new(13.0);
            let mut renderer = Renderer::new_scaled_f(w, h - title_h, 1.0);
            draw_frame(&mut renderer, &theme, &mut font, &state);
            let (px, pw, ph) = if unified {
                let mut full = Renderer::new_scaled_f(w, h, 1.0);
                compose(&mut full, &renderer, &theme, &mut font, &state, sankasi_toolkit::titlebar::Buttons::default());
                let (pw, ph) = full.size_px();
                (full.pixels().to_vec(), pw, ph)
            } else {
                let (pw, ph) = renderer.size_px();
                (renderer.pixels().to_vec(), pw, ph)
            };
            let at = |x: u32, y: u32| -> [u8; 3] {
                let p = px[(y * pw + x) as usize];
                [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
            };
            let body = crate::bl9812_content_plane(&theme);
            let sidebar = crate::browse_model::V3_SIDEBAR_W as u32;
            // the content column's gutter is the solid body
            let gutter = (title_h + 40..ph.saturating_sub(60)).step_by(8).filter(|&y| at(sidebar + 3, y) == body).count();
            let total = ((ph.saturating_sub(60) - title_h - 40) / 8) as usize;
            assert!(gutter * 10 >= total * 9, "unified={unified} dark={}: the content gutter is {gutter}/{total} px of the solid body", theme.dark);
        }
    }
}

