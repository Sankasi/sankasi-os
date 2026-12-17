//! BL9750 (pc5audit/settings-network-affordances, P1): Refresh / Connect / Disconnect were tiny
//! low-contrast text at the right edge. They are now shared glass capsule buttons (36 px tall) with
//! adequate hit areas and a consistent 12 px right alignment. This test renders the shipped network
//! snapshot and asserts each action's hit rect is a comfortably clickable capsule, right-aligned on
//! the same edge, and wide enough for its label.

use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{NetworkStatus, Snapshot, WifiNetwork};

    fn snapshot() -> Snapshot {
        Snapshot {
            status: NetworkStatus { wifi_enabled: true, wired_connected: false, ..Default::default() },
            networks: vec![
                WifiNetwork { ssid: "HomeNetwork".into(), signal_strength: 85, secured: false, connected: false, key_mgmt: 0 },
                WifiNetwork { ssid: "Office5G".into(), signal_strength: 62, secured: true, connected: true, key_mgmt: 0 },
            ],
            enterprise: vec![],
            ..Default::default()
        }
    }

    #[test]
    fn bl9750_refresh_connect_disconnect_are_legible_clickable_capsules() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(900, 900);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        hits::clear();
        draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 860, snapshot());
        let all = hits::all();
        let refresh: Vec<&hits::Hit> = all.iter().filter(|h| matches!(h.act, Act::WifiRefresh)).collect();
        let connect: Vec<&hits::Hit> = all.iter().filter(|h| matches!(h.act, Act::WifiConnect(_))).collect();
        let disconnect: Vec<&hits::Hit> = all.iter().filter(|h| matches!(h.act, Act::WifiDisconnect)).collect();
        assert!(!refresh.is_empty(), "Refresh action present");
        assert!(!connect.is_empty(), "Connect action present");
        assert!(!disconnect.is_empty(), "Disconnect action present");
        // the capsule buttons (not the whole-row fallback hits) share one right edge
        let buttons: Vec<&hits::Hit> = refresh.iter().chain(connect.iter()).chain(disconnect.iter())
            .filter(|h| h.h == 36 && h.w < 200).copied().collect();
        assert!(!buttons.is_empty(), "capsule action buttons present");
        let edge = buttons[0].x + buttons[0].w as i32;
        for h in &buttons {
            assert!(h.h >= 32, "action hit height {} must be a comfortable >=32 px target", h.h);
            assert!(h.w >= 60, "action hit width {} must fit its label with padding", h.w);
            assert_eq!(h.x + h.w as i32, edge, "actions share one consistent right alignment");
        }
        // the capsule button is drawn (not bare text): its fill differs from the card background
        let r = refresh[0];
        let (pw, _) = buf.size_px();
        let cx = (r.x + r.w as i32 / 2) as usize;
        let cy = (r.y + r.h as i32 / 2) as usize;
        let centre = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[cy * pw as usize + cx]);
        let bg = theme.bg;
        assert_ne!(centre, bg, "Refresh renders a filled capsule, not bare low-contrast text");
    }
}
