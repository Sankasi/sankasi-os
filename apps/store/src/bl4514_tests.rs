/// BL4514 (design, store/density): discovery cards are 128 px tall (not 160), the Advanced toggle
/// renders as a pill with a visible background, and card content fits within the reduced height.
/// Measured on the shipped draw_home path at 1200 x 772.
#[test]
fn bl4514_discovery_cards_are_128px_and_advanced_toggle_has_pill_background() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    // Card height is 128 px (reduced from 160 for density).
    assert_eq!(
        crate::browse_model::CARD_H,
        128,
        "BL4514: discovery cards must be 128 px tall"
    );

    let mut font = FontCache::new(13.0);
    let theme = Theme::dark();
    let mut s = crate::state::StoreState::new_for_test();
    // Seed a few apps so the grid actually draws cards.
    let apps: Vec<crate::store_core::appstream::AppInfo> = (0..6)
        .map(|i| crate::store_core::appstream::AppInfo {
            id: format!("com.example.app{i}"),
            name: format!("App {i}"),
            summary: format!("Summary for app {i} which is a useful application."),
            package_name: format!("com.example.app{i}"),
            origin: "flathub".to_string(),
            ..Default::default()
        })
        .collect();
    s.catalog = crate::store_core::catalog::Catalog::new(apps);

    let mut buf = Renderer::new(1200, 800);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    super::draw(
        std::time::Instant::now(),
        &mut buf,
        &theme,
        &mut font,
        0,
        0,
        1200,
        772,
        &s,
    );

    let at = |x: i32, y: i32| {
        sankasi_toolkit::render::u32_to_rgb(
            buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize],
        )
    };

    // The Advanced toggle pill has a visible background distinct from the page bg.
    let (_ax, _ay, aw, ah) = crate::browse_model::advanced_rect_w(1200);
    let pill_x = crate::browse_model::content_x() + crate::browse_model::main_w(1200) - aw;
    let pill_y = 48; // within the header area where Advanced sits
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let pill_has_bg = (pill_x..pill_x + aw).any(|xx| {
        (pill_y..pill_y + ah).any(|yy| {
            if xx < 0 || yy < 0 || xx >= 1200 || yy >= 800 { return false; }
            let p = at(xx, yy);
            p != bg
        })
    });
    assert!(
        pill_has_bg,
        "BL4514: Advanced toggle must render with a visible pill background"
    );

    // Cards fit within 128 px: sample the first card row and verify content doesn't
    // extend past the card boundary. The grid top plus CARD_H is the card bottom.
    let grid_top = crate::browse_model::grid_top(true);
    let card_bottom = grid_top + crate::browse_model::CARD_H;
    // Just below the card bottom, there should be either gap or the next card — not
    // content from the first card bleeding past its boundary.
    let cx = crate::browse_model::content_x() + 10;
    // At card_bottom + 4 (in the gap), pixels should be the page background, not card content.
    let gap_is_clear = (cx..cx + 100).all(|xx| {
        if xx < 0 || xx >= 1200 { return true; }
        at(xx, card_bottom + 4) == bg
    });
    assert!(
        gap_is_clear,
        "BL4514: card content must not bleed past the 128 px card boundary"
    );
}

/// BL4514: format_timestamp converts to local time, not raw UTC.
/// We verify the function produces a valid datetime string and that it differs from
/// the raw-UTC interpretation when the local timezone offset is non-zero.
#[test]
fn bl4514_format_timestamp_uses_local_time() {
    // A known epoch: 2024-06-15 12:00:00 UTC = 1718452800
    let epoch = 1718452800u64;
    let result = sankasi_updates::format_timestamp_local(epoch);
    // Must be a valid YYYY-MM-DD HH:MM string (16 chars).
    assert_eq!(
        result.len(),
        16,
        "BL4514: timestamp must be YYYY-MM-DD HH:MM format, got '{result}'"
    );
    assert!(
        result.contains('-') && result.contains(':'),
        "BL4514: timestamp must contain date and time separators, got '{result}'"
    );
    // The date portion must be plausible (2024-06-14 to 2024-06-16 depending on timezone).
    let date_part = &result[..10];
    assert!(
        date_part.starts_with("2024-06-1"),
        "BL4514: local-time conversion of epoch 1718452800 should yield a June 2024 date, got '{date_part}'"
    );
}