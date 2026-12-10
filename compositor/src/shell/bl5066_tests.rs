//! BL5066 (loop21/shared-controls): the shortcut overlay's keycaps are one shared
//! illuminated-capsule control, not flat outlined tiles: each cap keeps the 1 px
//! `border` perimeter (continuous, all the way round the 6 px radius) and gains a
//! soft white catch-light inside it (a 16 % inner ring plus a 10 % white wash)
//! so it reads lit, like the BL5038/BL5055 capsules of the bar. Asserted on the
//! shipped `shortcut_overlay::draw` render path with the overlay force-shown.

use super::*;
use crate::state::{CompositorState, OutputConfig};
use crate::shortcut_overlay::ShortcutOverlay;
use std::time::Instant;

fn overlay_state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.shortcut_overlay = ShortcutOverlay::default();
    s.shortcut_overlay.force_show(Instant::now());
    s
}

fn px_at(frame: &[u8], w: u32, x: i32, y: i32) -> [u8; 3] {
    let o = ((y as u32 * w + x as u32) * 4) as usize;
    [frame[o], frame[o + 1], frame[o + 2]]
}

fn frame_of(state: &CompositorState) -> Vec<u8> {
    // a plain backdrop, then the overlay on the shipped path; drawn one second
    // after force_show so the 360 ms fade-in has completed and the overlay is
    // fully opaque (BL5066 measures the settled material, not the entrance)
    let (w, h) = (1920u32, 1080u32);
    let mut px = vec![40u8; (w * h * 4) as usize];
    shortcut_overlay::draw(&mut px, w, h, 1, state, std::time::Instant::now() + std::time::Duration::from_secs(1));
    px
}

/// BL5066: the first card's first cap (Super, the command sign) carries the
/// catch-light: the band 2 px inside the cap's top edge is brighter than the
/// band 10 px below it in the cap's flat middle.
#[test]
fn bl5066_the_keycap_carries_the_illuminated_catch_light() {
    let state = overlay_state();
    let frame = frame_of(&state);
    let l = shortcut_overlay::layout(1920, 1080, 1, 0);
    let card = l.cards[0];
    // the cap cluster is centred at 14 px from the card's top; the first cap is its left half
    let cx = card.0 + (card.2 - shortcut_overlay::KEYCAP) / 2;
    let top = card.1 + 14;
    // sample near the cap's left edge, inside the catch-light ring but clear of
    // the centred command-sign glyph ink, which is brighter than anything else on the cap
    let mid_x = (cx + 4) as i32;
    let lum = |p: [u8; 3]| p[0] as i32 + p[1] as i32 + p[2] as i32;
    let lit = lum(px_at(&frame, 1920, mid_x, top as i32 + 1));
    let flat = lum(px_at(&frame, 1920, mid_x, top as i32 + 12));
    eprintln!("DBG card={:?} capx={}", card, cx);
    for x in cx.saturating_sub(8)..cx + shortcut_overlay::KEYCAP + 8 {
        let p = px_at(&frame, 1920, x as i32, top as i32 + 12);
        eprintln!("DBG x={} rgb={:?}", x, p);
    }
    assert!(
        lit > flat,
        "BL5066: the keycap's inner top edge must be brighter than its flat middle (lit {lit} vs flat {flat})"
    );
}

/// BL5066: the perimeter stays continuous round the corners - the border ring is
/// drawn on the same 6 px radius geometry as the fill, so the cap's left edge
/// pixel at mid-height is still the border, not the backdrop.
#[test]
fn bl5066_the_keycap_perimeter_is_continuous_round_the_corner() {
    let state = overlay_state();
    let frame = frame_of(&state);
    let l = shortcut_overlay::layout(1920, 1080, 1, 0);
    let card = l.cards[0];
    let cx = card.0 + (card.2 - shortcut_overlay::KEYCAP) / 2;
    let top = card.1 + 14;
    let edge = px_at(&frame, 1920, cx as i32, (top + shortcut_overlay::KEYCAP / 2) as i32);
    let bg = px_at(&frame, 1920, cx as i32 - 6, (top + shortcut_overlay::KEYCAP / 2) as i32);
    assert_ne!(
        edge, bg,
        "BL5066: the cap's left-edge perimeter must differ from the backdrop beside it"
    );
}
