//! BL3004: Store app shows persistent offline banner at top of content area
//! when network unavailable: 40 px height, `surface` background, 18 px wifi-off
//! icon `text_muted` left, "You're offline. Showing cached content." `body`
//! `text_secondary`, Retry button `text_action` right; banner dismissible via ×
//! but reappears on next refresh if still offline; cached content marked with
//! subtle "Cached" badge `caption` `text_muted` top-right of each card.
//!
//! Test: verify offline banner module exists with correct constants, draw
//! function returns hit rects, cached badge renders, and source assertions
//! verify integration in draw_frame and draw_card_at.

/// BL3004 (BL3469: 36 px): offline_banner module exports BANNER_H = 36.
#[test]
fn bl3004_banner_height_constant_is_40() {
    assert_eq!(sankasi_store::offline_banner::BANNER_H, 36, "BL3469: the banner is 36 px");
}

/// BL3004: draw returns retry and close button hit rects.
#[test]
fn bl3004_draw_returns_button_hit_rects() {
    use sankasi_store::offline_banner;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1200, 800);
    let (retry, close) = offline_banner::draw(&mut buf, &theme, &mut font, 200, 1200, Some(60), 1.0);
    assert!(retry.is_some(), "BL3004: retry button rect must be returned");
    assert!(close.is_some(), "BL3004: close button rect must be returned");
    let (rx, ry, rw, rh) = retry.unwrap();
    assert!(rx >= 200, "BL3004: retry button must be within content area");
    assert_eq!(rw, 64, "BL3004: retry button width");
    assert_eq!(rh, 28, "BL3004: retry button height");
    assert!(ry >= 0 && ry < 36, "BL3004: retry button within banner height");
    let (cx, _cy, cw, ch) = close.unwrap();
    assert_eq!(cw, 24, "BL3004: close button size");
    assert_eq!(ch, 24, "BL3004: close button size");
    assert!(cx > rx, "BL3004: close button right of retry");
}

/// BL3004: draw_cached_badge renders visible pixels at card top-right.
#[test]
fn bl3004_cached_badge_renders_visible_pixels() {
    use sankasi_store::offline_banner;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(400, 200);
    let bg = theme.token("raised").unwrap_or([40, 40, 40]);
    let bg_px: u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
    buf.clear(bg);
    offline_banner::draw_cached_badge(&mut buf, &theme, &mut font, 10, 10, 380);
    let (w, _) = buf.size();
    let mut ink = 0u32;
    for y in 10..30 {
        for x in 300..390 {
            if buf.pixels()[(y as u32 * w + x as u32) as usize] != bg_px {
                ink += 1;
            }
        }
    }
    assert!(ink > 20, "BL3004: cached badge must render visible pixels, got {}", ink);
}

/// BL3004: draw_frame shows offline banner when is_offline() and not dismissed.
#[test]
fn bl3004_draw_frame_shows_banner_when_offline_not_dismissed() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("show_offline_banner") && src.contains("offline_banner::draw"),
        "BL3004: draw_frame must draw offline banner when offline and not dismissed"
    );
}

/// BL3004: draw_frame falls back to full-page offline state only when no cached catalogue.
#[test]
fn bl3004_draw_frame_falls_back_to_full_page_when_no_cache() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("state.offline_no_cache()") && src.contains("draw_offline_state"),
        "BL3004: draw_frame must show full-page offline state only when no cached catalogue"
    );
}

/// BL3004: draw_card_at renders "Cached" badge when offline with cached content.
#[test]
fn bl3004_draw_card_at_renders_cached_badge_when_offline() {
    let src = include_str!("../src/ui_browse.rs");
    assert!(
        src.contains("offline_banner::draw_cached_badge")
            && src.contains("state.is_offline()"),
        "BL3004: draw_card_at must render Cached badge when offline with cached content"
    );
}

/// BL3004: click handler dismisses offline banner via close button.
#[test]
fn bl3004_click_handler_dismisses_offline_banner() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("offline_banner_dismissed.set(true)")
            && src.contains("show_offline_banner"),
        "BL3004: click handler must set offline_banner_dismissed on close button click"
    );
}

/// BL3004: StoreState has offline_banner_dismissed field.
#[test]
fn bl3004_store_state_has_dismiss_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub offline_banner_dismissed: std::cell::Cell<bool>"),
        "BL3004: StoreState must have offline_banner_dismissed field"
    );
}

/// BL3004: offline banner uses surface token for background per spec.
#[test]
fn bl3004_banner_uses_surface_background() {
    let src = include_str!("../src/offline_banner.rs");
    assert!(
        src.contains("theme.token(\"surface\")"),
        "BL3004: banner must use surface token for background"
    );
}

/// BL3004: offline banner message matches spec text.
#[test]
fn bl3004_banner_message_matches_spec() {
    let src = include_str!("../src/offline_banner.rs");
    assert!(
        src.contains("\"Offline\"") && src.contains("Last updated: "),
        "BL3469: the banner says Offline and how old the cache is (it replaced BL3004's message)"
    );
}

/// BL3004: cached badge uses muted colour per spec.
#[test]
fn bl3004_cached_badge_uses_muted_colour() {
    let src = include_str!("../src/offline_banner.rs");
    assert!(
        src.contains("draw_cached_badge") && src.contains("theme.token(\"mut\")"),
        "BL3004: cached badge must use text_muted colour"
    );
}