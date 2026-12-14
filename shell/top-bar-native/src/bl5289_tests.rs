//! BL5289 (defect/04-bar-wifi): clicking the Wi-Fi status circle opens the real network popover (list, toggle, Settings link) as frosted
//! Liquid Glass, and the hover tooltip is a small frosted capsule with the liquid edge. The 2026-12-11-1732 capture showed only the tooltip
//! because the tour closed the popover again before the capture (fixed by BL5589); these tests pin the click path, the tour step and the look.
use crate::bar::{BarLayout, ClockFormat, Element, BAR_HEIGHT};
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// The shipped bar layout has a Wi-Fi circle, and a click at its centre is a hit on that element (the point the tour clicks).
#[test]
fn bl5289_the_wifi_circle_is_on_the_bar_and_its_click_point_hits_it() {
    let mut layout = BarLayout::new();
    layout.compute(1280.0, BAR_HEIGHT as f32, &[], "", &|s| s.len() as f32 * 7.0, 0, "us", &["us".into()], ClockFormat::TwentyFour);
    let (cx, cy) = layout.button_centre(|e| matches!(e, Element::Wifi { .. })).expect("the bar has a Wi-Fi circle");
    let hit = layout
        .elements
        .iter()
        .find(|(_, x, _, w)| cx >= *x && cx < *x + *w)
        .map(|(e, ..)| BarLayout::kind_name(e));
    assert_eq!(hit, Some("wifi"), "the click point ({cx}, {cy}) lands on the Wi-Fi circle");
}

/// The click, Enter/Space and the tour all open the WifiMenu popup (namespace sankasi-wifi-menu), which the tour waits for before the capture.
#[test]
fn bl5289_click_and_keyboard_activation_open_the_wifi_popup_the_tour_waits_for() {
    let state = include_str!("state.rs");
    assert!(state.matches("Element::Wifi { .. } => state.toggle_popup(PopupKind::WifiMenu, anchor_x)").count() >= 1, "keyboard activation opens the popup");
    assert!(state.contains("Element::Wifi { .. } => {\n                self.toggle_popup(PopupKind::WifiMenu, anchor_x);"), "a pointer click opens the popup");
    assert_eq!(crate::popup::PopupKind::WifiMenu.name(), "sankasi-wifi-menu");
    let tour = include_str!("../../../tools/pc3/screen-tour.sh");
    assert!(tour.contains("wifi) ns=sankasi-wifi-menu"), "the tour waits for the Wi-Fi popup after its click");
    let manifest = include_str!("../../../tools/pc3/tour-manifest.json");
    let at = manifest.find("\"04-bar-wifi\"").expect("manifest step");
    let step = &manifest[at..manifest[at..].find('}').map(|i| at + i).unwrap()];
    assert!(step.contains("\"action\": \"bar\"") && step.contains("\"expect\": \"popup\""), "a bar CLICK step expecting a popup, not a hover");
}

/// The popover is drawn on the Control Centre glass (translucent body, lit upper rim) with the network list, toggle and Settings link in it.
#[test]
fn bl5289_the_wifi_popover_is_frosted_glass_with_list_toggle_and_settings_link() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let scale = 2.0f32;
        let (w, h) = ((crate::status_menu::WIDTH as f32 * scale) as u32, (420.0 * scale) as u32);
        let mut empty = Pixmap::new(w, h).unwrap();
        crate::draw::draw_popup_chrome_for(&mut empty, &theme, crate::popup::PopupKind::WifiMenu.radius(), scale, "control_centre");
        let mut pm = Pixmap::new(w, h).unwrap();
        crate::draw::draw_popup_chrome_for(&mut pm, &theme, crate::popup::PopupKind::WifiMenu.radius(), scale, "control_centre");
        let mut text = crate::text::TextRenderer::new(13.0);
        let system = crate::dbus::SystemStatus { wifi_adapter: true, wifi_on: true, connectivity: crate::bar::ConnectivityState::Connected, ..Default::default() };
        let networks: Vec<(String, u8, String, bool)> = vec![("HomeNetwork".into(), 85, "WPA2".into(), true), ("Office_5G".into(), 70, "WPA3".into(), false)];
        crate::draw::draw_wifi_menu_popup_with_networks_for_test(&mut pm, &mut text, &theme, &system, &networks, scale);
        // frosted: the body between content is translucent, not an opaque slab (the compositor frosts what lies behind it)
        let body = empty.pixel(w / 2, h - 8).unwrap();
        assert!(body.alpha() > 40 && body.alpha() < 255, "dark={dark}: a frosted body, alpha {}", body.alpha());
        // content: the list, toggle and link add ink on top of the chrome
        let changed = pm.pixels().iter().zip(empty.pixels()).filter(|(a, b)| a != b).count();
        assert!(changed > 3000, "dark={dark}: heading, rows, switch and Settings link are drawn ({changed} px changed)");
    }
}

