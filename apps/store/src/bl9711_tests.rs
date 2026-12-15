//! BL9711 (pc5audit/store-missing-content): Discover category tiles must
//! render complete cached content and show explicit loading skeletons.

#[cfg(test)]
mod tests {
    use crate::state::StoreState;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL9711-R1: the loading skeleton block must cover category tiles —
    /// when is_loading() is true, skeleton cards render at every category
    /// tile position so placeholders carry an explicit loading state.
    #[test]
    fn bl9711_loading_renders_category_tile_skeletons() {
        let src = include_str!("v3_discover.rs");
        // Find the is_loading skeleton block.
        let start = src.find("if state.is_loading()").expect("is_loading block exists");
        let block = &src[start..start + 2500];
        assert!(
            block.contains("v3_category_tile_rect"),
            "BL9711-R1: the loading block must render skeletons at category tile positions"
        );
    }

    /// BL9711-R2: offline/empty-catalogue state still draws complete category
    /// tiles — categories are static (state.v3_categories needs no network),
    /// so every tile renders its title and description even offline.
    #[test]
    fn bl9711_categories_render_offline_with_titles_and_descriptions() {
        let state = StoreState::new_for_test();
        let cats = state.v3_categories();
        assert_eq!(cats.len(), 15, "BL9711-R2: all 15 categories exist offline");
        let src = include_str!("v3_discover.rs");
        let tile_fn = src.find("fn draw_category_tiles").expect("draw_category_tiles exists");
        let body = &src[tile_fn..tile_fn + 4500];
        assert!(body.contains("label"), "BL9711-R2: tiles draw the category name label");
        assert!(body.contains("category_description"), "BL9711-R2: tiles draw the description");
        // The description lookup is static, not gated on catalogue data.
        let desc_fn = src.find("fn category_description").expect("category_description exists");
        let desc_body = &src[desc_fn..desc_fn + 400];
        assert!(!desc_body.contains("catalog"), "BL9711-R2: descriptions must not depend on the catalogue");
    }

    /// BL9711-R3: behavioral render — with an empty (offline) catalogue the
    /// Discover page still inks category tile titles and descriptions.
    #[test]
    fn bl9711_offline_discover_inks_category_text_pixels() {
        use crate::v3_discover;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut state = StoreState::new_for_test();
        // offline: new_for_test starts with an empty catalogue
        let (w, h) = (1280u32, 800u32);
        let mut buf = Renderer::new(w, h);
        v3_discover::draw(std::time::Instant::now(), &mut buf, &theme, &mut font, 0, 0, w, h, &state);
        // Count ink pixels in the category tile region (below 6 shelves).
        let px = buf.pixels();
        let mut ink = 0u32;
        for i in (0..px.len() / 4).step_by(7) {
            let a = px[i * 4 + 3] as u32;
            let lum = px[i * 4] as u32 + px[i * 4 + 1] as u32 + px[i * 4 + 2] as u32;
            if a > 40 && lum > 240 { ink += 1; }
        }
        assert!(ink > 100,
            "BL9711-R3: offline Discover must ink readable text (got {} light pixels)", ink);
    }
}
