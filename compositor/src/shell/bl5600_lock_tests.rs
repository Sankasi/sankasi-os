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

// ---- BL9007: the big clock is fully on screen at every scale and with the user picker open (the test machine: 1920x1080 at scale 2) ----

fn frame_at(w: u32, h: u32, scale: u32, picker: bool) -> Vec<u8> {
    use crate::session::user_picker::PickerUser;
    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (w, h),
        scale: scale as f64,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    state.active_user = "robin".into();
    state.display_modes.reduced_motion = true; // the finished frame whatever another test did to the shared clock
    state.lock_prompt.settle_motion();
    if picker {
        let mut roster: Vec<PickerUser> = (0..3).map(|i| PickerUser::user(&format!("user{i}"), &format!("User {i}"), 1000 + i as u32)).collect();
        roster.push(PickerUser::guest());
        state.lock_prompt.activate_switch_user_with(roster, "user0");
        // past the 200 ms crossfade
        state.lock_prompt.picker_t0 = Some(crate::session::lock_extras::now() - std::time::Duration::from_millis(400));
    }
    lock_frame(&state, w, h, scale)
}

/// The rows (top, bottom) holding near-white clock ink in the centre columns above the avatars, or None.
fn clock_ink_rows(f: &[u8], w: u32, h: u32) -> Option<(u32, u32)> {
    let (mut top, mut bottom) = (None, 0);
    for y in 0..(h * 45 / 100) {
        let hit = ((w / 2 - w / 12)..(w / 2 + w / 12)).any(|x| near_white(at(f, w, x as f32, y as f32)));
        if hit {
            top.get_or_insert(y);
            bottom = y;
        }
    }
    top.map(|t| (t, bottom))
}

fn assert_clock_whole(w: u32, h: u32, scale: u32) {
    let plain = frame_at(w, h, scale, false);
    let picker = frame_at(w, h, scale, true);
    let (kt, _) = clock_ink_rows(&picker, w, h).expect("the clock is drawn with the user picker open");
    assert!(kt >= 4, "the clock's digits start on screen with the picker open at {w}x{h} scale {scale} (first ink row {kt})");
    // the digits of the picker view are exactly those of the card view: not one pixel of the band they occupy is erased
    let k = sankasi_toolkit::login_glass::scale_for(w, h);
    let top = (h as f32 * 0.085) as u32;
    let rows = top..top + (100.0 * k) as u32;
    let cols = (w / 2 - w / 10)..(w / 2 + w / 10);
    let (mut ink_plain, mut ink_picker, mut differing) = (0u32, 0u32, 0u32);
    for y in rows.clone() {
        for x in cols.clone() {
            let (a, b) = (at(&plain, w, x as f32, y as f32), at(&picker, w, x as f32, y as f32));
            ink_plain += near_white(a) as u32;
            ink_picker += near_white(b) as u32;
            differing += (a != b) as u32;
        }
    }
    assert!(ink_plain > 200, "the card view draws the digits at {w}x{h} scale {scale} ({ink_plain} ink px)");
    assert_eq!(differing, 0, "the picker view erased part of the digits at {w}x{h} scale {scale}: {ink_picker} ink px of {ink_plain}, {differing} differing px");
}

#[test]
fn bl9007_the_clock_is_whole_with_the_picker_open_at_scale_2_on_1920x1080() {
    assert_clock_whole(1920, 1080, 2);
}

#[test]
fn bl9007_the_clock_is_whole_with_the_picker_open_at_scale_1_and_other_sizes() {
    assert_clock_whole(1920, 1080, 1);
    assert_clock_whole(1280, 720, 1);
    assert_clock_whole(3840, 2160, 2);
    assert_clock_whole(2560, 1440, 2);
}


#[test]
fn bl9007_dumps_the_scale_2_picker_frame_when_asked() {
    // a preview for the review: only when the marker file /tmp/bl5600-dump exists, into the directory it names
    if let Ok(dir) = std::fs::read_to_string("/tmp/bl5600-dump").map(|d| d.trim().to_string()) {
        for (name, picker) in [("lock-card", false), ("lock-picker", true)] {
            let f = frame_at(1920, 1080, 2, picker);
            let mut ppm = b"P6\n1920 1080\n255\n".to_vec();
            for c in f.chunks_exact(4) {
                ppm.extend_from_slice(&c[..3]);
            }
            std::fs::write(format!("{dir}/scale2-{name}.ppm"), ppm).unwrap();
        }
    }
}
