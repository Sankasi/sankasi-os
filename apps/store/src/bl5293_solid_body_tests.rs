//! BL5293 (review loop #90 and #117, top-10 #1; owner's solid rule of 15 Dec): the Store window is a solid body.
//! The presented frame carries no alpha hole — every pixel opaque — and the bands the glass matte used to key away
//! (the title row, the footer strip, the 48 px padding strip) are painted solid on both themes and in both
//! title-bar modes, so the desktop cannot show through the window as it did in 12-store-grid.png.

use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn home_state() -> StoreState {
    let mut s = StoreState::new_for_test();
    s.discover_all = false;
    s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
    s
}

/// The frame the loop presents, drawn through the shipped path: `draw_frame` into the content surface, `compose`
/// into the whole surface when the unified title row carries it.
fn presented(unified: bool, w: u32, h: u32, theme: &Theme, font: &mut FontCache, s: &StoreState) -> (Vec<u32>, u32, u32) {
    let title_h = crate::ui_titlebar::TITLE_H as u32;
    let mut renderer = Renderer::new(w, h.saturating_sub(title_h));
    crate::draw_frame(&mut renderer, theme, font, s);
    if unified {
        let mut full = Renderer::new(w, h);
        crate::compose(&mut full, &renderer, theme, font, s, sankasi_toolkit::titlebar::Buttons::default());
        (full.pixels().to_vec(), w, h)
    } else {
        (renderer.pixels().to_vec(), w, h.saturating_sub(title_h))
    }
}

#[test]
fn bl5293_the_presented_frame_carries_no_alpha_hole_and_the_bands_are_solid() {
    let (w, h) = (1280u32, 800u32);
    for theme in [Theme::dark(), Theme::light()] {
        let body = crate::bl9812_content_plane(&theme);
        let row = theme.token("panel").unwrap_or(theme.panel);
        for unified in [true, false] {
            let s = home_state();
            let mut font = FontCache::new(13.0);
            let (px, pw, ph) = presented(unified, w, h, &theme, &mut font, &s);
            // The presented buffer is XRGB (the alpha byte carries nothing; the compositor treats the frame as
            // opaque), so "solid" here means every band is painted with its solid colour — a glass frame keying a
            // band to the desktop would paint the key colour instead and fail these checks.
            let at = |x: u32, y: u32| -> [u8; 3] {
                let p = px[(y * pw + x) as usize];
                [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
            };
            let sidebar = crate::browse_model::V3_SIDEBAR_W as u32;
            let content_h = ph.saturating_sub(if unified { crate::ui_titlebar::TITLE_H as u32 } else { 0 });
            // the title row (unified only): a bare row of the row fill across the content column
            if unified {
                let bare = (sidebar + 8..pw - 8).step_by(4).filter(|&x| at(x, 1) == row).count();
                let total = ((pw - 8 - sidebar - 8) / 4) as usize;
                assert!(bare * 10 >= total * 8, "dark={dark}: the title row is {bare}/{total} px of its solid fill (a glass frame keyed it to the desktop)", dark = theme.dark);
            }
            // the footer strip (below its text baseline): the solid body, not the root fill
            let fy = content_h.saturating_sub(50);
            let bare = (4..pw - 4).step_by(4).filter(|&x| at(x, fy) == body).count();
            let total = ((pw - 8) / 4) as usize;
            assert!(bare * 10 >= total * 8, "dark={dark}: the footer strip is {bare}/{total} px of the solid body", dark = theme.dark);
            // the padding strip under the footer: the solid body to the bottom edge (the plane fill's new reach)
            let py = ph.saturating_sub(3);
            let bare = (sidebar + 8..pw - 8).step_by(4).filter(|&x| at(x, py) == body).count();
            let total = ((pw - 8 - sidebar - 8) / 4) as usize;
            assert!(bare * 10 >= total * 8, "dark={dark}: the padding strip is {bare}/{total} px of the solid body", dark = theme.dark);
        }
    }
}
