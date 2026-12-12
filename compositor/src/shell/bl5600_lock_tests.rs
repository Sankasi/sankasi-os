//! BL5600: the lock screen in Tahoe Liquid Glass: a vivid backdrop, a large clock fully on screen, a glass avatar circle with the
//! liquid edge, a frosted capsule field, no opaque card and no square tile. Rendered at 1920x1080 and 1280x720.
use super::lock_frame;
use crate::session::lock_switch::{geometry, FIELD_H, FIELD_TOP, FIELD_W, PREMIUM_AVATAR_DIAMETER};
use crate::state::{CompositorState, OutputConfig};

fn frame(w: u32, h: u32) -> Vec<u8> {
    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    state.active_user = "robin".into();
    state.lock_prompt.settle_motion();
    lock_frame(&state, w, h, 1)
}

fn at(f: &[u8], w: u32, x: f32, y: f32) -> [i32; 3] {
    let i = (((y as u32) * w + x as u32) * 4) as usize;
    [f[i] as i32, f[i + 1] as i32, f[i + 2] as i32]
}

fn near_white(p: [i32; 3]) -> bool {
    p.iter().all(|c| *c > 225)
}

fn check(w: u32, h: u32) {
    let f = frame(w, h);
    let k = sankasi_toolkit::login_glass::scale_for(w, h);
    let cx = w as f32 / 2.0;
    // the clock is fully on screen: white ink in the band at 8.5 % of the height, none above it, and none cut at the very top
    let top = h as f32 * 0.085;
    let ink_in = |y0: f32, y1: f32| (y0 as u32..y1 as u32).any(|y| ((cx as u32 - 120)..(cx as u32 + 120)).any(|x| near_white(at(&f, w, x as f32, y as f32))));
    assert!(ink_in(top, top + 120.0 * k), "the clock is drawn at {w}x{h}");
    assert!(!ink_in(0.0, top * 0.6), "nothing is cut off at the top of the screen at {w}x{h}");
    // no opaque dark card: the old card's place beside the avatar is the bright wallpaper, not a dark panel
    let (kk, cy) = geometry(h, 1.0);
    let card_top = cy - 40.0 * kk;
    let beside = at(&f, w, cx - 170.0 * kk, card_top + 20.0 * kk);
    assert!(beside.iter().sum::<i32>() > 300, "no dark card behind the controls at {w}x{h}: {beside:?}");
    // the avatar is a circle: its bounding-box corner is the backdrop (no square tile), while its centre is glass
    let r = PREMIUM_AVATAR_DIAMETER * kk / 2.0;
    let acy = card_top + 68.0 * kk;
    let corner = at(&f, w, cx - r + 2.0, acy - r + 2.0);
    let outside = at(&f, w, cx - r - 30.0 * kk, acy - r + 2.0);
    let d: i32 = (0..3).map(|c| (corner[c] - outside[c]).abs()).sum();
    assert!(d < 90, "a square tile sits behind the avatar at {w}x{h} (diff {d})");
    // the frosted capsule field: lifted from the wallpaper beside it
    let fy = card_top + FIELD_TOP * kk + FIELD_H * kk / 2.0;
    let inside = at(&f, w, cx + FIELD_W * kk / 2.0 - 70.0 * kk, fy);
    let wall = at(&f, w, cx + FIELD_W * kk / 2.0 + 60.0 * kk, fy);
    assert!(inside != wall && inside.iter().sum::<i32>() > 300, "the password capsule is frosted at {w}x{h}: {inside:?} vs {wall:?}");
}

#[test]
fn bl5600_the_lock_screen_is_liquid_glass_at_1920x1080() {
    check(1920, 1080);
}

#[test]
fn bl5600_the_lock_screen_is_liquid_glass_at_1280x720() {
    check(1280, 720);
}
