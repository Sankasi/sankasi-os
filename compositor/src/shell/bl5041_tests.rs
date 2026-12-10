//! BL5041 (loop16/glass-lock-greeter): the lock screen's authentication card wears the
//! shared Liquid Glass `lock_card` material (design/tokens.json material.lock_card, the
//! BL4916/BL4942 shared API) instead of the old hard-coded [28, 38, 50] 0.22 tint with a
//! uniform 0.14 stroke: the card's tint colour and alpha come from the material's tokens
//! and its surface lights are the shared rim light (brightest at the top-left) plus the
//! soft darker bottom inner shadow. Asserted on the shipped `lock_frame` render path.

use super::*;
use crate::state::{CompositorState, OutputConfig};

fn lock_state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.active_user = "robin".into();
    s
}

fn card_geometry(w: u32, h: u32) -> ((f32, f32, f32, f32), f32) {
    let k_raw = 1.0f32;
    let (k, cy) = crate::session::lock_switch::geometry(h, k_raw);
    let card_h = crate::session::lock_switch::CARD_H * k;
    let (x, cw) = crate::session::lock_switch::card_x(w as u32, k);
    ((x, cy - 62.0 * k, cw, card_h), k)
}

fn px_at(frame: &[u8], w: u32, x: i32, y: i32) -> [u8; 3] {
    let o = ((y as u32 * w + x as u32) * 4) as usize;
    [frame[o], frame[o + 1], frame[o + 2]]
}

/// BL5041: the lock card's tint is the `lock_card` material's token tint
/// (16,16,22) at its token alpha (0.32 dark) — not the old hard-coded
/// (28,38,50) at 0.22. Sampled well inside the card's top edge on the shipped
/// frame, where the rim light and bottom shadow do not reach.
#[test]
fn bl5041_the_lock_card_tints_from_the_shared_material_tokens() {
    let state = lock_state();
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (card, k) = card_geometry(1920, 1080);
    let cx = (card.0 + card.2 / 2.0) as i32;
    let sample_y = (card.1 + 12.0 * k) as i32;
    let c = px_at(&frame, 1920, cx, sample_y);
    // the old hard-coded tint mixed [28,38,50] at 0.22 over the dimmed
    // wallpaper; the material's tint mixes [16,16,22] at 0.32: the sampled
    // pixel must sit in the NEW mixture's range, clearly below the old value's
    // channel floor of 28 minus blend, i.e. no channel above 26.
    assert!(
        c[0] < 26 && c[1] < 26,
        "BL5041: the card tint must come from the lock_card material tokens (dark tint 16,16,22 at 0.32), got {:?} at ({},{})",
        c,
        cx,
        sample_y
    );
}

/// BL5041: the shared rim light runs on the card: the inner 1-2 px band at the
/// card's top edge is brighter than the band 4 px below it (the rim fades
/// inward), and the top-left corner band is brighter than the top-right one
/// (brightest at the top-left).
#[test]
fn bl5041_the_lock_card_carries_the_shared_rim_light() {
    let state = lock_state();
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (card, k) = card_geometry(1920, 1080);
    let top = card.1.round() as i32;
    let lum = |p: [u8; 3]| p[0] as i32 + p[1] as i32 + p[2] as i32;
    // inner-edge band (1 px in) vs 4 px below it, away from the corners
    let left_x = (card.0 + 24.0 * k) as i32;
    let edge = lum(px_at(&frame, 1920, left_x, top + 1));
    let inner = lum(px_at(&frame, 1920, left_x, top + 4));
    assert!(
        edge > inner,
        "BL5041: the rim light brightens the card's inner top edge (edge {} vs inner {})",
        edge,
        inner
    );
    // directional: top-left band brighter than the top-right band
    let tl_x = (card.0 + 12.0 * k) as i32;
    let tr_x = (card.0 + card.2 - 12.0 * k) as i32;
    let tl = lum(px_at(&frame, 1920, tl_x, top + 1));
    let tr = lum(px_at(&frame, 1920, tr_x, top + 1));
    assert!(
        tl > tr,
        "BL5041: the rim is brightest at the top-left (tl {} vs tr {})",
        tl,
        tr
    );
}

/// BL5041: the shared bottom inner shadow runs on the card: the band 1 px above
/// the card's bottom edge is darker than the band 5 px above it.
#[test]
fn bl5041_the_lock_card_carries_the_shared_bottom_inner_shadow() {
    let state = lock_state();
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (card, k) = card_geometry(1920, 1080);
    let bottom = (card.1 + card.3).round() as i32;
    // sample near the card's left edge, away from the centred content drawn
    // under the card's bottom (media row, switch-user) that would swamp the
    // shadow's small difference
    let sx = (card.0 + 24.0 * k) as i32;
    let lum = |p: [u8; 3]| p[0] as i32 + p[1] as i32 + p[2] as i32;
    // bottom-1 is the card's antialiased bottom edge; the shadow's band reads
    // from 2 px up (strongest) fading to 10 px up
    let at_bottom = lum(px_at(&frame, 1920, sx, bottom - 2));
    let above = lum(px_at(&frame, 1920, sx, bottom - 9));
    assert!(
        at_bottom < above,
        "BL5041: the bottom inner shadow darkens the card's bottom edge (bottom {} vs above {})",
        at_bottom,
        above
    );
}

/// BL5041: Reduce transparency keeps the opaque fallback exactly as before —
/// the material is not drawn there.
#[test]
fn bl5041_reduce_transparency_keeps_the_opaque_card() {
    let mut state = lock_state();
    state.display_modes.reduced_transparency = true;
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (card, k) = card_geometry(1920, 1080);
    let cx = (card.0 + card.2 / 2.0) as i32;
    let sample_y = (card.1 + 12.0 * k) as i32;
    let c = px_at(&frame, 1920, cx, sample_y);
    let surface = hex3(&state.active_theme.colours.surface);
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 4);
    assert!(
        near(c, surface),
        "BL5041: under Reduce transparency the card stays the opaque surface token {:?}, got {:?}",
        surface,
        c
    );
}
