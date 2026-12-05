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
