//! Lock screen look: rounded glass card, anti-aliased avatar, round password dots, and the error shake of the field.
//! Geometry mirrors `shell::lock_frame` (1920 x 1080 at scale 1: card top cy-62, avatar centre cy, field at cy+76).

use sankasi_compositor::session::idle_lock::{shake_offset, SHAKE_MS};
use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};

const W: u32 = 1920;
const H: u32 = 1080;

fn state_with(user: &str) -> CompositorState {
    let mut st = CompositorState::new(OutputConfig {
        name: "TEST-1".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    st.active_user = user.to_string();
    st.session_lock_state = SessionLockState::Locked;
    st
}
fn at(px: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

#[test]
fn the_glass_card_has_round_corners_and_a_solid_straight_edge() {
    let px = shell::lock_frame(&state_with("alice"), W, H, 1);
    let (cx, cy) = (W / 2, H / 2);
    let (left, top) = (cx - 170, cy - 62);
    let dist = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap();
    let backdrop = at(&px, 4, 4);
    // the card floats on e4 (look-and-feel 8, BL2234: contact 1/3/0.18 and ambient 18/48/0.30), so its shadow reaches about 90 px past its
    // edge; the backdrop itself is only seen beyond that reach
    assert_eq!(at(&px, left - 120, top - 120), backdrop, "outside the shadow's reach the backdrop is untouched");
    // the card is cut at radius xl (20): the square corner is not the card (which is 40 % darker plus the glass tint), it is the backdrop with
    // only the faint shadow over it, while 40 px in is the card
    assert!(dist(at(&px, left, top), backdrop) <= 6, "the square corner is still the backdrop (under the shadow only): {:?} vs {backdrop:?}", at(&px, left, top));
    let sum = |c: [u8; 3]| c.iter().map(|v| *v as i32).sum::<i32>();
    assert!(sum(at(&px, left + 40, top + 40)) + 8 < sum(at(&px, left, top)), "40 px in is the darkened card, darker than the corner");
    assert_ne!(at(&px, cx, top + 3), at(&px, cx, top - 6), "the top edge is the darkened card");
    assert_ne!(at(&px, left + 3, cy), at(&px, left - 8, cy), "the left edge is the card");
}

#[test]
fn the_avatar_is_a_disc_with_an_accent_ring() {
    let px = shell::lock_frame(&state_with("alice"), W, H, 1);
    // BL2716 (docs/design/avatars.md 5.3): 96 px, its centre 56 px under the card content's top (card_top = cy - 40)
    let (cx, cy) = (W / 2, (H / 2 - 40 + 56));
    assert_eq!(at(&px, cx - 30, cy + 25), [52, 64, 80], "disc fill (the border role), clear of the initial's glyph");
    let ring = at(&px, cx, cy - 47);
    assert!(ring[2] > ring[0] + 40, "accent-blue ring at the rim: {ring:?}");
    assert_ne!(at(&px, cx - 47, cy - 47), [52, 64, 80], "outside the circle at the box corner");
}

#[test]
fn password_dots_are_round_discs_centred_in_the_field() {
    let mut st = state_with("frank");
    for _ in 0..5 {
        st.lock_prompt.type_char('a');
    }
    let px = shell::lock_frame(&st, W, H, 1);
    let (cx, field_cy) = (W / 2, H / 2 - 40 + 148 + 22); // the field starts 32 px lower under the 96 px avatar (BL2716)
    // 5 dots, pitch 14, diameter 8: the middle dot is at cx, its neighbours at cx +- 14
    assert_eq!(at(&px, cx, field_cy), [232, 236, 240], "middle dot centre");
    assert_eq!(at(&px, cx + 14, field_cy), [232, 236, 240], "next dot centre");
    assert_ne!(at(&px, cx + 7, field_cy), [232, 236, 240], "the gap between two dots");
    assert_ne!(at(&px, cx - 3, field_cy - 3), [232, 236, 240], "the diagonal corner of a dot's box is outside the disc");
}

#[test]
fn the_error_shake_swings_damps_and_stops() {
    assert_eq!(shake_offset(0, false), 0.0);
    let mid: Vec<f32> = (10..SHAKE_MS).step_by(10).map(|ms| shake_offset(ms, false)).collect();
    assert!(mid.iter().any(|v| *v > 3.0) && mid.iter().any(|v| *v < -3.0), "swings both ways");
    assert!(mid.iter().all(|v| v.abs() <= 10.0));
    assert!(shake_offset(SHAKE_MS - 10, false).abs() < 0.5, "damped to rest");
    assert_eq!(shake_offset(SHAKE_MS, false), 0.0);
    assert_eq!(shake_offset(100, true), 0.0, "Reduce motion: no movement");
}

#[test]
fn a_wrong_password_moves_the_field_while_it_shakes_and_not_after() {
    let mut st = state_with("bob");
    st.lock_prompt.set_message("Wrong password");
    let still = shell::lock_frame(&st, W, H, 1);
    st.lock_prompt.set_shaking(true);
    assert!(st.lock_prompt.shake_frame() > 0 || st.lock_prompt.shake_elapsed_ms().is_some());
    // first swing at t = 1/12 of the shake is at its peak
    std::thread::sleep(std::time::Duration::from_millis(40));
    let moving = shell::lock_frame(&st, W, H, 1);
    assert_ne!(still, moving, "the field is somewhere else mid-shake");
    st.lock_prompt.set_shaking(false);
    assert_eq!(st.lock_prompt.shake_frame(), 0);
    assert_eq!(still, shell::lock_frame(&st, W, H, 1), "back where it was");
}
