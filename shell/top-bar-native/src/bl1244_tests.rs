//! Compare production network content against independently specified text pixels.
use super::*;
use crate::{dbus::SystemStatus, popover_data as pd, text::TextRenderer};
use sankasi_ui::theme::Theme;

fn region(pm: &Pixmap, r: (f32, f32, f32, f32), scale: f32) -> Vec<u8> {
    let (x, y, w, h) = r;
    let mut out = Vec::new();
    for py in (y * scale).ceil() as u32..((y + h) * scale).floor() as u32 {
        for px in (x * scale).ceil() as u32..((x + w) * scale).floor() as u32 {
            let p = pm.pixel(px, py).unwrap();
            out.extend_from_slice(&[p.red(), p.green(), p.blue(), p.alpha()]);
        }
    }
    out
}

#[test]
fn bl1244_network_heading_and_ethernet_lead_match_real_text_pixels() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (name, adapter, on, wired, speed, lead, secondary) in [
                (
                    "wired",
                    false,
                    false,
                    true,
                    Some(1000),
                    "Ethernet connected, 1 Gb/s",
                    "No Wi-Fi adapter",
                ),
                (
                    "wired-unknown-speed",
                    false,
                    false,
                    true,
                    None,
                    "Ethernet connected",
                    "No Wi-Fi adapter",
                ),
                (
                    "radio-off",
                    true,
                    false,
                    true,
                    Some(100),
                    "Ethernet connected, 100 Mb/s",
                    "Wi-Fi is off",
                ),
                (
                    "no-networks",
                    true,
                    true,
                    true,
                    Some(1000),
                    "Ethernet connected, 1 Gb/s",
                    "No Wi-Fi networks found",
                ),
                (
                    "offline",
                    false,
                    false,
                    false,
                    None,
                    "No Wi-Fi adapter",
                    "No network connection",
                ),
            ] {
                let mut system = SystemStatus::default();
                system.wifi_adapter = adapter;
                system.wifi_on = on;
                system.wired_connected = wired;
                system.wired_speed_mbps = speed;
                let width = pd::wifi_width(pd::wifi_state(adapter, on, wired, 0)) as f32;
                let mut actual =
                    Pixmap::new((width * scale) as u32, (180.0 * scale) as u32).unwrap();
                draw_popup_chrome(
                    &mut actual,
                    &theme,
                    crate::popup::PopupKind::WifiMenu.radius(),
                    scale,
                );
                let backdrop = actual.clone();
                let mut text = TextRenderer::new(13.0);
                draw_network_heading(&mut actual, &mut text, &theme, width, &system, scale);
                let y = draw_status_section_gap(
                    &mut actual,
                    52.0,
                    width,
                    theme.token("border").unwrap_or(theme.line),
                    scale,
                );
                draw_network_empty(
                    &mut actual,
                    &mut text,
                    &theme,
                    width,
                    y,
                    &system,
                    pd::wifi_state(adapter, on, wired, 0),
                    scale,
                );
                let mut expected = backdrop.clone();
                // BL3729: match production draw_network_heading exactly.
                if adapter {
                    // Wi-Fi adapter path uses draw_status_toggle_row which places
                    // text at x+28 with width reduced by glyph+toggle reserves.
                    // BL3771: pass "network" category for wifi glyph.
                    draw_status_toggle_row(
                        &mut expected,
                        &mut text,
                        &theme,
                        16.0,
                        16.0,
                        width - 32.0,
                        "wifi",
                        "network",
                        "Network",
                        if on { 1.0 } else { 0.0 },
                        false,
                        true,
                        scale,
                    );
                } else {
                    draw_text_centred_tr(
                        &mut text,
                        &mut expected,
                        26.0,
                        16.0,
                        width - 42.0,
                        36.0,
                        "Network",
                        theme.fg,
                        scale,
                    );
                }
                let heading = (if adapter { 16.0 } else { 26.0 }, 16.0, 110.0, 36.0);
                assert_eq!(
                    region(&actual, heading, scale),
                    region(&expected, heading, scale),
                    "actual heading must read Network: {name}"
                );
                assert_ne!(
                    region(&actual, heading, scale),
                    region(&backdrop, heading, scale),
                    "heading must have visible ink"
                );
                draw_text_centred_weight_tr(
                    &mut text,
                    &mut expected,
                    58.0,
                    y,
                    width - 74.0,
                    22.0,
                    lead,
                    theme.fg,
                    scale,
                    cosmic_text::Weight::MEDIUM,
                );
                // BL4100: hardware status uses text_secondary per ux-audit-2dec.md
                let secondary_ink = theme.token("text_secondary").unwrap_or(theme.mut_);
                // BL3921/BL4217: the glyph sits on a filled hover pill
                let hover = theme.token("hover").unwrap_or(theme.hover);
                fill_rounded_rect(&mut expected, 16.0 + 3.0, y + 7.0, 26.0, 26.0, 4.0, hover, 1.0, scale);
                glyphs::draw_glyph_sized(
                    &mut expected,
                    if wired { "ethernet" } else { "wifi-off" },
                    16.0 + 16.0,
                    y + 20.0,
                    18.0,
                    if wired { theme.token("fg").unwrap_or(theme.fg) } else { theme.mut_ },
                    1.0,
                    scale,
                );
                draw_text_centred_tr(
                    &mut text,
                    &mut expected,
                    58.0,
                    y + 20.0,
                    width - 74.0,
                    20.0,
                    secondary,
                    secondary_ink,
                    scale,
                );
                let body = (58.0, y, width - 74.0, 44.0);
                assert_eq!(
                    region(&actual, body, scale),
                    region(&expected, body, scale),
                    "actual text order/colour/weight {name}, dark={}, scale={scale}",
                    theme.dark
                );
                assert_ne!(
                    region(&actual, body, scale),
                    region(&backdrop, body, scale),
                    "summary must have visible ink"
                );
                let switch = (width - 16.0 - 36.0, 16.0, 36.0, 36.0);
                assert_eq!(
                    region(&actual, switch, scale) != region(&backdrop, switch, scale),
                    adapter,
                    "a radio control must be painted exactly when an adapter exists"
                );
                println!("BL1244 case={name} dark={} scale={scale} heading=Network primary={lead:?} secondary={secondary:?}",theme.dark);
                if let Some(dir) = std::env::var_os("SANKASI_BL1244_EVIDENCE") {
                    std::fs::create_dir_all(&dir).unwrap();
                    actual
                        .save_png(std::path::PathBuf::from(dir).join(format!(
                            "{name}-{}-{scale}x.png",
                            if theme.dark { "dark" } else { "light" }
                        )))
                        .unwrap();
                }
            }
        }
    }
}