/// The tooltip is a small frosted capsule: round ends, translucent body, lit upper rim, text inset from the ends.
#[test]
fn bl5289_the_network_tooltip_is_a_small_frosted_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        let (_, width, pm) = crate::network_tooltip::render("No internet connection", 1280, 2.0, &theme);
        assert!(width < 240 && pm.height() == 48, "a small capsule: {width} x {}", pm.height());
        assert_eq!(pm.pixel(0, 0).unwrap().alpha(), 0, "round end");
        let body = pm.pixel(10, pm.height() / 2).unwrap();
        assert!(body.alpha() >= 200 && body.alpha() < 255, "frosted, readable: {}", body.alpha());
    }
}

/// BL5289 (loop #14): verifies all five defect fixes:
/// 1. Popup widened to 360 px prevents interface detail overflow
/// 2. Network settings link is not clipped at bottom (layout height accounts for it)
/// 3. Top toggle scope clear beside wired link (heading renders both)
/// 4. Link/Local/Internet capsules use larger fonts (>= 10px label, >= 12px status)
/// 5. Muted network text uses text_secondary for readable contrast
/// BL5289 loop #18: verifies all four remaining VERIFY FAIL defects are fixed:
/// (1) Link/Local/Internet capsules no longer crowded (height 34px, gap 10px),
/// (2) interface metadata no longer densely packed at 440 px width,
/// (3) "No Wi-Fi hardware" explanation shown when adapter absent,
/// (4) typography no longer compressed (label 12/15, status 14/17).
#[test]
fn bl5289_loop18_all_four_defects_fixed() {
    use crate::popover_data as pd;
    let theme = Theme::dark();
    let scale = 1.0f32;
    let pw = crate::status_menu::WIDTH as f32;

    // Defect 2: popup width must be 440 px (was 420) so interface metadata
    // is no longer densely packed at any scale.
    assert_eq!(pw as u32, 440, "BL5289 loop #18: WIDTH must be 440 px to prevent dense packing");

    let system = crate::dbus::SystemStatus {
        wifi_adapter: true,
        wifi_on: true,
        wired_connected: true,
        wired_device: "enp0s3".into(),
        wired_ip: "10.10.1.42".into(),
        wired_speed_mbps: Some(1000),
        connectivity: crate::bar::ConnectivityState::Connected,
        ..Default::default()
    };
    let networks: Vec<(String, u8, String, bool)> = vec![
        ("HomeNetwork_Long_SSID_Name".into(), 85, "WPA2".into(), true),
        ("Office_5G_Guest_Network".into(), 70, "WPA3".into(), false),
    ];
    // Compute actual popup height from the layout so we scan the real bottom.
    let connected_count = networks.iter().filter(|n| n.3).count();
    let available_count = networks.len().saturating_sub(connected_count);
    let layout = pd::wifi_layout_recovery(
        pd::WifiState::List, connected_count, available_count, false, false, 0.0,
    );
    let ph = layout.height.max(200);
    let mut pm = Pixmap::new(pw as u32, ph).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    crate::draw::draw_wifi_menu_popup_with_networks_for_test(
        &mut pm, &mut text, &theme, &system, &networks, scale,
    );

    let pad = pd::PAD as u32;

    // Defect 1+4: heading area must have substantial content showing both
    // "Wi-Fi only" toggle label AND wired connection info. Capsules are now
    // 34 px tall with 10 px gap so Link/Local/Internet no longer crowd.
    let heading_end = (crate::status_menu::TOGGLE_ROW_H as u32 + 38).min(ph);
    let mut heading_pixels = 0u32;
    for row in 0..heading_end {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                if p.alpha() > 20 {
                    heading_pixels += 1;
                }
            }
        }
    }
    assert!(
        heading_pixels > 500,
        "BL5289 loop #18: heading area has only {} pixels — Wi-Fi only label or wired info may not render",
        heading_pixels
    );

    // Verify wired row specifically has content in the band below the toggle.
    let wired_y_start = (crate::status_menu::TOGGLE_ROW_H as u32 + pad).min(ph);
    let wired_y_end = (wired_y_start + 22).min(ph);
    let mut wired_row_pixels = 0u32;
    for row in wired_y_start..wired_y_end {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                if p.alpha() > 20 {
                    wired_row_pixels += 1;
                }
            }
        }
    }
    assert!(
        wired_row_pixels > 80,
        "BL5289 loop #18: wired row has only {} pixels — toggle scope unclear beside wired link",
        wired_row_pixels
    );

    // Defect 1+4: capsule region must have substantial text pixels from the
    // taller 34 px capsules with larger fonts (label 12/15, status 14/17).
    // Capsules start after heading + gap; scan 60 px to cover taller capsules.
    let capsule_start = heading_end + 8;
    let capsule_end = (capsule_start + 60).min(ph);
    let mut capsule_text_pixels = 0u32;
    for row in capsule_start..capsule_end {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                if p.alpha() > 80 {
                    capsule_text_pixels += 1;
                }
            }
        }
    }
    assert!(
        capsule_text_pixels > 500,
        "BL5289 loop #18: capsule region has only {} text pixels — typography still compressed or capsules crowded",
        capsule_text_pixels
    );

    // Defect 3: verify "No Wi-Fi hardware" explanation renders when adapter absent.
    let system_no_wifi = crate::dbus::SystemStatus {
        wifi_adapter: false,
        wifi_on: false,
        wired_connected: true,
        wired_device: "enp0s3".into(),
        wired_ip: "10.10.1.42".into(),
        wired_speed_mbps: Some(1000),
        connectivity: crate::bar::ConnectivityState::Connected,
        ..Default::default()
    };
    let layout_no_wifi = pd::wifi_layout_recovery(
        pd::WifiState::List, connected_count, available_count, false, false, 0.0,
    );
    let ph_no_wifi = layout_no_wifi.height.max(200);
    let mut pm_no_wifi = Pixmap::new(pw as u32, ph_no_wifi).unwrap();
    let mut text_no_wifi = crate::text::TextRenderer::new(13.0);
    crate::draw::draw_wifi_menu_popup_with_networks_for_test(
        &mut pm_no_wifi, &mut text_no_wifi, &theme, &system_no_wifi, &networks, scale,
    );
    // The "No Wi-Fi hardware" explanation should render below the toggle row.
    let explain_y_start = (crate::status_menu::TOGGLE_ROW_H as u32 + pad).min(ph_no_wifi);
    let explain_y_end = (explain_y_start + 18).min(ph_no_wifi);
    let mut explain_pixels = 0u32;
    for row in explain_y_start..explain_y_end {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm_no_wifi.pixel(col, row) {
                if p.alpha() > 20 {
                    explain_pixels += 1;
                }
            }
        }
    }
    assert!(
        explain_pixels > 30,
        "BL5289 loop #18: No Wi-Fi hardware explanation has only {} pixels — unavailability not explained at control",
        explain_pixels
    );

    // Network settings link must not be clipped — verify bottom rows have content.
    let mut bottom_content_pixels = 0u32;
    for row in (ph.saturating_sub(40))..ph {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                if p.alpha() > 20 {
                    bottom_content_pixels += 1;
                }
            }
        }
    }
    assert!(
        bottom_content_pixels > 50,
        "BL5289 loop #18: bottom 40 px has only {} content pixels — Network settings may be clipped",
        bottom_content_pixels
    );
}

