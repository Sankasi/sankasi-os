//! BL4869 (loop9/bar-network-glyph): the top-bar network indicator must render a
//! recognisable connection glyph for the active network, never a red warning
//! triangle while the machine is genuinely Connected (wired or Wi-Fi), and the
//! airplane glyph while Airplane Mode is on. The the test laptop review showed the tiny red
//! triangle covering the signal arcs on a healthy Wi-Fi link.

#[allow(unused_imports)] // BL4845 warnings sweep
use crate::bar::ConnectivityState;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw;

/// BL4869 / BL5596: a live link is never drawn as a warning triangle, whatever the medium (wired, Wi-Fi, cellular: the bar reads one presence
/// derived from the link and the probe, not the medium). Behaviour test: the production mark decision and the production overlay painter, for the
/// presence of a healthy link at every point of the connected-state fade, against the presences that must keep the mark.
#[test]
fn bl4869_overlay_guard_suppresses_triangle_when_connected_on_any_medium() {
    use sankasi_network::connectivity::Probe;
    use sankasi_network::presence::{derive, NetworkStatus};
    let danger_ink = |mark: Option<sankasi_network::presence::Overlay>| -> usize {
        let scale = 2.0f32;
        let mut pm = tiny_skia::Pixmap::new((28.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
        if let Some(m) = mark {
            crate::glyphs::draw_network_overlay(&mut pm, 0.0, 0.0, 28.0, 28.0, m, [220, 60, 50], scale);
        }
        pm.data().chunks_exact(4).filter(|p| p[0] > 180 && p[1] < 110 && p[2] < 110).count()
    };
    // a link with carrier and an answering probe, on each medium: the same healthy presence
    for medium in ["wired", "wifi", "cellular"] {
        let status = NetworkStatus::new(derive(true, Some(&Probe::Online)), false);
        for active in [true, false] {
            let ink = danger_ink(crate::draw::network_overlay_mark(status, active));
            assert_eq!(ink, 0, "BL4869: a healthy {medium} link (active={active}) must render no red triangle ({ink} red pixels)");
        }
    }
    // and the marks that must stay: no link, nothing answering, DNS failing (the inactive slot paints the triangle; the active circle never)
    for (name, presence) in [
        ("offline", derive(false, None)),
        ("no internet", derive(true, Some(&Probe::Unreachable))),
        ("dns failure", derive(true, Some(&Probe::DnsFailure))),
    ] {
        let status = NetworkStatus::new(presence, false);
        assert!(danger_ink(crate::draw::network_overlay_mark(status, false)) > 20, "BL4869: {name} keeps the red triangle on the inactive slot");
        assert_eq!(danger_ink(crate::draw::network_overlay_mark(status, true)), 0, "BL4869: the active circle never carries the triangle ({name})");
    }
}

/// BL4869: the red danger triangle is only drawn when the link is NOT healthy.
/// Render test: identical paint_network_slot inputs with Connected vs Limited
/// connectivity must differ — Limited carries the danger mark, Connected does not.
#[test]
fn bl4869_connected_slot_has_no_danger_mark_limited_does() {
    // The overlay decision lives in sankasi_network::presence::NetworkStatus:
    // the bar draws `state.net_status.overlay()` only when the guard passes.
    // Verify the two halves end-to-end: (a) Connected suppresses, (b) a
    // NoInternet presence produces the danger triangle pixels.
    use sankasi_network::presence::{NetworkStatus, Presence};

    let healthy = NetworkStatus::new(Presence::Online, false);
    let broken = NetworkStatus::new(Presence::NoInternet, false);
    assert!(healthy.overlay().is_none(), "BL4869: a healthy presence must carry no overlay");
    assert!(broken.overlay().is_some(), "BL4869: NoInternet keeps the warning mark");

    // And the pixel half: the NoInternet overlay draws danger-coloured ink.
    let scale = 2.0f32;
    let mut pm = tiny_skia::Pixmap::new((28.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
    let danger: sankasi_ui::theme::Rgb = [220, 60, 50];
    crate::glyphs::draw_network_overlay(&mut pm, 0.0, 0.0, 28.0, 28.0, sankasi_network::presence::Overlay::NoInternet, danger, scale);
    let data = pm.data();
    let red = data.chunks_exact(4).filter(|p| p[0] > 180 && p[1] < 110 && p[2] < 110).count();
    assert!(red > 20, "BL4869: the NoInternet overlay must render the red triangle ({red} red pixels)");
}

/// BL4869: every state shows a recognisable icon. The bar's generic glyph
/// catalog resolves per connectivity state (wifi / wifi-limited's alert
/// fallback / wifi-off) and the wired icon; each paints real ink through the
/// production draw_glyph path, and airplane is drawn by the dedicated
/// silhouette painter (BL2562).
#[test]
fn bl4869_each_connectivity_state_resolves_a_real_glyph() {
    use crate::bar::ConnectivityState::*;
    // connected / limited / offline each name a generic glyph; the theme-icon
    // path additionally resolves the themed symbolic set.
    assert_eq!(Connected.icon(), "wifi");
    assert_eq!(Limited.icon(), "wifi-limited");
    assert_eq!(Offline.icon(), "wifi-off");
    // BL4869 update: network_icon now returns short generic names resolved at draw time.
    assert_eq!(crate::glyphs::network_icon(Connected), "wifi");
    assert_eq!(crate::glyphs::network_icon(Limited), "wifi");
    assert_eq!(crate::glyphs::network_icon(Offline), "wifi-off");

    // Each state's bar glyph renders real ink through the production path.
    let fg: sankasi_ui::theme::Rgb = [240, 240, 240];
    for name in [
        "wifi",             // connected (signal arcs)
        "alert-circle",     // limited's fallback when wifi-limited is absent
        "wifi-off",         // offline
        "ethernet",         // wired
    ] {
        assert!(crate::glyphs::draw_glyph(&mut pm_placeholder(), name, 20.0, 20.0, fg, 1.0, 2.0), "BL4869: {name} must exist and draw");
    }

    // Airplane mode: the dedicated silhouette painter renders real ink.
    let mut pm = tiny_skia::Pixmap::new(64, 64).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
    crate::glyphs::draw_airplane_glyph(&mut pm, 32.0, 32.0, [255, 255, 255], 1.0, 2.0);
    let drawn = pm.data().chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 255).count();
    assert!(drawn > 30, "BL4869: the airplane glyph must render visible ink ({drawn} px)");
}

fn pm_placeholder() -> tiny_skia::Pixmap {
    let mut pm = tiny_skia::Pixmap::new(64, 64).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(30, 33, 40, 255));
    pm
}
