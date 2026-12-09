//! BL4189 (design review 2 Dec): Terminal tab is a pill with all corners rounded, not a rectangle with only
//! top-rounded corners. BL4922 (liquid-glass.md): the pill is a full capsule — radius = height / 2 = 14 px.
use super::*;

/// BL4189: render the shipped tab bar at 900x508 scale 2 and verify the active tab's
/// bottom-left corner pixel is NOT the tab fill colour (proving it is rounded, not square).
#[test]
fn bl4189_tab_bottom_corner_is_rounded_not_square() {
    let theme = Theme::dark();
    let config = TermConfig::default();
    let mut tabs = TabManager::new_with_size(&config, 900, 508);
    tabs.new_tab(&config);
    // Advance time so the active-tab cross-fade completes (weight = 1.0).
    let now = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let mut buf = Renderer::new_scaled(900, 508, 2);
    draw_frame_hover(&mut buf, &theme, &mut FontCache::new(13.0), &tabs, None, now);

    let (pw, _ph) = buf.size_px();
    let pixels = buf.pixels();
    let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));

    // The tab strip sits at TAB_TOP (logical y = 4). At scale 2, the tab's bottom edge
    // in physical pixels is at (TAB_TOP + TAB_H) * 2 = (4 + 28) * 2 = 64.
    // The bottom-left corner of the first tab starts near x = 0 (physical).
    // If the corner were square, the pixel at (2, 63) would be the tab fill.
    // With radius 10, that corner pixel should be background (or anti-aliased), not solid fill.
    let tab_bottom_y = ((titlerow::TAB_TOP + tabs::TAB_H as i32) as usize) * 2 - 1; // 63
    let tab_left_x = 2usize; // just inside the left edge at scale 2

    let corner_px = pixels[tab_bottom_y * pw as usize + tab_left_x];
    // The corner pixel must NOT be fully opaque non-background — a square corner would be
    // the tab fill colour at full alpha. A rounded corner is either bg or semi-transparent.
    assert!(
        corner_px == bg || (corner_px >> 24) < 255,
        "BL4189: tab bottom-left corner pixel at ({}, {}) is {:#010x}, expected bg or semi-transparent (pill radius 10)",
        tab_left_x, tab_bottom_y, corner_px
    );
}

/// BL4922 (liquid-glass.md): source assertion — TAB_RADIUS is a capsule (height / 2 = 14).
#[test]
fn bl4922_tab_radius_is_a_capsule() {
    assert_eq!(
        tabs::TAB_RADIUS, tabs::TAB_H / 2,
        "BL4922: TAB_RADIUS must be height / 2 (full capsule per liquid-glass.md)"
    );
}

/// BL4189: source assertion — draw_tab uses fill_round (all corners), not fill_top_rounded.
#[test]
fn bl4189_draw_tab_uses_fill_round_not_top_rounded() {
    let src = include_str!("titlerow.rs");
    // Find the draw_tab function body.
    let fn_start = src.find("fn draw_tab(").expect("must find draw_tab function");
    let fn_body = &src[fn_start..];
    // The tab fill call must use fill_round, not fill_top_rounded.
    assert!(
        fn_body.contains("fill_round(buf,"),
        "BL4189: draw_tab must use fill_round for pill shape on all corners"
    );
    // Verify no fill_top_rounded call remains in draw_tab for the tab body fill.
    // (fill_top_rounded may still be used for shadows or other elements above draw_tab.)
    let tab_fill_line = fn_body.lines()
        .find(|l| l.contains("body_w") && l.contains("TAB_RADIUS"))
        .expect("must find the tab fill line using body_w and TAB_RADIUS");
    assert!(
        tab_fill_line.contains("fill_round"),
        "BL4189: tab body fill line must use fill_round, got: {}",
        tab_fill_line.trim()
    );
}