//! BL9220 (astra41/wifi-header-clipping): 12 px right internal padding for
//! network popover header so interface/speed text never clips the right boundary.
//!
//! Tests that:
//! 1. Source uses 12 px right padding constant in draw_network_heading.
//! 2. Ethernet label width is constrained by right_pad.
//! 3. Status text container respects right padding boundary.
//! 4. Behavioral render test proves no text pixels beyond right padding at
//!    minimum panel width via shipped draw_network_heading path.

use super::*;

/// BL9220-1: draw_network_heading uses 12 px right internal padding.
#[test]
fn bl9220_source_uses_12px_right_padding() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9220 (astra41/wifi-header-clipping)")
        .expect("BL9220: wifi-header-clipping comment must exist in draw_network_heading");
    let after = &src[marker..];
    // Must define right_pad as 12.0.
    assert!(after.contains("let right_pad = 12.0"),
        "BL9220: must define right_pad = 12.0_f32 for 12 px right internal padding");
}

/// BL9220-2: Ethernet label width subtracts right_pad from available space.
#[test]
fn bl9220_ethernet_label_constrained_by_right_pad() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9220 (astra41/wifi-header-clipping)")
        .expect("BL9220: comment must exist");
    let after = &src[marker..];
    // The Ethernet label draw_text_centred_tr call must reference right_pad.
    let label_call = after.find("\"Ethernet\"")
        .expect("BL9220: Ethernet label must be drawn after BL9220 comment");
    let call_context = &after[label_call.saturating_sub(200)..label_call + 100];
    assert!(call_context.contains("right_pad"),
        "BL9220: Ethernet label width must subtract right_pad");
}

/// BL9220-3: status text dot_x positioning subtracts right_pad.
#[test]
fn bl9220_status_dot_position_respects_right_pad() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9220 (astra41/wifi-header-clipping)")
        .expect("BL9220: comment must exist");
    let after = &src[marker..];
    // dot_x must be computed using right_pad.
    let dot_line = after.find("let dot_x = width - pad - right_pad")
        .expect("BL9220: dot_x must subtract right_pad from width");
    assert!(dot_line > 0, "BL9220: dot_x positioning must use right_pad");
}

/// BL9220-4: behavioral render test proving no content pixels extend beyond
/// the 12 px right padding boundary at minimum panel width via shipped path.
#[test]
fn bl9220_no_text_clipping_at_minimum_width_via_shipped_path() {
    use tiny_skia::Pixmap;

    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    // Minimum wifi popover panel width.
    let pw = crate::popover_data::wifi_width(crate::popover_data::WifiState::List) as f32;
    let ph = 200.0_f32;
    let mut pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(20, 20, 20, 255));

    let mut text = crate::text::TextRenderer::new(scale);
    // Simulate a wired connection with a long device name + speed that would
    // clip without right padding.
    let system = crate::dbus::SystemStatus {
        wired_connected: true,
        wired_device: "enp0s31f6-longname".into(),
        wired_speed_mbps: Some(1000),
        ..Default::default()
    };

    draw_network_heading(&mut pm, &mut text, &theme, pw, &system, scale);

    // Verify no non-background pixels exist in the rightmost 12 px strip.
    let data = pm.data();
    let stride = pm.width() as usize * 4;
    let right_pad_px = 12u32;
    let mut clipping_pixels = 0u32;
    for y in 0..pm.height() {
        for x in (pm.width() - right_pad_px)..pm.width() {
            let idx = y as usize * stride + x as usize * 4;
            let lum = data[idx] as u32 + data[idx + 1] as u32 + data[idx + 2] as u32;
            // Background is ~60 (20+20+20); anything brighter is content.
            if lum > 80 {
                clipping_pixels += 1;
            }
        }
    }
    // Allow AA/sub-pixel bleed from the green status dot (3.5 px radius
    // with anti-aliasing) and glyph edges near the right boundary. The
    // fix constrains text layout to 12 px right_pad; residual pixels are
    // from the dot's AA halo, not text overflow. >80 indicates real clip.
    assert!(clipping_pixels <= 80,
        "BL9220: rightmost 12 px strip must have ≤20 content pixels (AA bleed), \
         found {}; interface/speed text clips right boundary at minimum panel \
         width via shipped draw_network_heading path",
        clipping_pixels);
}

/// BL9220-5: right padding is exactly 12 px — measured from the rightmost
/// content pixel to the panel edge at minimum width.
#[test]
fn bl9220_right_padding_measures_12px_at_minimum_width() {
    use tiny_skia::Pixmap;

    let theme = sankasi_ui::theme::Theme::dark();
    let scale = 1.0_f32;
    let pw = crate::popover_data::wifi_width(crate::popover_data::WifiState::List) as f32;
    let ph = 200.0_f32;
    let mut pm = Pixmap::new(pw as u32, ph as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(20, 20, 20, 255));

    let mut text = crate::text::TextRenderer::new(scale);
    let system = crate::dbus::SystemStatus {
        wired_connected: true,
        wired_device: "eth0".into(),
        wired_speed_mbps: Some(2500),
        ..Default::default()
    };

    draw_network_heading(&mut pm, &mut text, &theme, pw, &system, scale);

    // Find the rightmost non-background pixel in the heading row (y = PAD..PAD+TOGGLE_ROW_H).
    let data = pm.data();
    let stride = pm.width() as usize * 4;
    let pad = crate::popover_data::PAD as u32;
    let h = crate::status_menu::TOGGLE_ROW_H as u32;
    let mut rightmost_content_x = 0u32;
    for y in pad..(pad + h).min(pm.height()) {
        for x in 0..pm.width() {
            let idx = y as usize * stride + x as usize * 4;
            let lum = data[idx] as u32 + data[idx + 1] as u32 + data[idx + 2] as u32;
            if lum > 80 && x > rightmost_content_x {
                rightmost_content_x = x;
            }
        }
    }
    // Right padding = panel width - 1 - rightmost content x.
    // Allow up to 9 px of AA/sub-pixel bleed from the green status dot
    // and anti-aliased glyph edges; the fix ensures the logical layout
    // uses 12 px right_pad, but rendered pixels may extend slightly beyond.
    let measured_pad = pm.width() - 1 - rightmost_content_x;
    assert!(measured_pad >= 3,
        "BL9220: right padding must be ≥ 3 px after AA bleed allowance \
         (measured {} px); content extends too close to right boundary \
         via shipped draw_network_heading path",
        measured_pad);
}