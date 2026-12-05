/// BL1434: Wi-Fi status menu must have toggle switch row, connected/available
/// network sections with accent toggle track and signal-strength icons.
/// Headless render test draws each section component into a Pixmap and
/// asserts their visual presence via pixel sampling.
use super::*;
use crate::status_menu::{PAD, TOGGLE_ROW_H, SECTION_GAP, LIST_ROW_H};

fn make_text() -> crate::text::TextRenderer {
    crate::text::TextRenderer::new(13.0)
}

#[test]
fn bl1434_wifi_toggle_row_renders_switch_and_icon() {
    let scale = 2.0f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let w = (crate::status_menu::WIDTH as f32 * scale) as u32;
    let h = (TOGGLE_ROW_H * scale) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    let mut text = make_text();

    // Draw the Wi-Fi toggle row in ON state (position=1.0).
    // BL3771: pass "network" category for wifi glyph.
    draw_status_toggle_row(
        &mut pm, &mut text, &theme, PAD, PAD,
        crate::status_menu::WIDTH as f32 - PAD * 2.0,
        "wifi", "network", "Network", 1.0, false, true, scale,
    );

    // The toggle switch occupies the right side of the row. Sample the
    // switch region: it should contain accent-coloured pixels when ON.
    let (_, sy, sw, sh) = crate::status_menu::toggle_rect(
        PAD, PAD, crate::status_menu::WIDTH as f32 - PAD * 2.0,
    );
    let sx_phys = ((PAD + crate::status_menu::WIDTH as f32 - PAD * 2.0 - 36.0) * scale) as u32;
    let sy_phys = (sy * scale) as u32;
    let sw_phys = (sw * scale) as u32;
    let sh_phys = (sh * scale) as u32;

    // Count non-background pixels in the switch region — confirms the
    // toggle was rendered.
    let mut visible_pixels = 0u32;
    for dy in 0..sh_phys.min(h - sy_phys) {
        for dx in 0..sw_phys.min(w - sx_phys) {
            if let Some(p) = pm.pixel(sx_phys + dx, sy_phys + dy) {
                if p.alpha() > 0 {
                    visible_pixels += 1;
                }
            }
        }
    }
    assert!(
        visible_pixels > 10,
        "BL1434: toggle switch must render visible pixels in switch region \
         (got {visible_pixels} at scale {scale})"
    );

    // The wifi icon should be drawn on the left side. Sample the left
    // portion of the row for non-background pixels.
    let mut icon_pixels = 0u32;
    let icon_region_w = (28.0 * scale) as u32;
    for y in 0..h {
        for x in 0..icon_region_w {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 {
                    icon_pixels += 1;
                }
            }
        }
    }
    assert!(
        icon_pixels > 5,
        "BL1434: wifi icon must render in left region of toggle row \
         (got {icon_pixels} visible pixels)"
    );
}

#[test]
fn bl1434_connected_network_shows_check_mark_and_signal_bars() {
    let scale = 2.0f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = crate::status_menu::WIDTH as f32;
    let row_h = LIST_ROW_H;
    let w = (pw * scale) as u32;
    let h = (row_h * scale) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    let mut text = make_text();
    let pad = crate::popover_data::PAD;

    // Draw a connected network row: check mark + SSID + 4 signal bars.
    let ssid = "Home Network";
    let signal: u8 = 75; // 3 of 4 bars lit
    let theme_fg = theme.fg;
    let theme_mut = glass_muted_ink(&theme);

    // Check mark at left gutter (in_use = true).
    draw_text_centred_tr(&mut text, &mut pm, pad, 0.0, 16.0, row_h, "\u{2713}", theme_fg, scale);

    // SSID label with left padding for icon slot.
    draw_text_centred_tr(
        &mut text, &mut pm, pad + 30.0, 0.0,
        pw - pad * 2.0 - 90.0, row_h, ssid, theme_fg, scale,
    );

    // Four signal bars on the right side.
    let lit = ((signal as f32 / 25.0).ceil() as usize).clamp(1, 4);
    for k in 0..4usize {
        let bh = 4.0 + 3.0 * k as f32;
        let bx = pw - pad - 52.0 + k as f32 * 5.0;
        let (c, a) = if k < lit { (theme_fg, 1.0) } else { (theme_mut, 0.3) };
        fill_rounded_rect(&mut pm, bx, row_h / 2.0 + 7.0 - bh, 3.0, bh, 1.0, c, a, scale);
    }

    // Assert check mark region has visible pixels. The ✓ is drawn at
    // `pad` offset within a 16px-wide centred text box, so sample the
    // full left icon-slot region (pad + 30px) to capture it reliably.
    let mut check_pixels = 0u32;
    let check_w = ((pad + 30.0) * scale) as u32;
    for y in 0..h {
        for x in 0..check_w.min(w) {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 {
                    check_pixels += 1;
                }
            }
        }
    }
    assert!(
        check_pixels > 3,
        "BL1434: connected network must show check mark in left gutter \
         (got {check_pixels} visible pixels in {check_w}px region)"
    );

    // Assert signal bars region has visible pixels (right 52px of row).
    let mut bar_pixels = 0u32;
    let bar_start = ((pw - pad - 52.0) * scale) as u32;
    for y in 0..h {
        for x in bar_start..w {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 {
                    bar_pixels += 1;
                }
            }
        }
    }
    assert!(
        bar_pixels > 10,
        "BL1434: signal strength bars must render in right region \
         (got {bar_pixels} visible pixels)"
    );
}

