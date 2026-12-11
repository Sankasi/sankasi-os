//! BL4087 / BL3771 (colourful icons everywhere, design spec docs/design/icons/colourful-everywhere.md):
//! Status popover headings use TILE treatment (24 px slot, 14 px glyph, radius 6)
//! with category hue from the shared palette. BL3771 fixed the hue lookup to use
//! an explicit category parameter instead of deriving it from the glyph name, so
//! glyphs like bell/bell-off correctly resolve to the "notifications" category
//! (coral hue) rather than falling back to slate.

/// Helper: scan a tile region for at least one pixel whose RGB falls between the
/// given gradient stops (with tolerance), excluding panel-coloured pixels.
fn tile_has_hue_pixel(pm: &tiny_skia::Pixmap, scale: f32, top: [u8; 3], bottom: [u8; 3], panel: [u8; 3]) -> bool {
    let (pw, ph) = (pm.width(), pm.height());
    let tile_x_start = (crate::popover_data::PAD as f32 * scale) as u32;
    let tile_y_start = ((crate::popover_data::PAD + (crate::status_menu::TOGGLE_ROW_H - 24.0) / 2.0) * scale) as u32;
    let tile_size = (24.0 * scale) as u32;
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= 12);
    for dy in 0..tile_size.min(ph - tile_y_start) {
        for dx in 0..tile_size.min(pw - tile_x_start) {
            if let Some(c) = pm.pixel(tile_x_start + dx, tile_y_start + dy) {
                let rgb = [c.red(), c.green(), c.blue()];
                let in_range = (0..3).all(|i| {
                    let lo = top[i].min(bottom[i]).saturating_sub(12);
                    let hi = top[i].max(bottom[i]).saturating_add(12);
                    rgb[i] >= lo && rgb[i] <= hi
                });
                if in_range && !near(rgb, panel) {
                    return true;
                }
            }
        }
    }
    false
}

/// Helper: scan a tile region for at least one white glyph pixel.
fn tile_has_white_glyph(pm: &tiny_skia::Pixmap, scale: f32) -> bool {
    let (pw, ph) = (pm.width(), pm.height());
    let tile_x_start = (crate::popover_data::PAD as f32 * scale) as u32;
    let tile_y_start = ((crate::popover_data::PAD + (crate::status_menu::TOGGLE_ROW_H - 24.0) / 2.0) * scale) as u32;
    let tile_size = (24.0 * scale) as u32;
    for dy in 2..tile_size.saturating_sub(2).min(ph - tile_y_start) {
        for dx in 2..tile_size.saturating_sub(2).min(pw - tile_x_start) {
            if let Some(c) = pm.pixel(tile_x_start + dx, tile_y_start + dy) {
                if c.red() > 230 && c.green() > 230 && c.blue() > 230 {
                    return true;
                }
            }
        }
    }
    false
}

#[test]
fn bl4087_network_heading_uses_sky_tile() {
    use tiny_skia::Pixmap;

    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0_f32;
    let (w, h) = (280u32, 48u32);
    let pw = (w as f32 * scale) as u32;
    let ph = (h as f32 * scale) as u32;
    let mut pm = Pixmap::new(pw, ph).expect("pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    // BL3771: pass "network" category explicitly (not derived from glyph name).
    crate::draw::draw_status_toggle_row(
        &mut pm, &mut text, &theme,
        crate::popover_data::PAD, crate::popover_data::PAD,
        w as f32 - crate::popover_data::PAD * 2.0,
        "wifi", "network", "Network", 1.0, false, true, scale,
    );

    let (top, bottom) = theme.icon_hue("sky").expect("sky hue must exist");
    assert!(tile_has_hue_pixel(&pm, scale, top, bottom, theme.panel),
        "BL4087: Network heading must have a sky-hued tile pixel");
    assert!(tile_has_white_glyph(&pm, scale),
        "BL4087: Network heading tile must contain white glyph pixels");
}

/// BL3771: the Do Not Disturb row passes bell/bell-off as its glyph but the
/// "notifications" category for hue. Before the fix, icon_category_hue("bell")
/// returned None and the tile fell back to slate. Now it must resolve to coral.
#[test]
fn bl3771_dnd_heading_uses_coral_tile_not_slate() {
    use tiny_skia::Pixmap;

    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 2.0_f32;
    let (w, h) = (280u32, 48u32);
    let pw = (w as f32 * scale) as u32;
    let ph = (h as f32 * scale) as u32;
    let mut pm = Pixmap::new(pw, ph).expect("pixmap");
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    // BL3771: bell glyph with "notifications" category → coral hue.
    crate::draw::draw_status_toggle_row(
        &mut pm, &mut text, &theme,
        crate::popover_data::PAD, crate::popover_data::PAD,
        w as f32 - crate::popover_data::PAD * 2.0,
        "bell", "notifications", "Do Not Disturb", 0.0, false, true, scale,
    );

    let (top, bottom) = theme.icon_hue("coral").expect("coral hue must exist");
    assert!(tile_has_hue_pixel(&pm, scale, top, bottom, theme.panel),
        "BL3771: DND heading must have a coral-hued tile pixel (notifications category), \
         not the slate fallback that bell-as-category would produce");
    assert!(tile_has_white_glyph(&pm, scale),
        "BL3771: DND heading tile must contain white glyph pixels");

    // Negative check: the tile must NOT contain slate-hued pixels (which would
    // indicate the old bug where icon_category_hue("bell") fell back to slate).
    let (slate_top, slate_bottom) = theme.icon_hue("slate").expect("slate hue must exist");
    assert!(!tile_has_hue_pixel(&pm, scale, slate_top, slate_bottom, theme.panel),
        "BL3771: DND heading must NOT have slate-hued tile pixels; \
         the notifications category must resolve to coral, not the slate fallback");
}
/// BL5289: the network popover heading always renders the Wi-Fi toggle row,
/// even when no Wi-Fi adapter is present (wired-only). The toggle is disabled
/// (muted text, switch at 0.0) but visible, so the popover reads as an
/// interactive network menu with controls below — not a static tooltip.
#[test]
fn bl5289_network_heading_renders_toggle_row_without_wifi_adapter() {
    use tiny_skia::Pixmap;
    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut sys = crate::dbus::SystemStatus::default();
    sys.wifi_adapter = false;
    sys.wifi_on = false;
    sys.wired_connected = true;
    sys.wired_speed_mbps = Some(1000);
    let scale = 1.0;
    let width = 320.0;
    let height = crate::status_menu::TOGGLE_ROW_H * scale;
    let mut pm = Pixmap::new((width * scale) as u32, height as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(30, 30, 30, 255));
    crate::draw::draw_network_heading_for_test(&mut pm, &mut text, &theme, width, &sys, scale);
    // The toggle switch track must be drawn: scan the right portion of the
    // heading row for non-background pixels (the switch track/thumb).
    let (pw, ph) = (pm.width(), pm.height());
    let bg = [30u8, 30, 30];
    let mut switch_pixels = 0u32;
    let scan_x_start = (width * 0.6 * scale) as u32;
    for y in 0..ph {
        for x in scan_x_start..pw {
            if let Some(c) = pm.pixel(x, y) {
                let rgb = [c.red(), c.green(), c.blue()];
                if rgb != bg {
                    switch_pixels += 1;
                }
            }
        }
    }
    assert!(
        switch_pixels > 20,
        "BL5289: network heading must render toggle row without Wi-Fi adapter, got {switch_pixels} non-bg pixels in switch region"
    );
}
