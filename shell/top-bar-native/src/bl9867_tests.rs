//! BL9867 (owner, 15 Dec): the Wi-Fi popover said "Connected, no internet" on an online PC5, from a state 14 hours old.
use super::net_status_of;
use crate::bar::ConnectivityState;
use sankasi_network::presence::{write_state_at, NetworkStatus, Presence};
use std::time::{Duration, SystemTime};

#[test]
fn bl9867_a_stale_dns_failure_with_networkmanager_online_is_online() {
    let run = tempfile::tempdir().unwrap();
    let dns = NetworkStatus::new(Presence::DnsFailure, false);
    let now = SystemTime::now();
    // what the popover's line, the mark and the tooltip are drawn from
    let shown = |nm| net_status_of(NetworkStatus::current(run.path()), nm);

    write_state_at(run.path(), dns, now).unwrap();
    assert_eq!(shown(ConnectivityState::Connected).popover_subtitle(), Some("Connected, no internet"), "a current state counts");

    write_state_at(run.path(), dns, now - Duration::from_secs(14 * 3600)).unwrap();
    let s = shown(ConnectivityState::Connected);
    assert_eq!((s.presence, s.popover_subtitle(), s.overlay(), s.tooltip()), (Presence::Online, None, None, None));
    assert_eq!(shown(ConnectivityState::Limited).presence, Presence::NoInternet, "NetworkManager itself says limited");
    assert_eq!(shown(ConnectivityState::Offline).overlay(), None, "unknown: no warning");
}
