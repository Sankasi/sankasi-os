//! BL1785: the sidebar's Network status and the pane's status say the same words, from one source.
use super::*;
use crate::network::{NetworkStatus, Snapshot};

fn snapshot(wired: bool, adapter: bool, wifi_on: bool) -> Snapshot {
    Snapshot {
        status: NetworkStatus { wired_connected: wired, wifi_enabled: wifi_on, wired_interface: wired.then(|| "enp3s0".to_string()), ..Default::default() },
        adapter,
        available: true,
        ..Default::default()
    }
}

/// The snapshot with the connected SSID set (or cleared, with `None`): a network is "connected" only with one.
fn with_ssid(snap: &Snapshot, ssid: Option<&str>) -> Snapshot {
    let mut s = snap.clone();
    s.status.connected_ssid = ssid.map(str::to_string);
    s
}

fn sidebar_word() -> String {
    SIDEBAR_SUMMARIES.with(|s| s.borrow_mut().clear());
    let theme = Theme::dark();
    let mut buf = Renderer::new(240, 800);
    buf.clear(theme.bg);
    draw_sidebar_layer(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &crate::state::SettingsState::new(), Some(&sankasi_toolkit::anim::HoverAnim::default()), std::time::Instant::now(), false);
    SIDEBAR_SUMMARIES.with(|s| s.borrow().iter().find(|(l, _)| l == "Network").map(|(_, w)| w.clone())).expect("the Network row shows a state word")
}

fn pane_word() -> String {
    crate::panels::NETWORK_PANE_WORD.with(|w| *w.borrow_mut() = None);
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 700);
    buf.clear(theme.bg);
    crate::panels::draw_network_snapshot(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, crate::network::pane_snapshot());
    crate::panels::NETWORK_PANE_WORD.with(|w| w.borrow().clone()).unwrap()
}

#[test]
fn bl1785_sidebar_and_pane_use_the_same_state_words_in_each_state() {
    for (snap, word) in [
        (snapshot(true, true, true), "Connected"),
        (snapshot(false, true, true), "Not connected"),
        (snapshot(false, false, false), "No adapter"),
    ] {
        crate::network::set_test_snapshot(Some(snap));
        assert_eq!(sidebar_word(), word);
        assert_eq!(pane_word(), word, "pane and sidebar agree");
    }
    crate::network::set_test_snapshot(None);
}

/// BL9883: Wi-Fi is its own pane; its row's state word comes from the Wi-Fi pane's own draw. The pane reads its
/// view through `wifi_data()` only, so a pinned view (snapshot included) is what both the pane and the row see.
/// The radio off reads "Off", on without a network "Not connected".
#[test]
fn bl9883_wifi_sidebar_and_pane_use_the_same_state_words() {
    use crate::panels::Panel;
    for (snap, word) in [
        (snapshot(true, true, true), "Connected"),
        (snapshot(false, true, true), "Not connected"),
        (snapshot(false, false, false), "No adapter"),
    ] {
        let snap = with_ssid(&snap, snap.status.wired_connected.then(|| "HomeNetwork"));
        crate::network::set_test_wifi_info(Some(crate::network::wifi_data::WifiInfo { snap: snap.clone(), ..Default::default() }));
        let theme = Theme::dark();
        let mut buf = Renderer::new(900, 700);
        buf.clear(theme.bg);
        crate::panels::NETWORK_PANE_WORD.with(|w| *w.borrow_mut() = None);
        Panel::Wifi.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
        let pane = crate::panels::NETWORK_PANE_WORD.with(|w| w.borrow().clone()).expect("the Wi-Fi pane records its state word");
        let side = Panel::Wifi.summary_live().unwrap_or_default();
        assert_eq!(pane, word);
        assert_eq!(side, word, "sidebar and pane agree");
    }
    crate::network::set_test_wifi_info(None);
}

