//! BL1698: the Network pane keeps the wired summary once (BL1809), draws values at primary text over muted labels (BL1809), and its
//! content is packed from the top (the pane does not stretch) and, with a normal scan result, fills at least 60 % of a 1080 px window.
use super::*;
use crate::network::{NetworkStatus, Snapshot};

fn network(ssid: &str, strength: u8) -> crate::network::WifiNetwork {
    crate::network::WifiNetwork { ssid: ssid.into(), signal_strength: strength, secured: true, connected: false, key_mgmt: 0 }
}

fn wired() -> Snapshot {
    Snapshot {
        networks: (0..8).map(|i| network(&format!("Net-{i}"), 90 - i * 8)).collect(),
        saved: vec!["Net-0".into(), "Net-3".into()],
        status: NetworkStatus { wired_connected: true, wired_interface: Some("enp3s0".into()), wired_ip: Some("10.10.1.5".into()), wired_speed: Some(1000), wifi_enabled: true, ..Default::default() },
        adapter: true,
        available: true,
        ..Default::default()
    }
}

#[test]
fn bl1698_at_1080_the_network_pane_has_one_summary_primary_values_and_content_that_fills_the_window_or_its_maximum() {
    let theme = Theme::dark();
    let (w, h) = (1280u32, 1080u32);
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    draw_network_snapshot(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 700, wired());
    let log = TEXT_LOG.with(|l| l.borrow().clone());
    assert_eq!(log.iter().filter(|(t, _, _)| t == "Connected by cable").count(), 1, "one summary block");
    for value in ["enp3s0", "10.10.1.5"] {
        let (_, ink, _) = log.iter().find(|(t, _, _)| t == value).unwrap();
        assert_eq!(*ink, theme.fg, "{value} is drawn in the primary text token");
    }
    let top = 36;
    let content = content_bottom() - top;
    let viewport = h as i32 - top;
    println!("BL1698 content {content} viewport {viewport}");
    assert!(content * 100 >= viewport * 60, "content {content} px of a {viewport} px viewport: at least 60 %");
}
