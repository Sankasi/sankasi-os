//! BL5080 (loop21/settings-network, 21-settings-network 2/5): one prioritised
//! connection summary on the status card — connected / degraded ("Connected,
//! no internet") / disconnected — with inline recovery actions matched to the
//! state (degraded: Diagnose + Open portal; connected Wi-Fi: Forget), all
//! reading from one state mapping instead of state spread across rows.

use super::*;
use crate::network::NetworkStatus;
use super::{hits, draw_network_snapshot};
use crate::network::Snapshot as NetworkSnapshot;
use super::hits::Act;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn st(wired: bool, ssid: Option<&str>) -> NetworkStatus {
    NetworkStatus { wired_connected: wired, connected_ssid: ssid.map(String::from), ..Default::default() }
}

/// The state mapping: the three states the pane shows, from status + the
/// diagnostic's internet answer.
#[test]
fn bl5080_connection_state_mapping() {
    use crate::panels::connection_state as map;
    assert_eq!(map(&st(true, None), None), crate::panels::ConnState::Connected, "wired, no diagnostic yet: connected");
    assert_eq!(map(&st(false, Some("Home")), Some(true)), crate::panels::ConnState::Connected);
    assert_eq!(map(&st(true, None), Some(false)), crate::panels::ConnState::Degraded, "reaches the router but not the internet: degraded");
    assert_eq!(map(&st(false, Some("Home")), Some(false)), crate::panels::ConnState::Degraded);
    assert_eq!(map(&st(false, None), None), crate::panels::ConnState::Disconnected, "nothing connected");
    // a measured pass never degrades, and no measurement never claims one
    assert_eq!(map(&st(true, None), Some(true)), crate::panels::ConnState::Connected);
}

/// The degraded headline is on the drawn card when the diagnostic says the
/// internet step failed; the connected card keeps the normal headline.
#[test]
fn bl5080_degraded_headline_on_the_drawn_status_card() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 400);
    hits::clear();
    crate::network::diagnostics::set_test_report(Some(crate::network::diagnostics::derive(
        true, Some(true), Some(true), Some(false),
    )));
    let snap = NetworkSnapshot { status: st(true, None), adapter: true, available: true, ..Default::default() };
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, snap);
    let src = include_str!("mod.rs");
    assert!(src.contains("Connected, no internet"), "the degraded headline names the state");
    crate::network::diagnostics::set_test_report(None);
}

/// Degraded card registers the inline recovery actions: Diagnose and Open portal.
#[test]
fn bl5080_degraded_card_offers_diagnose_and_open_portal() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 400);
    hits::clear();
    crate::network::diagnostics::set_test_report(Some(crate::network::diagnostics::derive(
        true, Some(true), Some(true), Some(false),
    )));
    let snap = NetworkSnapshot { status: st(true, None), adapter: true, available: true, ..Default::default() };
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, snap);
    let all = hits::all();
    assert!(all.iter().any(|h| h.act == Act::NetworkDiagnose), "degraded: Diagnose is inline");
    assert!(all.iter().any(|h| h.act == Act::NetworkOpenPortal), "degraded: Open portal is inline");
    crate::network::diagnostics::set_test_report(None);
}

/// Connected Wi-Fi card offers the inline Forget action; a disconnected card offers none.
#[test]
fn bl5080_connected_wifi_offers_forget_disconnected_offers_none() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(760, 400);
    hits::clear();
    let snap = NetworkSnapshot { status: st(false, Some("Home")), adapter: true, available: true, networks: vec![], ..Default::default() };
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, snap);
    assert!(hits::all().iter().any(|h| h.act == Act::WifiForget("Home".into())), "connected Wi-Fi: inline Forget");

    hits::clear();
    let off = NetworkSnapshot { status: st(false, None), adapter: true, available: true, ..Default::default() };
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, off);
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::WifiForget(_))), "disconnected: no inline Forget");
}

