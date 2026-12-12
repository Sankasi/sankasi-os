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