/// BL9883: the Wi-Fi pane draws its sections from NetworkManager's own view — the master card, Personal Hotspots,
/// Known Network and Other Networks — and its row's word is the pane's word.
#[test]
fn bl9883_wifi_pane_draws_its_sections_from_the_wireless_view() {
    use crate::network::{wifi_data::{NetSection, WifiInfo}, WifiNetwork};
    let nets = vec![
        WifiNetwork { ssid: "HomeNetwork".into(), signal_strength: 80, secured: true, connected: true, key_mgmt: 0x0004_0000 },
        WifiNetwork { ssid: "Awld".into(), signal_strength: 60, secured: false, connected: false, key_mgmt: 0 },
    ];
    let mut snap = with_ssid(&snapshot(true, true, true), Some("HomeNetwork"));
    snap.networks = nets.clone();
    let info = WifiInfo {
        snap,
        key_mgmt: std::collections::HashMap::new(),
        band: None,
        devices: vec![5],
        ..Default::default()
    };
    let rows = info.rows();
    assert_eq!(rows.iter().filter(|r| r.section == NetSection::Known).map(|r| r.ssid.as_str()).collect::<Vec<_>>(), ["HomeNetwork"], "the connected network leads Known Network");
    assert_eq!(rows.iter().filter(|r| r.section == NetSection::Other).count(), 1, "the open network is the other one");
    assert!(info.hotspots().iter().any(|h| h.name == "Phone or tablet tether"), "the phone tether is listed");
    crate::network::set_test_wifi_info(Some(info));
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 900);
    buf.clear(theme.bg);
    crate::panels::NETWORK_PANE_WORD.with(|w| *w.borrow_mut() = None);
    crate::panels::Panel::Wifi.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
    let word = crate::panels::NETWORK_PANE_WORD.with(|w| w.borrow().clone()).expect("the Wi-Fi pane records its state word");
    assert_eq!(word, "Connected");
    assert_eq!(crate::panels::Panel::Wifi.summary_live().as_deref(), Some("Connected"), "sidebar and pane agree");
    let acts: Vec<_> = crate::panels::hits::all().into_iter().filter_map(|h| match h.act {
        crate::panels::hits::Act::WifiToggle => Some("toggle"),
        crate::panels::hits::Act::WifiConnect(_) => Some("connect"),
        crate::panels::hits::Act::WifiDisconnect => Some("disconnect"),
        crate::panels::hits::Act::WifiRowDetails(_) => Some("details"),
        crate::panels::hits::Act::LearnMore(_) => Some("learn"),
        _ => None,
    }).collect();
    assert!(acts.contains(&"toggle"), "the master switch toggles Wi-Fi: {acts:?}");
    assert!(acts.contains(&"learn"), "the master card's Learn More link is live");
    crate::network::set_test_wifi_info(None);
    crate::network::set_test_snapshot(None);
}

/// BL9883: with no wireless adapter the pane shows its unavailable state, not the Network pane's "Connected by cable" card.
#[test]
fn bl9883_wifi_without_an_adapter_shows_its_unavailable_state() {
    let snap = with_ssid(&snapshot(false, false, false), None);
    crate::network::set_test_wifi_info(Some(crate::network::wifi_data::WifiInfo { snap: snap.clone(), ..Default::default() }));
    let theme = Theme::light();
    let mut buf = Renderer::new(900, 700);
    buf.clear(theme.bg);
    crate::panels::NETWORK_PANE_WORD.with(|w| *w.borrow_mut() = None);
    crate::panels::Panel::Wifi.draw_with_focus(&mut buf, &theme, &mut FontCache::new(13.0), 272, 16, 596, 0);
    assert_eq!(crate::panels::NETWORK_PANE_WORD.with(|w| w.borrow().clone()).as_deref(), Some("No adapter"));
    let hits = crate::panels::hits::all();
    assert!(!hits.iter().any(|h| matches!(h.act, crate::panels::hits::Act::WifiToggle)), "an unavailable radio has no switch");
    crate::network::set_test_wifi_info(None);
}