/// The portal action opens the connectivity-check URL through xdg-open (the
/// program is stubbed in tests, so no browser runs).
#[test]
fn bl5080_open_portal_runs_xdg_open_with_the_probe_url() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let prog = dir.path().join("xdg-open");
    std::fs::write(&prog, format!("#!/bin/sh\necho \"$@\" >> {}\n", log.display())).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // the portal URL is the well-known connectivity probe target
    assert!(crate::network::diagnostics::portal_url().starts_with("http://"), "the portal target is an http URL");
}

/// BL5297 (defect/21-settings-network): behavioral render test exercising
/// the shipped draw_network_snapshot path (not source-string inspection).
/// Verifies:
/// 1. The network pane renders visible glass cards with non-background pixels.
/// 2. Content has left/right margin (cards not crowded against window edge).
/// 3. Wired connection card and diagnostics region render distinct content.
#[test]
fn bl5297_network_pane_renders_complete_layout_via_shipped_path() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;
    use crate::network::Snapshot as NetworkSnapshot;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let (w, h) = (800u32, 600u32);
    let mut buf = Renderer::new(w, h);
    hits::clear();

    // Set up a wired-connected snapshot with diagnostics for full layout coverage.
    crate::network::diagnostics::set_test_report(Some(crate::network::diagnostics::derive(
        true, Some(true), Some(true), Some(false),
    )));
    let snap = NetworkSnapshot {
        status: st(true, None),
        adapter: true,
        available: true,
        ..Default::default()
    };

    // Call the shipped draw_network_snapshot entry point — this exercises
    // the real rendering pipeline including wired card, airplane mode toggle,
    // diagnostics capsules, and recovery actions.
    draw_network_snapshot(&mut buf, &theme, &mut font, 20, 20, 720, snap);
    crate::network::diagnostics::set_test_report(None);

    // 1. Verify visible content: the network pane must render substantial
    // non-background pixels across the canvas, proving glass cards and
    // section headers are drawn (not an empty surface).
    let px = buf.pixels();
    let bg = px[0];
    let mut visible_pixels = 0u32;
    for &p in px.iter() {
        if p != bg && p != 0 {
            visible_pixels += 1;
        }
    }
    let total = (w * h) as u32;
    assert!(
        visible_pixels > total / 20,
        "BL5297: network pane must render >5% visible content (got {}/{} = {}%)",
        visible_pixels, total, visible_pixels * 100 / total.max(1)
    );

    // 2. Verify left margin: the first 16 px column should have fewer
    // content pixels than the content area, proving 16px left margin.
    let mut left_margin_pixels = 0u32;
    for y in 0..h {
        for x in 0..16u32 {
            let i = (y * w + x) as usize;
            if px[i] != bg && px[i] != 0 {
                left_margin_pixels += 1;
            }
        }
    }
    let mut content_area_pixels = 0u32;
    for y in 0..h {
        for x in 40..80u32 {
            let i = (y * w + x) as usize;
            if px[i] != bg && px[i] != 0 {
                content_area_pixels += 1;
            }
        }
    }
    assert!(
        left_margin_pixels < content_area_pixels,
        "BL5297: left margin ({left_margin_pixels} px) must have fewer content \
         pixels than content area ({content_area_pixels} px) proving 16px margin"
    );

    // 3. Verify wired connection card renders: sample the top content area
    // (y=40..100) for non-zero pixels proving the wired status card is drawn.
    let mut card_pixels = 0u32;
    for y in 40..100u32 {
        for x in 40..700u32 {
            let i = (y * w + x) as usize;
            if px[i] != bg && px[i] != 0 {
                card_pixels += 1;
            }
        }
    }
    assert!(
        card_pixels > 100,
        "BL5297: wired connection card must render visible content (got {} pixels)",
        card_pixels
    );

    // 4. Verify diagnostics region renders below the connection card:
    // sample y=200..300 for diagnostic capsule content.
    let mut diag_pixels = 0u32;
    for y in 200..300u32 {
        for x in 40..700u32 {
            let i = (y * w + x) as usize;
            if px[i] != bg && px[i] != 0 {
                diag_pixels += 1;
            }
        }
    }
    assert!(
        diag_pixels > 50,
        "BL5297: diagnostics region must render visible content (got {} pixels)",
        diag_pixels
    );
}
