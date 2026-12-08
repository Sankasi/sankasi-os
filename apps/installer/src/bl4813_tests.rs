//! BL4813 (loop8/installer-installer-network, P1): connecting/scan progress is
//! visible on the network card (spinner + plain-language status through the
//! shipped draw path), the offline route stays explicit, and the footer's
//! navigation (Continue offline / Back) holds its position across states.

use super::*;
use crate::interact::{self, Hit};
use crate::network_setup::{AccessPoint, Device, Security, Snapshot, Target};
use crate::state::Step;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

fn wifi_snapshot() -> Snapshot {
    Snapshot {
        devices: vec![Device { interface: "wlan0".into(), wifi: true, connected: false, available: true }],
        access_points: vec![
            AccessPoint { interface: "wlan0".into(), ssid: "Home Wi-Fi".into(), signal: 82, security: Security::Personal, active: false },
        ],
        wifi_enabled: true,
        notice: None,
    }
}

fn drawn(state: &InstallerState, w: u32, h: u32) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(w, h);
    interact::clear_hits();
    draw_frame(&mut buf, &theme, &mut font, state);
    buf
}

fn offline_rect(w: u32, h: u32) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..h as i32).step_by(2) {
        for x in (0..w as i32).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(&Hit::NetworkOffline) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    if x0 == i32::MAX { return (0, 0, 0, 0); }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}

/// BL4813: while a connection is pending the card shows a spinner and a
/// plain-language "Connecting…" status, recorded as evidence through the
/// shipped draw path.
#[test]
fn bl4813_connecting_progress_is_visible() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot = wifi_snapshot();
    s.network.selected = Some(Target::Wifi { interface: "wlan0".into(), ssid: "Home Wi-Fi".into(), security: Security::Personal });
    s.network.busy = true;
    s.network.busy_since = Some(std::time::Instant::now());
    s.network.connecting = true;
    let buf = drawn(&s, 1280, 800);
    let json = interact::dump_json("Network", (0.0, 0.0));
    assert!(json.contains("Connecting…"), "BL4813: connecting status is visible: {json}");
    assert!(buf.pixels().iter().any(|&p| p != 0), "BL4813: the progress card rendered");
}

/// BL4813: a scan (Refresh) shows its own status too — "Scanning networks…".
#[test]
fn bl4813_scanning_progress_is_visible() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot = wifi_snapshot();
    s.network.busy = true;
    s.network.busy_since = Some(std::time::Instant::now());
    let _ = drawn(&s, 1280, 800);
    let json = interact::dump_json("Network", (0.0, 0.0));
    assert!(json.contains("Scanning networks…"), "BL4813: scan status is visible: {json}");
}

/// BL4813: navigation stays in a consistent position — the footer's quiet
/// link (Continue offline when offline, Back otherwise) occupies the same
/// row whether the card is idle or connected, and while a connection is
/// pending the link still occupies its place (drawn, just inert: BL1217
/// keeps busy actions unclickable).
#[test]
fn bl4813_navigation_stays_in_place_between_states() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot = wifi_snapshot();
    let idle = { let _ = drawn(&s, 1280, 800); offline_rect(1280, 800) };
    assert!(idle.3 > 0, "BL4813: the idle card keeps the explicit offline route");
    // A connected card switches the same footer row to Back at the same y.
    s.network.snapshot.devices.push(Device { interface: "eth0".into(), wifi: false, connected: true, available: true });
    let _ = drawn(&s, 1280, 800);
    let mut back_y = i32::MIN;
    for y in (0..800).step_by(2) {
        for x in (0..1280).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(&Hit::Back) { back_y = back_y.max(y); }
        }
    }
    assert!(back_y > i32::MIN, "BL4813: a connected card keeps the footer route (Back)");
    // offline_rect reports the rect top (y0); the scan reports a bottom-edge hit
    // sample inside the 28 px hit, so compare against the same interior row.
    assert!(back_y >= idle.1 && back_y < idle.1 + idle.3, "BL4813: the footer does not jump between idle and connected (idle {:?}, back {})", idle, back_y);
    // While connecting the link stays drawn in place (the label persists in the
    // evidence), even though the hit is intentionally inert (BL1217).
    s.network.snapshot.devices.pop();
    s.network.busy = true;
    s.network.busy_since = Some(std::time::Instant::now());
    s.network.connecting = true;
    let _ = drawn(&s, 1280, 800);
    let json = interact::dump_json("Network", (0.0, 0.0));
    assert!(json.contains("Continue offline"), "BL4813: the offline route stays visible while connecting: {json}");
    assert!(interact::hit_at(idle.0 + 4, idle.1 + 4).is_none(), "BL4813: the inert link takes no clicks while connecting (BL1217)");
}

/// BL4813: the connected card still names itself and keeps the explicit state.
#[test]
fn bl4813_connected_state_is_explicit() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot.devices.push(Device { interface: "eth0".into(), wifi: false, connected: true, available: true });
    let _ = drawn(&s, 1280, 800);
    let json = interact::dump_json("Network", (0.0, 0.0));
    assert!(json.contains("You're connected"), "BL4813: the connected state names itself: {json}");
}
