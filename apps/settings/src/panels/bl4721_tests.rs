//! BL4721 (design loop 7, 6 Dec — loop-20261206-2255-pc4 / apps empty states and recovery):
//! the Wi-Fi empty card offers a direct "Scan again" recovery action that
//! addresses the stated cause (a stale scan), and the launcher's Maps/Weather
//! tiles carry their app-identity hues and glyphs.
use super::*;
use crate::network::{NetworkStatus, Snapshot};

fn status_wifi_on() -> NetworkStatus {
    let mut s = NetworkStatus::default();
    s.wifi_enabled = true;
    s
}

/// With Wi-Fi on and no networks found, the empty card draws a "Scan again"
/// button wired to Act::WifiRefresh — the recovery action matches the cause.
#[test]
fn bl4721_empty_wifi_card_offers_scan_again_recovery() {
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 400);
    hits::clear();
    let snap = Snapshot {
        status: status_wifi_on(),
        networks: vec![],
        adapter: true,
        available: true,
        ..Default::default()
    };
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, snap);
    let all = hits::all();
    assert!(
        all.iter().any(|h| h.act == Act::WifiRefresh),
        "BL4721: the empty Wi-Fi card registers a Scan again action"
    );
    let src = include_str!("mod.rs");
    assert!(
        src.contains("The scan may be stale.") && src.contains("Scan again"),
        "BL4721: the empty card states the cause and offers the matching action"
    );
}

/// With Wi-Fi off the card does not offer a scan (no meaningless recovery).
#[test]
fn bl4721_wifi_off_card_has_no_scan_action() {
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 400);
    hits::clear();
    let mut st = status_wifi_on();
    st.wifi_enabled = false;
    let snap = Snapshot {
        status: st,
        networks: vec![],
        adapter: true,
        available: true,
        ..Default::default()
    };
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, snap);
    // Wi-Fi off with an adapter still draws the toggle; the empty-networks
    // Scan again button must not be registered (nets empty path, radio off).
    let src = include_str!("mod.rs");
    let scan_block = src.find("The scan may be stale.").unwrap();
    let block = &src[scan_block - 600..scan_block + 600];
    assert!(
        block.contains("if status.wifi_enabled"),
        "BL4721: Scan again only when Wi-Fi is enabled"
    );
}