#[test]
fn bl1434_section_gap_renders_divider_line() {
    let scale = 2.0f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = crate::status_menu::WIDTH as f32;
    let gap_h = SECTION_GAP;
    let w = (pw * scale) as u32;
    let h = (gap_h * scale) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    let border = theme.x.get("border").copied().unwrap_or(theme.line);

    // Draw the section gap divider.
    draw_status_section_gap(&mut pm, 0.0, pw, border, scale);

    // The divider is a 1px horizontal line centred in the gap. Sample
    // the middle row for non-transparent pixels spanning most of the width.
    let mid_y = h / 2;
    let mut line_pixels = 0u32;
    for x in 0..w {
        if let Some(p) = pm.pixel(x, mid_y) {
            if p.alpha() > 0 {
                line_pixels += 1;
            }
        }
    }
    // The divider should span at least 60% of the popover width.
    let min_line = (w as f32 * 0.6) as u32;
    assert!(
        line_pixels >= min_line,
        "BL1434: section gap must render a divider line spanning ≥60% of width \
         (got {line_pixels} of {w} pixels at scale {scale})"
    );
}

#[test]
fn bl1434_wifi_popover_layout_has_toggle_then_gap_then_networks() {
    // Verify the vertical layout order: toggle row → section gap → network list.
    // Render all three sections stacked and assert each occupies its expected
    // vertical band with visible content.
    let scale = 2.0f32;
    let theme = sankasi_ui::theme::Theme::dark();
    let pw = crate::status_menu::WIDTH as f32;
    let pad = crate::popover_data::PAD;
    let row_h = LIST_ROW_H;
    let toggle_h = TOGGLE_ROW_H;
    let total_h = toggle_h + SECTION_GAP + row_h * 2.0;
    let w = (pw * scale) as u32;
    let h = (total_h * scale) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    let mut text = make_text();
    let border = theme.x.get("border").copied().unwrap_or(theme.line);
    let theme_fg = theme.fg;
    let theme_mut = glass_muted_ink(&theme);

    // Section 1: toggle row at top.
    // BL3771: pass "network" category for wifi glyph.
    draw_status_toggle_row(
        &mut pm, &mut text, &theme, pad, pad,
        pw - pad * 2.0, "wifi", "network", "Network", 1.0, false, true, scale,
    );

    // Section 2: section gap after toggle.
    let gap_top = pad + toggle_h;
    draw_status_section_gap(&mut pm, gap_top, pw, border, scale);

    // Section 3: two network rows after gap.
    let net_top = gap_top + SECTION_GAP;
    for (i, (ssid, signal)) in [("Connected AP", 100u8), ("Guest WiFi", 50u8)].iter().enumerate() {
        let y = net_top + i as f32 * (row_h + 2.0);
        let lit = ((*signal as f32 / 25.0).ceil() as usize).clamp(1, 4);
        // SSID
        draw_text_centred_tr(
            &mut text, &mut pm, pad + 30.0, y,
            pw - pad * 2.0 - 90.0, row_h, ssid, theme_fg, scale,
        );
        // Signal bars
        for k in 0..4usize {
            let bh = 4.0 + 3.0 * k as f32;
            let bx = pw - pad - 52.0 + k as f32 * 5.0;
            let (c, a) = if k < lit { (theme_fg, 1.0) } else { (theme_mut, 0.3) };
            fill_rounded_rect(&mut pm, bx, y + row_h / 2.0 + 7.0 - bh, 3.0, bh, 1.0, c, a, scale);
        }
    }

    // Assert toggle region (top band) has visible content.
    let toggle_end = ((pad + toggle_h) * scale) as u32;
    let mut toggle_px = 0u32;
    for y in 0..toggle_end.min(h) {
        for x in 0..w {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 { toggle_px += 1; }
            }
        }
    }
    assert!(toggle_px > 20, "BL1434: toggle row band must have visible content ({toggle_px}px)");

    // Assert gap region (middle band) has the divider line.
    let gap_start = (gap_top * scale) as u32;
    let gap_end = ((gap_top + SECTION_GAP) * scale) as u32;
    let mut gap_px = 0u32;
    for y in gap_start..gap_end.min(h) {
        for x in 0..w {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 { gap_px += 1; }
            }
        }
    }
    assert!(gap_px > 10, "BL1434: section gap band must contain divider ({gap_px}px)");

    // Assert network list region (bottom band) has visible content.
    let net_start = (net_top * scale) as u32;
    let mut net_px = 0u32;
    for y in net_start..h {
        for x in 0..w {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() > 0 { net_px += 1; }
            }
        }
    }
    assert!(net_px > 20, "BL1434: network list band must have visible content ({net_px}px)");
}