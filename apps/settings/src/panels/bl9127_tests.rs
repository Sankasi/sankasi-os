//! BL9127 (astra36/settings-network-group-backing): every Network pane information
//! group uses frosted card backing (tint 0.42 dark / 0.48 light, radius 12 px) so
//! white text never sits on sharp wallpaper. Text uses text_primary ensuring ≥ 4.5:1
//! over the frosted surface per card-glass §4.1.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// BL9127: the status summary card renders through draw_network_frosted_card,
/// producing non-uniform pixel output (frosted glass body + rim) instead of a
/// flat fill that would let wallpaper show through text areas.
#[test]
fn bl9127_status_card_uses_frosted_backing() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let snapshot = crate::network::Snapshot {
        available: true,
        pending: false,
        stopped: false,
        message: None,
        failed: None,
        connecting: None,
        adapter: true,
        enterprise: vec![],
        status: crate::network::NetworkStatus {
            wired_connected: true,
            wired_interface: Some("eth0".into()),
            wired_mac: Some("aa:bb:cc:dd:ee:ff".into()),
            wired_speed: Some(1000),
            wired_ip: Some("10.10.1.10".into()),
            wifi_enabled: true,
            connected_ssid: Some("TestNet".into()),
            ip_address: Some("10.10.1.10".into()),
        },
        networks: vec![],
        saved: vec![],
    };
    let w = 800u32;
    let h = 600u32;
    let mut buf = Renderer::new(w, h);
    // Set glass key so frosted path activates
    sankasi_toolkit::window_focus::set_glass_key(Some([28, 32, 40]));
    draw_network_snapshot(&mut buf, &theme, &mut font, 16, 48, w - 32, snapshot);
    sankasi_toolkit::window_focus::set_glass_key(None);
    // The status card is at y=48, height 64. Sample pixels inside it — a frosted
    // card must produce multiple distinct pixel values (body tint + rim + text ink).
    let card_y = 48u32;
    let card_h = 64u32;
    let mut distinct = std::collections::HashSet::new();
    for dy in 4..card_h.saturating_sub(4) {
        for dx in 20..60 {
            let px = buf.pixels()[((card_y + dy) * w + dx) as usize];
            distinct.insert(px);
        }
    }
    assert!(
        distinct.len() >= 3,
        "BL9127: status card must render frosted glass (≥3 distinct pixel values), got {}",
        distinct.len()
    );
}

/// BL9127: all six information groups in the Network pane use
/// draw_network_frosted_card (not plain draw_card), verified by source inspection.
#[test]
fn bl9127_all_network_groups_use_frosted_card_in_source() {
    let src = include_str!("mod.rs");
    // Find draw_network_snapshot function body
    let fn_start = src.find("pub(crate) fn draw_network_snapshot(")
        .expect("draw_network_snapshot must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_network_snapshot must have matching braces");
    let fn_body = &after[..fn_end];
    // Count draw_card calls (plain, non-frosted) within the Network pane renderer.
    // After BL9127 fix, there should be ZERO plain draw_card calls in this function.
    let plain_draw_card_count = fn_body.matches("draw_card(buf,").count();
    assert_eq!(
        plain_draw_card_count, 0,
        "BL9127: draw_network_snapshot must not use plain draw_card (found {} calls); \
         all groups must use draw_network_frosted_card",
        plain_draw_card_count
    );
    // Verify frosted card calls are present for each group
    let frosted_count = fn_body.matches("draw_network_frosted_card(").count();
    assert!(
        frosted_count >= 6,
        "BL9127: expected ≥6 draw_network_frosted_card calls (status, wifi-status, \
         available-networks, saved-networks, password-editor, wired-config), got {}",
        frosted_count
    );
}

/// BL9127: text_primary (#F4F6F9 in dark theme) achieves ≥ 4.5:1 contrast over
/// the frosted card surface. The compositor's glass blend uses the tint colour
/// directly (not an alpha blend over wallpaper) — the tint [30,32,40] IS the
/// surface colour that text sits on. Light text on this dark surface yields
/// high contrast regardless of wallpaper behind it.
#[test]
fn bl9127_text_primary_contrast_over_frosted_surface() {
    let theme = Theme::dark();
    let text_primary = theme.token("text_primary").unwrap_or([244, 246, 249]);
    // The frosted card tint in dark mode is [30, 32, 40] (from draw_network_frosted_card).
    // This is the effective surface colour that text renders against after the
    // compositor's glass pass; the wallpaper behind is blurred and tinted away.
    let frosted_tint_dark: [u8; 3] = [30, 32, 40];
    let ratio = sankasi_ui::theme::contrast(text_primary, frosted_tint_dark);
    assert!(
        ratio >= 4.5,
        "BL9127: text_primary {:?} must achieve ≥4.5:1 over frosted tint {:?}, got {:.2}:1",
        text_primary, frosted_tint_dark, ratio
    );
}