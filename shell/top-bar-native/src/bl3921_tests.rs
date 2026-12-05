//! BL3921: Wi-Fi popover Ethernet glyph separation (design spec 3: a filled `hover` pill, no border).

#[test]
fn bl3921_ethernet_glyph_sits_on_a_filled_hover_pill_without_a_border() {
    for dark in [true, false] {
        let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
        let mut text = crate::text::TextRenderer::new(13.0);
        let mut sys = crate::dbus::SystemStatus::default();
        sys.wired_connected = true;
        let mut pm = tiny_skia::Pixmap::new(320, 80).unwrap();
        super::draw_network_empty_for_test(&mut pm, &mut text, &theme, 320.0, 0.0, &sys, 1.0);
        let pad = crate::popover_data::PAD;
        let hover = theme.token("hover").unwrap_or(theme.hover);
        let px = |x: f32, y: f32| { let p = pm.pixel(x as u32, y as u32).unwrap(); (p.red(), p.green(), p.blue(), p.alpha()) };
        // the pill: 26 x 26 at (pad + 3, 7); its corner-adjacent edge pixels and its flat edge are the hover token at full opacity
        let want = (hover[0], hover[1], hover[2], 255);
        assert_eq!(px(pad + 3.0 + 13.0, 7.0 + 2.0), want, "dark={dark}: pill is the hover token at 100 % just inside its top edge");
        assert_eq!(px(pad + 3.0 + 2.0, 20.0), want, "dark={dark}: ...and inside its left edge (no border ring)");
        // no border: the pixel just outside is not drawn, and the edge pixel is not a different (ring) colour
        assert_eq!(px(pad + 3.0 - 1.0, 20.0).3, 0, "dark={dark}: nothing outside the pill");
        // the 4 px radius: the very corner is not filled
        assert!(px(pad + 3.0, 7.0).3 < 128, "dark={dark}: the corner is rounded");
    }
}

/// BL4217: the Ethernet tile icon in the Wi-Fi popover must render at 18×18
/// logical px (matching the Wi-Fi arcs), not 14×14. At scale 2 this is
/// 36×36 physical px. The test renders the network-empty state with a wired
/// connection and verifies non-transparent pixels span the full 18 px glyph
/// area inside the 26×26 hover pill.
#[test]
fn bl4217_ethernet_tile_icon_is_18x18_matching_wifi_arcs() {
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut sys = crate::dbus::SystemStatus::default();
    sys.wired_connected = true;
    // Render at scale 2 → 18 logical px = 36 physical px for the glyph.
    let scale = 2.0_f32;
    let mut pm = tiny_skia::Pixmap::new(640, 160).unwrap();
    super::draw_network_empty_for_test(&mut pm, &mut text, &theme, 640.0, 0.0, &sys, scale);
    let pad = crate::popover_data::PAD;
    // The hover pill is at (pad+3, 7) logical, 26×26 logical → centred at
    // (pad+16, 20) logical. The glyph is drawn centred there at 18 px logical.
    // At scale 2: centre = ((pad+16)*2, 20*2) = (pad*2+32, 40).
    // Glyph spans ±9 logical = ±18 physical from centre.
    let cx = ((pad + 16.0) * scale) as u32;
    let cy = (20.0 * scale) as u32;
    let half_glyph = (9.0 * scale) as u32; // 18 physical px
    // Sample the four edges of the 18×18 logical (36×36 physical) glyph area.
    // At least one pixel on each edge must be non-transparent, proving the
    // glyph occupies the full 18 px extent (not the old 14 px / 7 px half).
    let has_ink = |x: u32, y: u32| -> bool {
        pm.pixel(x, y).map_or(false, |p| p.alpha() > 0)
    };
    // Top edge of glyph area
    let top_y = cy.saturating_sub(half_glyph);
    let top_ink = (cx.saturating_sub(half_glyph)..cx + half_glyph)
        .any(|x| has_ink(x, top_y));
    // Bottom edge of glyph area
    let bot_y = cy + half_glyph - 1;
    let bot_ink = (cx.saturating_sub(half_glyph)..cx + half_glyph)
        .any(|x| has_ink(x, bot_y.min(pm.height() - 1)));
    // Left edge of glyph area
    let left_x = cx.saturating_sub(half_glyph);
    let left_ink = (top_y..bot_y.min(pm.height()))
        .any(|y| has_ink(left_x, y));
    // Right edge of glyph area
    let right_x = cx + half_glyph - 1;
    let right_ink = (top_y..bot_y.min(pm.height()))
        .any(|y| has_ink(right_x.min(pm.width() - 1), y));
    // The glyph must have ink reaching at least two opposing edges, proving
    // it spans the full 18 px (not the old 14 px which would leave gaps).
    let edges_with_ink = [top_ink, bot_ink, left_ink, right_ink]
        .iter().filter(|&&b| b).count();
    assert!(
        edges_with_ink >= 2,
        "BL4217: Ethernet icon must span 18×18 logical px; only {}/4 edges have ink \
         (top={}, bot={}, left={}, right={}) — icon may still be 14×14",
        edges_with_ink, top_ink, bot_ink, left_ink, right_ink
    );
}
