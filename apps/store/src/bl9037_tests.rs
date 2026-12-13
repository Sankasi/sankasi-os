//! BL9037 (defect/store-loop66-glass-header, loop 66 12-store-grid.png): the Store's header (the title row with the page name, the last-updated text and
//! Refresh / Repositories / Show system apps, and the 8 px band under it) was an opaque charcoal strip across the glass window. In the glass frame it is
//! now the root key, so it is transparent over the content columns (the compositor frosts it and the wallpaper shows) and its text stays opaque.
use crate::state::StoreState;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl9037_the_header_is_glass_not_a_dark_strip() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for theme in [Theme::dark(), Theme::light()] {
            let mut s = StoreState::new_for_test();
            s.discover_all = false;
            s.catalog_status.fetched_at = Some(std::time::SystemTime::now());
            let mut font = FontCache::new(13.0);
            let title_h = crate::ui_titlebar::TITLE_H as u32;
            let mut renderer = Renderer::new(w, h - title_h);
            let (mut full, mut white) = (Renderer::new(w, h), Renderer::new(1, 1));
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut full, &mut white, &theme, |b, t| {
                crate::draw_frame(&mut renderer, t, &mut font, &s);
                crate::compose(b, &renderer, t, &mut font, &s, sankasi_toolkit::titlebar::Buttons::default());
            });
            let alpha = |x: u32, y: u32| argb[(y * w + x) as usize] >> 24;
            // bare header pixels over the content columns, in the title row and in the band under it
            let bare_row = (240..w - 400).step_by(8).filter(|&x| alpha(x, 3) == 0).count();
            let bare_band = (240..w - 20).step_by(8).filter(|&x| alpha(x, title_h + 3) < 24).count();
            let total_row = ((w - 400 - 240) / 8) as usize;
            assert!(bare_row * 10 > total_row * 8, "{w}x{h} dark={}: the title row is transparent over the content ({bare_row}/{total_row})", theme.dark);
            assert!(bare_band * 10 > ((w - 260) / 8) as usize * 8, "{w}x{h} dark={}: the band under it is (almost) transparent, bar the hero\'s soft shadow ({bare_band})", theme.dark);
            // the header's text is drawn opaque: some pixel of the row, right of the sidebar, has alpha 255
            let opaque = (crate::browse_model::content_x() as u32..w).filter(|&x| (6..22).any(|y| alpha(x, y) == 255)).count();
            assert!(opaque > 40, "{w}x{h} dark={}: the header text and pills are drawn ({opaque} columns)", theme.dark);
        }
    }
}