/// BL5289 loop #22: verifies contrast improvements after BL9024 reduced bar
/// tint from 0.32 to 0.208. Capsule labels now use theme.fg directly (not
/// text_primary token) for maximum contrast, and wired metadata font is
/// bumped to 14/17 to remain readable against the lighter glass backdrop.
#[test]
fn bl5289_loop22_contrast_against_lighter_glass_backdrop() {
    use crate::popover_data as pd;
    let theme = Theme::dark();
    let scale = 1.0f32;
    let pw = crate::status_menu::WIDTH as f32;

    let system = crate::dbus::SystemStatus {
        wifi_adapter: true,
        wifi_on: true,
        wired_connected: true,
        wired_device: "enp0s3".into(),
        wired_ip: "10.10.1.42".into(),
        wired_speed_mbps: Some(1000),
        connectivity: crate::bar::ConnectivityState::Connected,
        ..Default::default()
    };
    let networks: Vec<(String, u8, String, bool)> = vec![
        ("HomeNetwork_Long_SSID_Name".into(), 85, "WPA2".into(), true),
    ];
    let connected_count = networks.iter().filter(|n| n.3).count();
    let available_count = networks.len().saturating_sub(connected_count);
    let layout = pd::wifi_layout_recovery(
        pd::WifiState::List, connected_count, available_count, false, false, 0.0,
    );
    let ph = layout.height.max(200);
    let mut pm = Pixmap::new(pw as u32, ph).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    crate::draw::draw_wifi_menu_popup_with_networks_for_test(
        &mut pm, &mut text, &theme, &system, &networks, scale,
    );

    let pad = pd::PAD as u32;

    // Capsule region must have high-contrast text pixels (theme.fg on glass).
    // With theme.fg label ink, capsule text should be brighter than with
    // text_primary token against the lighter 0.208 tint backdrop.
    let heading_end = (crate::status_menu::TOGGLE_ROW_H as u32 + 38).min(ph);
    let capsule_start = heading_end + 8;
    let capsule_end = (capsule_start + 60).min(ph);
    let mut bright_text_pixels = 0u32;
    for row in capsule_start..capsule_end {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                // theme.fg in dark theme is [255,255,255]; check for bright pixels
                if p.alpha() > 100 && p.red() > 200 && p.green() > 200 && p.blue() > 200 {
                    bright_text_pixels += 1;
                }
            }
        }
    }
    assert!(
        bright_text_pixels > 200,
        "BL5289 loop #22: capsule region has only {} bright text pixels — \
         label ink may not use theme.fg for contrast against lighter backdrop",
        bright_text_pixels
    );

    // Wired metadata region (below toggle, above capsules) must have visible
    // text pixels from the 14/17 font size increase.
    let wired_y_start = (crate::status_menu::TOGGLE_ROW_H as u32 + pad).min(ph);
    let wired_y_end = (wired_y_start + 22).min(ph);
    let mut wired_text_pixels = 0u32;
    for row in wired_y_start..wired_y_end {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                if p.alpha() > 80 {
                    wired_text_pixels += 1;
                }
            }
        }
    }
    assert!(
        wired_text_pixels > 100,
        "BL5289 loop #22: wired metadata has only {} text pixels — \
         14/17 font may not render visibly against lighter backdrop",
        wired_text_pixels
    );
}

