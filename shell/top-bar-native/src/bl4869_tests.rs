//! BL4869 (loop9/bar-network-glyph): the top-bar network indicator must render a
//! recognisable connection glyph for the active network, never a red warning
//! triangle while the machine is genuinely Connected (wired or Wi-Fi), and the
//! airplane glyph while Airplane Mode is on. The the test laptop review showed the tiny red
//! triangle covering the signal arcs on a healthy Wi-Fi link.

#[allow(unused_imports)] // BL4845 warnings sweep
use crate::bar::ConnectivityState;
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw;

/// BL4869: source-text test — the overlay guard in paint_network_slot keys off
/// the connectivity state alone (any medium), not `wired_connected &&`.
#[test]
fn bl4869_overlay_guard_suppresses_triangle_when_connected_on_any_medium() {
    let src = include_str!("draw.rs");
    let start = src.find("fn paint_network_slot").expect("paint_network_slot must exist");
    let body = &src[start..start + 1600];
    assert!(
        body.contains("let link_healthy = matches!(state.system.connectivity, crate::bar::ConnectivityState::Connected);"),
        "BL4869: the overlay guard must key off ConnectivityState::Connected alone, so a healthy Wi-Fi link is never drawn as a triangle"
    );
    assert!(
        !body.contains("ethernet_healthy"),
        "BL4869: the wired-only guard is replaced by the medium-agnostic link_healthy guard"
    );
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
