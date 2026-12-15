//! BL1434 sections: Wi-Fi status menu toggle row plus Connected / Available sections (look-and-feel.md section 2.4).
use crate::draw::{draw_popup_chrome, draw_status_section_gap, draw_status_toggle_row};
use crate::popover_data as pd;
use tiny_skia::Pixmap;

fn nets() -> Vec<(String, u8, String, bool)> {
    vec![
        ("Cafe".into(), 30, "".into(), false),
        ("Home".into(), 85, "WPA2".into(), true),
        ("Office".into(), 60, "WPA2".into(), false),
    ]
}

#[test]
fn bl1434_connected_network_is_listed_first_in_its_own_section() {
    let n = nets();
    let order = pd::wifi_display_order(&n);
    assert_eq!(order, vec![1, 0, 2], "connected first, scan order kept for the rest");
    // BL5574/BL5407: popup_size uses wifi_capsule_offset() with a synthetic
    // NetworkStatus{presence: Online} (no recovery/subtitle). Match exactly.
    use sankasi_network::presence::{NetworkStatus, Presence};
    let net_status = NetworkStatus { presence: Presence::Online, ..Default::default() };
    let cap_off = pd::wifi_capsule_offset(&net_status);
    let lay = pd::wifi_layout_recovery(pd::WifiState::List, 1, 2, false, false, cap_off);
    let toggle_bottom = pd::PAD + crate::status_menu::TOGGLE_ROW_H;
    let connected_label = lay.connected_label.expect("Connected section caption");
    let gap = lay.section_gap.expect("band between Connected and Available");
    let available_label = lay.available_label.expect("Available section caption");
    assert_eq!(lay.rows.len(), 3);
    assert!(connected_label >= toggle_bottom + crate::status_menu::SECTION_GAP, "sections start below the toggle row and its band");
    assert!(connected_label < lay.rows[0] && lay.rows[0] < gap, "connected row sits in the Connected section");
    assert!(gap < available_label && available_label < lay.rows[1], "available rows sit under the Available caption");
    assert!(lay.rows[1] + pd::ROW_H + 2.0 == lay.rows[2], "34px pitch within a section");
    assert!(lay.link.top >= lay.rows[2] + pd::ROW_H + crate::status_menu::SECTION_GAP);
    assert_eq!(lay.height as f32, (lay.link.top + lay.link.h + pd::PAD).ceil());
    // the popover is sized from the connected count
    let c = pd::PopupContent { wifi_adapter: true, wifi_on: true, wifi_networks: 3, wifi_connected: 1, ..Default::default() };
    assert_eq!(pd::popup_size(crate::popup::PopupKind::WifiMenu, false, &c).1, lay.height);
}

#[test]
fn bl1434_without_a_connected_network_the_list_layout_is_unchanged() {
    for n in [0usize, 3, 8, 30] {
        let lay = pd::wifi_layout(pd::WifiState::List, 0, n);
        assert!(lay.connected_label.is_none() && lay.available_label.is_none() && lay.section_gap.is_none());
        assert_eq!(lay.height, pd::wifi_height(pd::WifiState::List, n));
        assert_eq!(lay.link, pd::wifi_link_row(pd::WifiState::List, n));
    }
    let capped = pd::wifi_layout(pd::WifiState::List, 1, 30);
    assert_eq!(capped.rows.len(), pd::WIFI_MAX_ROWS);
}

#[test]
fn bl1434_render_paints_accent_toggle_and_section_band() {
    for theme in [sankasi_ui::theme::Theme::dark(), sankasi_ui::theme::Theme::light()] {
        let scale = 1.0;
        let w = pd::wifi_width(pd::WifiState::List) as f32;
        let lay = pd::wifi_layout(pd::WifiState::List, 1, 2);
        let mut pm = Pixmap::new(w as u32, lay.height).unwrap();
        draw_popup_chrome(&mut pm, &theme, 10.0, scale);
        let bg = pm.pixel(w as u32 / 2, lay.height / 2).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        // BL3771: pass "network" category for wifi glyph.
        draw_status_toggle_row(&mut pm, &mut text, &theme, pd::PAD, pd::PAD, w - 2.0 * pd::PAD, "wifi", "network", "Network", 1.0, false, true, scale);
        let border = theme.token("border").unwrap_or(theme.line);
        draw_status_section_gap(&mut pm, lay.section_gap.unwrap(), w, border, scale);

        // switch on: accent track inside the 36 x 20 rect from the shared geometry
        let (sx, sy, sw, sh) = pd::wifi_switch_rect(w);
        assert_eq!((sw, sh), (36.0, 20.0));
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let p = pm.pixel((sx + 4.0) as u32, (sy + sh / 2.0) as u32).unwrap();
        assert_eq!([p.red(), p.green(), p.blue()], accent, "on-state track uses the accent token");

        // the hairline between Connected and Available is painted, the neighbouring rows are not
        let mid = (lay.section_gap.unwrap() + crate::status_menu::SECTION_GAP / 2.0) as u32;
        let line = pm.pixel(w as u32 / 2, mid).unwrap();
        assert_ne!(line, bg, "section band hairline must be painted");
        assert_eq!(pm.pixel(w as u32 / 2, mid - 3).unwrap(), bg);
    }
}

/// The production Wi-Fi arm paints both captions, the lists in display order, and a signal glyph per row.
/// BL9858: the sections are Tahoe's Known Networks and Other Networks (wifi_menu.rs), drawn by draw_wifi_menu.
#[test]
fn bl1434_wifi_arm_paints_sections_and_signal_icons() {
    let src = include_str!("draw.rs");
    let start = src.find("crate::popup::PopupKind::WifiMenu => {").expect("WifiMenu arm");
    let end = start + src[start..].find("crate::popup::PopupKind::VolumeMenu").expect("next arm");
    assert!(src[start..end].contains("draw_wifi_menu(state, &mut pixmap, scale)"));
    let f = src.find("pub(crate) fn paint_wifi_menu(").expect("the painter");
    let body = &src[f..f + src[f..].find("\n}\n").unwrap()];
    for needle in ["\"Known Networks\"", "\"Other Networks\"", "wifi_menu_model()", "wm::signal_glyph(row.signal)"] {
        assert!(body.contains(needle) || (needle == "wifi_menu_model()" && src.contains("state.wifi_menu_model()")), "Wi-Fi popover must contain {needle}");
    }
}
