//! BL5062 (loop20/lock-picker-second-pass): the lock screen and user picker second pass —
//! the card's Liquid Glass carries the material's `saturate` token on the CPU paint path
//! (saturated readable glass, not a grey dim), the avatar wears a neutral border ring (the
//! accent is the ONE focus treatment: the password field's ring and the picker's keyboard
//! ring), and the date sits 16 px under the clock instead of hanging at the card's edge.
//! Asserted on the shipped `lock_frame` render path.

use super::*;
use crate::session::user_picker::PickerUser;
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

fn px_at(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let o = ((y * 1920 + x) * 4) as usize;
    [frame[o], frame[o + 1], frame[o + 2]]
}

fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= t)
}

/// BL5062: the avatar's ring is the neutral border, not the accent — a blue outline read as a
/// focus indicator (greeter-review-4dec.md). Accent stays the one focus colour: the password
/// field's ring and the picker's keyboard ring.
#[test]
fn bl5062_the_avatar_ring_is_neutral_not_accent() {
    let state = lock_state();
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (_, cy) = crate::session::lock_switch::geometry(1080, 1.0);
    let (k, avatar_cy) = (1.0f32, cy + 16.0);
    let r = 48.0;
    let cx = 960u32;
    let top = px_at(&frame, cx, (avatar_cy - r) as u32);
    let border = [52u8, 64, 80];
    let accent = [99u8, 179, 237];
    assert!(near(top, border, 20), "the avatar's top edge is the neutral border ring, got {:?}", top);
    assert!(!near(top, accent, 30), "the avatar ring must not be the accent");
}

/// BL5062: the date sits in the 40 px band under the clock's baseline, with clear space (no
/// secondary ink) between the date and the card's top edge — the old +86 px put the date's ink
/// inside the card's glass at its edge.
#[test]
fn bl5062_the_date_sits_close_under_the_clock_with_a_gap_to_the_card() {
    let state = lock_state();
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (_, cy) = crate::session::lock_switch::geometry(1080, 1.0);
    let secondary = crate::session::lock_switch::token("text_secondary_on_glass").0;
    let ink = |y0: u32, y1: u32| {
        (y0..y1)
            .flat_map(|y| ((960 - 130)..(960 + 130)).map(move |x| (x, y)))
            .filter(|&(x, y)| near(px_at(&frame, x, y), secondary, 30))
            .count()
    };
    let clock_baseline = cy - 120.0;
    let under_clock = ink((clock_baseline + 4.0) as u32, (clock_baseline + 40.0) as u32);
    assert!(under_clock > 8, "the date is drawn in the band under the clock ({under_clock})");
    let card_top = (cy - 62.0) as u32;
    let gap = ink((clock_baseline + 40.0) as u32, card_top);
    assert!(gap < 5, "no date ink hangs at the card's edge ({gap})");
}

/// BL5062: the card's glass is saturated on the CPU paint path — the material's `saturate`
/// token (lock_card 1.6 dark) pushes the wallpaper's colour through the tint, so the card
/// region keeps chroma instead of reading as a grey dim.
#[test]
fn bl5062_the_card_glass_stays_saturated_on_the_cpu_path() {
    let state = lock_state();
    let frame = lock_frame(&state, 1920, 1080, 1);
    let (_, cy) = crate::session::lock_switch::geometry(1080, 1.0);
    // a horizontal band inside the card, clear of the avatar, field and button
    let y = (cy + 16.0) as u32;
    let spread = (0..200)
        .map(|d| {
            let p = px_at(&frame, 720 + d * 3, y);
            let mx = p[0].max(p[1]).max(p[2]);
            let mn = p[0].min(p[1]).min(p[2]);
            (mx - mn) as i32
        })
        .max()
        .unwrap_or(0);
    assert!(spread > 20, "the glass over the wallpaper keeps chroma (max channel spread {spread})");
}

/// BL5062: `saturate_region` is coverage-weighted at the rounded rim and a linear no-op at
/// s = 1.0 — the helper the CPU lock-card path calls.
#[test]
fn bl5062_saturate_region_pushes_chroma_and_respects_the_rounded_rim() {
    let (w, h) = (64u32, 64u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for i in 0..(w * h) as usize {
        px[i * 4] = 100;
        px[i * 4 + 1] = 120;
        px[i * 4 + 2] = 140;
    }
    let rect = (8.0, 8.0, 48.0, 48.0);
    // no-op at 1.0
    let mut same = px.clone();
    saturate_region(&mut same, w, h, rect, 8.0, 1.0);
    assert_eq!(same, px, "s = 1.0 changes nothing");
    // saturated inside: the channels spread further apart
    let mut sat = px.clone();
    saturate_region(&mut sat, w, h, rect, 8.0, 2.0);
    let at = |b: &[u8], x: u32, y: u32| {
        let o = ((y * w + x) * 4) as usize;
        [b[o], b[o + 1], b[o + 2]]
    };
    let c0 = at(&px, 32, 32);
    let c1 = at(&sat, 32, 32);
    let spread = |p: [u8; 3]| p[2] as i32 - p[0] as i32;
    assert!((c1[1] as i32 - c0[1] as i32).abs() <= 4, "the near-luma G channel barely moves: {:?} -> {:?}", c0, c1);
    assert!(spread(c1) > spread(c0), "saturation spreads the channels: {:?} -> {:?}", c0, c1);
    // the corner (outside the rounded rect) is untouched
    let corner = at(&sat, 9, 9);
    assert_eq!(corner, [100, 120, 140], "outside the rounded rim nothing changes");
}

/// BL5062: the picker's keyboard ring is the same accent treatment as the password field's
/// (a faint halo and the 2 px accent on the avatar's edge), not the old white/dark 2-colour
/// stroke — one accent/focus treatment across lock screen and picker.
#[test]
fn bl5062_the_picker_keyboard_ring_is_the_shared_accent() {
    let mut s = lock_state();
    let mut users: Vec<PickerUser> = (0..3)
        .map(|i| PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32))
        .collect();
    users.push(PickerUser::guest());
    s.lock_prompt.activate_switch_user_with(users, "user0");
    s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - std::time::Duration::from_millis(300));
    let f = lock_frame(&s, 1920, 1080, 1);
    let l = crate::shell::lock_picker_paint::layout(&s, 1920, 1080, 1.0);
    let av = l.tiles[0].1;
    let accent = [99u8, 179, 237];
    let edge = px_at(&f, (av.0 + av.2 / 2.0) as u32, av.1 as u32);
    assert!(!near(edge, accent, 30), "no ring without the keyboard, got {:?}", edge);
    s.lock_prompt.picker_key(crate::session::user_picker::PickerKey::Right);
    s.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - std::time::Duration::from_millis(300));
    let g = lock_frame(&s, 1920, 1080, 1);
    let a1 = l.tiles[1].1;
    let edge1 = px_at(&g, (a1.0 + a1.2 / 2.0) as u32, a1.1 as u32);
    assert!(near(edge1, accent, 40), "the keyboard focus carries the shared accent ring, got {:?}", edge1);
    let a0 = l.tiles[0].1;
    assert!(!near(px_at(&g, (a0.0 + a0.2 / 2.0) as u32, a0.1 as u32), accent, 30), "only the focused tile");
}