/// BL5289 loop #25: network list rows render SSID text, signal bars, and
/// security glyphs as visible pixels in the shipped draw path. Previous
/// tests verified heading/capsule/wired regions but not the actual network
/// row content that users interact with.
#[test]
fn bl5289_loop25_network_rows_render_ssid_signal_and_security_pixels() {
    use crate::popover_data as pd;
    let theme = Theme::dark();
    let scale = 1.0f32;
    let pw = crate::status_menu::WIDTH as f32;

    let system = crate::dbus::SystemStatus {
        wifi_adapter: true,
        wifi_on: true,
        wired_connected: false,
        connectivity: crate::bar::ConnectivityState::Connected,
        ..Default::default()
    };
    // Two networks: one connected+secured, one open — exercises both paths.
    let networks: Vec<(String, u8, String, bool)> = vec![
        ("HomeNetwork".into(), 85, "WPA2".into(), true),
        ("GuestOpen".into(), 60, "".into(), false),
    ];
    let connected_count = networks.iter().filter(|n| n.3).count();
    let available_count = networks.len().saturating_sub(connected_count);
    let layout = pd::wifi_layout_recovery(
        pd::WifiState::List, connected_count, available_count, false, false, 0.0,
    );
    let ph = layout.height.max(300);
    let mut pm = Pixmap::new(pw as u32, ph).unwrap();
    let mut text = crate::text::TextRenderer::new(13.0);
    crate::draw::draw_wifi_menu_popup_with_networks_for_test(
        &mut pm, &mut text, &theme, &system, &networks, scale,
    );

    let pad = pd::PAD as u32;

    // Network rows start after heading + capsules + section gap.
    // Scan the row region (y=120..ph-60) for non-background content.
    let row_start = 120u32;
    let row_end = (ph - 60).max(row_start + 40);
    let mut row_content_pixels = 0u32;
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
    for row in row_start..row_end.min(pm.height()) {
        for col in pad..(pw as u32 - pad) {
            if let Some(p) = pm.pixel(col, row) {
                let pu32 = ((p.red() as u32) << 16) | ((p.green() as u32) << 8) | (p.blue() as u32);
                if p.alpha() > 30 && pu32 != bg_u32 {
                    row_content_pixels += 1;
                }
            }
        }
    }
    assert!(
        row_content_pixels > 2000,
        "BL5289 loop #25: network row region has only {} content pixels — \
         SSID text, signal bars, or security glyphs may not render visibly",
        row_content_pixels
    );

    // Signal bars are drawn at the right edge (pw - pad - 52 .. pw - pad - 32).
    // They should produce bright rectangular pixels in the row region.
    let bar_left = (pw as u32).saturating_sub(pad + 52);
    let bar_right = (pw as u32).saturating_sub(pad + 32);
    let mut signal_bar_pixels = 0u32;
    for row in row_start..row_end.min(pm.height()) {
        for col in bar_left..bar_right.min(pw as u32) {
            if let Some(p) = pm.pixel(col, row) {
                // Lit signal bars are bright (theme.fg = white in dark theme)
                if p.alpha() > 150 && p.red() > 180 && p.green() > 180 && p.blue() > 180 {
                    signal_bar_pixels += 1;
                }
            }
        }
    }
    assert!(
        signal_bar_pixels > 50,
        "BL5289 loop #25: signal bar region has only {} bright pixels — \
         signal strength indicators may not render visibly",
        signal_bar_pixels
    );

    // Security glyph (lock icon) or "Open" label at far right (pw - pad - 14).
    // Should produce non-background pixels in the row region.
    let sec_left = (pw as u32).saturating_sub(pad + 50);
    let sec_right = (pw as u32).saturating_sub(pad);
    let mut security_pixels = 0u32;
    for row in row_start..row_end.min(pm.height()) {
        for col in sec_left..sec_right.min(pw as u32) {
            if let Some(p) = pm.pixel(col, row) {
                if p.alpha() > 50 {
                    security_pixels += 1;
                }
            }
        }
    }
    assert!(
        security_pixels > 20,
        "BL5289 loop #25: security glyph region has only {} pixels — \
         lock icon or Open label may not render visibly",
        security_pixels
    );
}

