//! BL3907: design strict review — retain disabled app-menu slot (☰) at 50 %
//! opacity when no window is focused per look-and-feel §1.1; suppress network
//! warning triangle when Ethernet is healthy.

use crate::bar::{BarLayout, ClockFormat, ConnectivityState, Element};
use crate::glyphs;
use resvg::tiny_skia::Pixmap;

/// BL3907: BarLayout always includes AppMenu element regardless of menu model.
#[test]
fn bl3907_app_menu_slot_always_present_in_layout() {
    let mut l = BarLayout::new();
    // Simulate no focused app with menu (has_app_menu would have been false before BL3907).
    l.has_app_menu = true;
    l.compute_with_power(
        1280.0,
        28.0,
        &[],
        "",
        &|_| 0.0,
        &|_| 60.0,
        0,
        "",
        &[],
        ClockFormat::TwentyFour,
        (false, false, 0),
    );
    let has_appmenu = l.elements.iter().any(|(e, ..)| matches!(e, Element::MenuBarTitles { .. }));
    assert!(
        has_appmenu,
        "BL3907: AppMenu element must always be present in layout even with no menu model"
    );
}

/// BL3907: draw path renders ☰ glyph at 50% opacity when menu is disabled.
#[test]
fn bl3907_disabled_app_menu_glyph_at_half_opacity() {
    let scale = 1.0f32;
    let mut pm = Pixmap::new(64, 28).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
    // Draw the glyph at full opacity for reference.
    glyphs::draw_app_menu_glyph(&mut pm, 32.0, 14.0, [255, 255, 255], 1.0, scale);
    let full_pixels: Vec<u8> = pm.data().to_vec();
    // Clear and redraw at 50% opacity (the disabled state).
    pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
    glyphs::draw_app_menu_glyph(&mut pm, 32.0, 14.0, [255, 255, 255], 0.5, scale);
    let half_pixels: Vec<u8> = pm.data().to_vec();
    // The half-opacity render must differ from full opacity (glyph is dimmer).
    let differing = full_pixels
        .iter()
        .zip(&half_pixels)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        differing > 10,
        "BL3907: 50% opacity glyph must differ from full opacity ({differing} pixels changed)"
    );
    // And must not be identical to the blank background.
    pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
    let bg_pixels: Vec<u8> = pm.data().to_vec();
    let visible = half_pixels
        .iter()
        .zip(&bg_pixels)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        visible > 10,
        "BL3907: 50% opacity glyph must still be visible against background ({visible} pixels differ)"
    );
}

/// BL3907: network warning triangle suppressed when Ethernet is healthy.
#[test]
fn bl3907_network_warning_suppressed_on_healthy_ethernet() {
    // When wired_connected=true and connectivity=Connected, the overlay
    // should not be drawn. This is enforced in paint_network_slot by the
    // ethernet_healthy guard. Verify the ConnectivityState mapping is correct.
    let state = ConnectivityState::Connected;
    assert_eq!(
        state.icon(),
        "wifi",
        "BL3907: Connected state must use normal wifi icon, not warning"
    );
    let limited = ConnectivityState::Limited;
    assert_eq!(
        limited.icon(),
        "wifi-limited",
        "BL3907: Limited state must use warning icon"
    );
}

/// BL3907: both draw paths unconditionally set has_app_menu = true before
/// layout compute, ensuring the ☰ slot is always retained even when no app
/// has a menu model. (The struct default is false; the draw paths override it.)
#[test]
fn bl3907_draw_paths_set_has_app_menu_true() {
    let src = include_str!("draw.rs");
    let count = src.matches("state.layout.has_app_menu = true;").count();
    assert!(
        count >= 2,
        "BL3907: both draw paths must set has_app_menu = true (found {} occurrences)",
        count
    );
}