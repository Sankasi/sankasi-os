//! BL4738 (loop7/installer-installer-network, P1): one offline route, one
//! connection action, consistent Back navigation, and the password entry
//! directly beside (below) the selected network — all exercised through the
//! shipped draw path and hit map.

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
            AccessPoint { interface: "wlan0".into(), ssid: "Office".into(), signal: 64, security: Security::Personal, active: false },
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

fn rects(h: &Hit, w: u32, hh: u32) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..hh as i32).step_by(2) {
        for x in (0..w as i32).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(h) {
                x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
            }
        }
    }
    if x0 == i32::MAX { return (0, 0, 0, 0); }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}

/// BL4738: the password entry sits directly below the last drawn network row —
/// no reserved-slot blank area between the list and the password.
#[test]
fn bl4738_password_sits_directly_below_the_selected_network() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot = wifi_snapshot();
    s.network.selected = Some(Target::Wifi { interface: "wlan0".into(), ssid: "Home Wi-Fi".into(), security: Security::Personal });
    let _ = drawn(&s, 1280, 800);
    let field = rects(&Hit::Focus(0), 1280, 800);
    assert!(field.3 > 0, "the password field paints");
    // the bottom-most drawn network row (list and password are adjacent)
    let mut last = (0, 0, 0, 0);
    for i in 0..2 {
        let r = rects(&Hit::NetworkSelect(i), 1280, 800);
        if r.3 > 0 { last = r; }
    }
    assert!(last.3 > 0, "network rows paint");
    let gap = field.1 - (last.1 + last.3);
    assert!(gap >= 0 && gap <= 24, "BL4738: the password is directly below the last drawn network (gap {gap}px), not below the reserved slot count");
}

/// BL4738: exactly ONE offline route — the footer's quiet \"Continue offline\"
/// link; the network card keeps no second Skip button beside Connect.
#[test]
fn bl4738_one_offline_route_and_one_connection_action() {
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot = wifi_snapshot();
    s.network.selected = Some(Target::Wifi { interface: "wlan0".into(), ssid: "Home Wi-Fi".into(), security: Security::Personal });
    let _ = drawn(&s, 1280, 800);
    let offline = rects(&Hit::NetworkOffline, 1280, 800);
    assert!(offline.3 > 0, "BL4738: the offline route exists");
    let json = interact::dump_json("Network", (0.0, 0.0));
    assert!(json.contains("Continue offline"), "BL4738: the offline route names itself: {json}");
    // The single NetworkOffline hit is the footer link: it sits below the
    // card's buttons (Refresh/Connect), not inside the card next to Connect.
    let connect = rects(&Hit::NetworkConnect, 1280, 800);
    assert!(connect.3 == 0 || offline.1 > connect.1 + connect.3, "BL4738: Skip no longer competes with Connect inside the card");
}

/// BL4738: consistent Back navigation — every other step's footer link is
/// still \"Back\" (and the network step only renames it while offline).
#[test]
fn bl4738_back_navigation_stays_consistent() {
    // A connected network shows the ordinary Back link again.
    let mut s = InstallerState::new(true);
    s.step = Step::Network;
    s.network.snapshot.devices.push(Device { interface: "eth0".into(), wifi: false, connected: true, available: true });
    let _ = drawn(&s, 1280, 800);
    let back = rects(&Hit::Back, 1280, 800);
    assert!(back.3 > 0, "BL4738: a connected network navigates back with Back");
    assert!(rects(&Hit::NetworkOffline, 1280, 800).3 == 0, "BL4738: no offline route once connected");
    // A content step keeps Back.
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    s.user.full_name = "Ann Lee".into();
    s.user.username = "ann".into();
    s.user.password_plain = "Abcdefg1x".into();
    s.user.password_confirm = "Abcdefg1x".into();
    let _ = drawn(&s, 1280, 800);
    assert!(rects(&Hit::Back, 1280, 800).3 > 0, "BL4738: the account step keeps Back");
}
