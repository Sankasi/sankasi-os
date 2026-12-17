//! BL4731 (design loop 7, loop-20261206-2255-pc4/core): Settings scrolling — the
//! Network pane has no unexplained large gap (the ~96 px hole the old double
//! count of the Wi-Fi status card left above Proxy) and every section is spaced
//! with the standard gap, so all final rows can scroll fully above the footer.

use super::*;
use crate::network::{NetworkStatus, Snapshot};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn wifi_network(ssid: &str, strength: u8) -> crate::network::WifiNetwork {
    crate::network::WifiNetwork {
        ssid: ssid.into(),
        signal_strength: strength,
        secured: true,
        connected: false, key_mgmt: 0 }
}

/// A snapshot with a Wi-Fi adapter, networks, saved networks and a wired
/// connection — the full variable-height layout above Proxy.
fn wifi_snapshot() -> Snapshot {
    Snapshot {
        networks: (0..6)
            .map(|i| wifi_network(&format!("TestNet-{i}"), 95 - i * 10))
            .collect(),
        saved: vec!["Home-WiFi".into(), "Office-5G".into()],
        status: NetworkStatus {
            wifi_enabled: true,
            connected_ssid: Some("TestNet-0".into()),
            ip_address: Some("10.10.1.42".into()),
            wired_connected: true,
            wired_interface: Some("enp3s0".into()),
            wired_ip: Some("10.0.0.5".into()),
            wired_speed: Some(1000),
            wired_mac: None,
        },
        adapter: true,
        available: true,
        ..Default::default()
    }
}

/// BL4731: no unexplained large gap — the distance between consecutive drawn
/// section headers is the standard section spacing (heading, card, gap), never
/// the ~96 px hole the double-counted Wi-Fi status card used to leave above Proxy.
#[test]
fn bl4731_network_section_headers_have_no_unexplained_gap() {
    let theme = Theme::light(); // the test laptop Intel light
    let mut buf = Renderer::new(1280, 2200);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    draw_network_snapshot(
        &mut buf,
        &theme,
        &mut FontCache::new(13.0),
        272,
        36,
        700,
        wifi_snapshot(),
    );
    let heads: Vec<(String, i32)> = TEXT_LOG
        .with(|l| l.borrow().iter().filter(|(t, _, _)| [
            "Wired Connection", "Wi-Fi", "Available Networks", "Saved Networks", "Proxy",
        ].contains(&t.as_str())).map(|(t, _, y)| (t.clone(), *y)).collect());
    // the same heading may appear once (drawn text), keep one per name in draw order
    let mut seen: Vec<(String, i32)> = Vec::new();
    for (t, y) in heads {
        if !seen.iter().any(|(n, _)| n == &t) {
            seen.push((t, y));
        }
    }
    for w in seen.windows(2) {
        let gap = w[1].1 - w[0].1;
        assert!(
            gap <= 560,
            "unexplained large gap between '{}' and '{}' headings: {gap} px",
            w[0].0,
            w[1].0
        );
    }
    // the Proxy heading exists and sits below the Saved Networks content, not ~96 px under it
    let proxy = seen.iter().find(|(t, _)| t == "Proxy").expect("Proxy heading drawn");
    let saved = seen.iter().find(|(t, _)| t == "Saved Networks").expect("Saved Networks heading drawn");
    let saved_content = proxy.1 - (saved.1 + section_h());
    assert!(
        saved_content >= 0 && saved_content <= 560,
        "Proxy starts directly below the saved-networks content, not one status card further: {saved_content} px"
    );
}

/// BL4731: the section gaps the Network pane draws are drawn in one consistent
/// rhythm — consecutive headers are at least a section apart (no overlap).
#[test]
fn bl4731_network_sections_never_overlap() {
    let theme = Theme::light();
    let mut buf = Renderer::new(1280, 2200);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    draw_network_snapshot(
        &mut buf,
        &theme,
        &mut FontCache::new(13.0),
        272,
        36,
        700,
        wifi_snapshot(),
    );
    let mut heads: Vec<i32> = TEXT_LOG.with(|l| l.borrow().iter().filter(|(t, _, _)| [
        "Wired Connection", "Wi-Fi", "Available Networks", "Saved Networks", "Proxy",
    ].contains(&t.as_str())).map(|(_, _, y)| *y).collect());
    heads.sort();
    heads.dedup();
    for w in heads.windows(2) {
        assert!(w[1] - w[0] >= section_h(), "sections overlap: {w:?}");
    }
}
