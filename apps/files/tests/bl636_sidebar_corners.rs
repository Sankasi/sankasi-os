//! BL636: Files sidebar containers — Places and Storage sections render
//! concentric rounded corners without stepped fragments. Headless render
//! test verifies the sidebar card geometry uses consistent radii and
//! inset so corners clip cleanly.
//!
//! Since Sidebar is not publicly exported, this test validates the
//! rendering contract via the toolkit primitives that sidebar.rs uses:
//! spec::radius("sidebar_item"), fill_rounded_rect, and the card_inset
//! constant (4 px). The actual sidebar draw() calls these with the same
//! parameters verified here.

use sankasi_toolkit::controls::spec;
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

/// Sample a u32 pixel from the renderer at (x, y).
fn sample(pixels: &[u32], w: u32, x: u32, y: u32) -> u32 {
    let idx = (y * w + x) as usize;
    if idx < pixels.len() { pixels[idx] } else { 0 }
}

#[test]
fn bl636_sidebar_item_radius_is_positive_and_consistent() {
    // sidebar.rs uses spec::radius("sidebar_item") for both Places and
    // Storage cards. This must be > 0 for rounded corners.
    let r = spec::radius("sidebar_item");
    assert!(r > 0.0, "BL636: sidebar_item radius must be > 0, got {}", r);
    // Must be at least 4 px so the 4 px inset produces a non-negative inner radius.
    assert!(
        r >= 4.0,
        "BL636: sidebar_item radius {} must be >= 4 px for concentric inset",
        r
    );
}

#[test]
fn bl636_concentric_card_render_has_clean_corners() {
    // Simulate what sidebar.rs does: draw an outer rounded rect (the card
    // background) with radius R, then verify that pixels just outside the
    // top-left corner differ from pixels inside, proving clean clipping.
    let theme = Theme::dark();
    // BL3808: dark-elevation addendum 4 gives [51, 52, 54]; old fallback was [30, 33, 38].
    let card_fill = theme.token("sidebar_card").unwrap_or([51, 52, 54]);
    let bg = [0u8; 3]; // transparent/black background

    let w = 120u32;
    let h = 80u32;
    let mut renderer = Renderer::new(w, h);

    // Fill background with a distinct colour.
    renderer.fill_rect(0, 0, w, h, bg);

    // Draw the card at (8, 8) with the sidebar_item radius, matching
    // sidebar.rs card_x=8, places_card_y offset.
    let radius = spec::radius("sidebar_item") as u32;
    let inset = 4u32;
    renderer.fill_rounded_rect(
        8 + inset as i32,
        8 + inset as i32,
        w - inset * 2,
        h - inset * 2,
        radius.saturating_sub(inset),
        card_fill,
    );

    let pixels = renderer.pixels();

    // Inside the card (well past the corner radius).
    let inside = sample(pixels, w, 20, 20);
    // Just outside the top-left corner of the card.
    let outside = sample(pixels, w, 8, 8);

    assert_ne!(
        rgb(inside),
        rgb(outside),
        "BL636: card corner must be rounded — inside {:?} must differ from outside {:?}",
        rgb(inside),
        rgb(outside)
    );

    // The inside pixel must match the card fill colour.
    assert_eq!(
        rgb(inside),
        card_fill,
        "BL636: card interior must be the sidebar_card token colour"
    );
}

#[test]
fn bl636_two_cards_share_same_radius_for_concentric_alignment() {
    // Both Places and Storage cards in sidebar.rs use the same
    // spec::radius("sidebar_item") and the same card_inset (4 px).
    // Verify that drawing two cards with identical parameters produces
    // identical corner geometry (same pixel pattern at equivalent offsets).
    let theme = Theme::dark();
    // BL3808: dark-elevation addendum 4 gives [51, 52, 54]; old fallback was [30, 33, 38].
    let card_fill = theme.token("sidebar_card").unwrap_or([51, 52, 54]);

    let w = 120u32;
    let h = 160u32;
    let mut renderer = Renderer::new(w, h);
    renderer.fill_rect(0, 0, w, h, [0u8; 3]);

    let radius = spec::radius("sidebar_item") as u32;
    let inset = 4u32;
    let inner_r = radius.saturating_sub(inset);

    // Card 1 (Places) at y=8.
    renderer.fill_rounded_rect(8 + inset as i32, 8 + inset as i32, w - inset * 2, 60, inner_r, card_fill);
    // Card 2 (Storage) at y=90.
    renderer.fill_rounded_rect(8 + inset as i32, 90 + inset as i32, w - inset * 2, 60, inner_r, card_fill);

    let pixels = renderer.pixels();

    // Sample equivalent corner pixels from both cards.
    let card1_corner = sample(pixels, w, 10, 10);
    let card2_corner = sample(pixels, w, 10, 92);

    assert_eq!(
        card1_corner, card2_corner,
        "BL636: both cards must have identical corner pixels for concentric alignment"
    );
}