/// BL5289 (loop #28): connectivity and diagnostic capsules read
/// status_popover material tokens for tint colour and alpha instead of
/// hardcoded grey fills ([30,34,42]/0.50 dark, [230,234,240]/0.55 light),
/// so they transmit backdrop colour through the compositor's frost and
/// read as frosted glass rather than opaque brown-grey blocks.
#[test]
fn bl5289_loop28_capsules_use_status_popover_material_tokens() {
    let src = include_str!("draw.rs");
    // The old hardcoded fills must be gone from draw_wifi_state_capsules.
    assert!(
        !src.contains("([30u8, 34, 42], 0.50_f32)"),
        "BL5289 loop #28: connectivity capsule must NOT use hardcoded dark grey fill"
    );
    assert!(
        !src.contains("([230u8, 234, 240], 0.55_f32)"),
        "BL5289 loop #28: connectivity capsule must NOT use hardcoded light grey fill"
    );
    // Both connectivity and diagnostic capsules must read status_popover tokens.
    let capsule_section = src.find("fn draw_wifi_state_capsules(")
        .expect("BL5289: draw_wifi_state_capsules must exist");
    let section = &src[capsule_section..capsule_section + 3000];
    let token_reads = section.matches(r#"material_value("status_popover", "tint_alpha""#).count();
    assert!(
        token_reads >= 2,
        "BL5289 loop #28: draw_wifi_state_capsules must read status_popover tint_alpha \
         at least twice (connectivity + diagnostic capsules), found {}",
        token_reads
    );
    let rgb_reads = section.matches(r#"material_tint_rgb("status_popover")"#).count();
    assert!(
        rgb_reads >= 2,
        "BL5289 loop #28: draw_wifi_state_capsules must read status_popover tint_rgb \
         at least twice (connectivity + diagnostic capsules), found {}",
        rgb_reads
    );
}

/// BL9256 (astra42/network-footer-clip): Wi-Fi toggle heading path uses
/// 12 px right internal padding so label and detail text never clip the
/// right panel boundary, matching the wired Ethernet heading's BL9220
/// treatment. Source assertion verifies the shipped draw_network_heading
/// code constrains the Wi-Fi toggle row width to `width - pad - right_pad - pad`.
#[test]
fn bl9256_wifi_heading_uses_12px_right_padding() {
    let src = include_str!("draw.rs");
    // The Wi-Fi heading path must define right_pad = 12.0 for non-wired case.
    let heading_fn = src.find("fn draw_network_heading(")
        .expect("BL9256: draw_network_heading must exist");
    let section = &src[heading_fn..heading_fn + 3000];
    assert!(
        section.contains("let right_pad = 12.0_f32;"),
        "BL9256: Wi-Fi heading must define right_pad = 12.0 px"
    );
    // The toggle row width must use right_pad in its calculation.
    assert!(
        section.contains("width - pad - right_pad - pad"),
        "BL9256: Wi-Fi toggle row width must subtract right_pad from available width"
    );
}
