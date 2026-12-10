//! BL5042 (loop16/glass-settings-host, P0): the Settings window host's three layers on the shared
//! Liquid Glass material (BL4916 API via BL4443's `window_focus::glass_tint` backing table, no
//! per-surface copies): the sidebar is its own glass layer at the `BACKING_SIDEBAR` strength, the
//! title-row header a calmer band at `BACKING_BAND`, and the Reset footer already uses the shared
//! band tint. Measured on the shipped `glass_frame` path: the sidebar tint and the header band
//! carry real alpha (the black and white passes differ there) while the page background stays
//! alpha 0, and the sidebar's tint is stronger than the header's band, so the layers read as
//! distinct.
#[test]
fn bl5042_settings_glass_layers_sidebar_header_footer_have_distinct_shared_backings() {
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let state = crate::SettingsState::new();
    let (mut black, mut white, mut scratch) = (
        Renderer::new(1280, 800),
        Renderer::new(1280, 800),
        Renderer::new(1, 1),
    );
    let now = std::time::Instant::now();
    // The unified title row is where the glass header band draws (BL5042); the shipped
    // window sets it when the compositor supports a unified titlebar (layout::set_unified).
    crate::layout::set_unified(true);
    let f = crate::glass_frame(
        &mut black,
        &mut white,
        &mut scratch,
        &theme,
        &mut font,
        &mut icons,
        &state,
        None,
        now,
        None,
    );
    crate::layout::set_unified(false);
    let alpha = |p: u32| p >> 24;
    let at = |x: u32, y: u32| f[(y * 1280 + x) as usize];

    // BL5085 (loop22/settings-footer-clearance): the page is no longer bare acrylic - the
    // content plane is now its own faint glass layer at the shared BACKING_CONTENT strength
    // (a real translucent layer between the sidebar and the grouped cards), so the probe
    // point in the content half carries that layer's alpha. The BL5042 layers themselves
    // (sidebar, header band, footer band, their relative weights) are unchanged.
    let plane_alpha = alpha(at(1270, 400));
    assert!(
        plane_alpha > 0 && plane_alpha < 255,
        "BL5085: the content plane must be a translucent glass layer, not bare acrylic or matte (alpha {plane_alpha})"
    );

    // The sidebar layer carries the shared sidebar backing: real alpha (the two passes differ) over
    // the acrylic column, and stronger than the header band's.
    let side_alpha = alpha(at(120, 400));
    assert!(
        side_alpha > 0 && side_alpha < 255,
        "BL5042: the sidebar glass layer must be translucent, not clear or opaque (alpha {side_alpha})"
    );

    // The title row's header band over the content half carries the shared band backing (real alpha).
    let header_alpha = alpha(at(1100, 10));
    assert!(
        header_alpha > 0 && header_alpha < 255,
        "BL5042: the title-row header band must be a translucent glass layer (alpha {header_alpha})"
    );

    // Distinct layers: the sidebar backing (BACKING_SIDEBAR 0.28) is stronger than the header band's
    // (BACKING_BAND 0.22), so the sidebar reads as the heavier layer over the same material.
    assert!(
        side_alpha > header_alpha,
        "BL5042: the sidebar layer ({side_alpha}) must be heavier than the header band ({header_alpha})"
    );

    // The footer band (a pane with a Reset footer) uses the same shared tint: the Keyboard pane has one;
    // its band sits in the bottom 44 px of the content half and carries band-strength alpha.
    let footer_alpha = alpha(at(1100, 790));
    assert!(
        footer_alpha == header_alpha,
        "BL5042: the footer band and the header band share one backing strength ({footer_alpha} vs {header_alpha})"
    );
}
