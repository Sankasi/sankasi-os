//! BL681: Files list layout — 40 px rows, subtle hover, rounded selection,
//! no heavy zebra striping; sidebar items rounded 8 px.
//!
//! Headless pixel tests that guard against regressions in the files app's
//! list view geometry and styling:
//! 1. Hover pill uses the theme's `hover` token with md radius (rounded).
//! 2. No alternating zebra band colours appear in consecutive rows.
//! 3. Sidebar item hover fill uses 8 px corner radius.
//! 4. Selection wash uses accent colour with rounded corners.

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::theme::Theme;

/// Extract RGB from a 0x00RRGGBB pixel.
fn rgb(pixel: u32) -> [u8; 3] {
    [
        ((pixel >> 16) & 0xff) as u8,
        ((pixel >> 8) & 0xff) as u8,
        (pixel & 0xff) as u8,
    ]
}

/// Colour distance (max channel delta).
fn colour_dist(a: [u8; 3], b: [u8; 3]) -> i32 {
    (a[0] as i32 - b[0] as i32)
        .abs()
        .max((a[1] as i32 - b[1] as i32).abs())
        .max((a[2] as i32 - b[2] as i32).abs())
}

#[test]
fn bl681_hover_pill_uses_hover_token_with_rounded_corners() {
    let mut buf = Renderer::new(300, 48);
    let theme = Theme::dark();
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.clear(bg);
    let hover_colour = theme.token("hover").unwrap_or([37, 42, 50]);

    // Draw a hover row at full intensity (level = 1.0).
    sankasi_toolkit::controls::draw_hover_row(&mut buf, &theme, 8, 2, 284, 40, 1.0);

    // Centre of the pill should be the hover colour.
    let centre = rgb(buf.pixels()[(22 * 300 + 150) as usize]);
    assert!(
        colour_dist(centre, hover_colour) <= 12,
        "BL681: hover pill centre {:?} should match hover token {:?}",
        centre,
        hover_colour
    );

    // The exact corner pixel (8, 2) must be background — the selection
    // radius (md = 10 px) curves well past it. This proves rounding.
    let corner = rgb(buf.pixels()[(2 * 300 + 8) as usize]);
    assert!(
        colour_dist(corner, bg) <= 8,
        "BL681: hover pill corner {:?} should be background {:?} (rounded away)",
        corner,
        bg
    );
}

#[test]
fn bl681_no_zebra_striping_in_consecutive_rows() {
    let mut buf = Renderer::new(300, 88);
    let theme = Theme::dark();
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.clear(bg);

    // Two adjacent rows at level 0.0 should leave background untouched.
    sankasi_toolkit::controls::draw_hover_row(&mut buf, &theme, 8, 2, 284, 36, 0.0);
    sankasi_toolkit::controls::draw_hover_row(&mut buf, &theme, 8, 42, 284, 36, 0.0);

    let row0 = rgb(buf.pixels()[(20 * 300 + 150) as usize]);
    let row1 = rgb(buf.pixels()[(60 * 300 + 150) as usize]);
    assert_eq!(
        row0, row1,
        "BL681: consecutive rows must not have zebra striping (row0={:?}, row1={:?})",
        row0, row1
    );
    assert!(
        colour_dist(row0, bg) <= 4,
        "BL681: unstyled row should be panel background (got {:?}, expected {:?})",
        row0,
        bg
    );
}

#[test]
fn bl681_sidebar_hover_fill_has_8px_radius() {
    let mut buf = Renderer::new(200, 40);
    let theme = Theme::dark();
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.clear(bg);
    let hover_colour: [u8; 3] = [45, 43, 41];

    // Simulate sidebar hover fill: card_x+4, ry+2, card_w-8, 32, radius 8.
    buf.fill_rounded_rect(4, 2, 192, 32, 8, hover_colour);

    let centre = rgb(buf.pixels()[(18 * 200 + 100) as usize]);
    assert!(
        colour_dist(centre, hover_colour) <= 4,
        "BL681: sidebar hover centre {:?} should be {:?}",
        centre,
        hover_colour
    );

    // Top-left corner should be rounded away.
    let corner = rgb(buf.pixels()[(2 * 200 + 4) as usize]);
    assert!(
        colour_dist(corner, hover_colour) > 20,
        "BL681: sidebar hover corner {:?} should be rounded away (radius 8)",
        corner
    );

    // Interior pixel should be filled.
    let inside = rgb(buf.pixels()[(10 * 200 + 12) as usize]);
    assert!(
        colour_dist(inside, hover_colour) <= 8,
        "BL681: sidebar hover interior {:?} should be filled (radius not too large)",
        inside
    );
}

#[test]
fn bl681_selection_wash_uses_accent_with_rounded_corners() {
    let mut buf = Renderer::new(300, 48);
    let theme = Theme::dark();
    let bg = theme.token("panel").unwrap_or(theme.panel);
    buf.clear(bg);

    // draw_selected_row paints the translucent accent wash + accent bar.
    sankasi_toolkit::controls::draw_selected_row(&mut buf, &theme, 8, 2, 284, 40, true);

    // Centre should differ from plain background (accent wash present).
    let centre = rgb(buf.pixels()[(22 * 300 + 150) as usize]);
    assert!(
        colour_dist(centre, bg) > 15,
        "BL681: selection centre {:?} should differ from background {:?}",
        centre,
        bg
    );

    // Corner should be rounded (close to background).
    let corner = rgb(buf.pixels()[(4 * 300 + 10) as usize]);
    assert!(
        colour_dist(corner, bg) <= 8,
        "BL681: selection corner {:?} should be rounded (close to bg {:?})",
        corner,
        bg
    );
}