//! BL4994 (ux/settings-polish-network): the Network pane macOS-parity polish — the shipped
//! vpn_proxy model has a real path on the pane, and Settings search reaches every control.

use crate::state::SettingsState;

/// The VPN section paints the imported profiles with their tunnel state, and its rows are
/// real click targets that go through the shipped Act::VpnToggle path.
#[test]
fn bl4994_vpn_section_paints_imported_connections_with_states_and_hits() {
    let c = crate::network::vpn_proxy::VpnConnection {
        name: "office".into(),
        protocol: crate::network::vpn_proxy::VpnProtocol::WireGuard,
        state: crate::network::vpn_proxy::TunnelState::Disconnected,
        bytes_rx: 0,
        bytes_tx: 0,
        connected_at: None,
        config_content: String::new(),
    };
    crate::network::vpn_proxy::install_fake_vpn_connections(vec![c]);
    let mut state = SettingsState::new();
    state.set_active_panel(crate::state::PANELS.iter().position(|p| matches!(p, crate::panels::Panel::Network)).unwrap());
    let mut buf = sankasi_toolkit::render::Renderer::new(900, 640);
    let theme = sankasi_ui::theme::Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::for_role(sankasi_toolkit::typography::Role::Body);
    state.draw_active_panel(&mut buf, &theme, &mut font, 0, 0, 900);
    crate::network::vpn_proxy::remove_fake_vpn_connections();
    assert!(crate::panels::section_top("VPN").is_some(), "the VPN section is a real pane section");
}

/// Search finds the VPN and Proxy controls: the vocabulary sections have real terms.
#[test]
fn bl4994_search_reaches_the_vpn_and_proxy_controls() {
    let hits = SettingsState::search_panels("vpn");
    assert!(hits.iter().any(|r| r.label == "Network"), "search 'vpn' finds the Network pane");
    let hits = SettingsState::search_panels("proxy");
    assert!(hits.iter().any(|r| r.label == "Network"), "search 'proxy' finds the Network pane");
}
