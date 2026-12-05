//! BL2649 on rendered frames: the touchpad gesture feedback for a touchpad with no haptics: the 24 px accent arrow at the swipe's origin (fading in 200 ms), the
//! scale badge near the pointer, the 32 px long-press ring completing at the trigger, and nothing with a haptic device.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    gesture_feedback::{Arrow, Badge, Dir, Hold, FADE, HOLD_TRIGGER},
    shell::capture_screenshot,
    shortcut_overlay::standard_ease,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
};
use std::time::{Duration, Instant};

const W: u32 = 640;
const H: u32 = 360;
const BG: u8 = 40;

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2649".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    s.cursor_position = (600.0, 340.0);
    sankasi_compositor::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 0, 0, None, "wp".into());
    sankasi_compositor::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: vec![BG, BG, BG, 255].repeat((W * H) as usize) });
    s
}

fn px(f: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

fn is_accent(p: [u8; 3], accent: [u8; 3]) -> bool {
    (0..3).all(|k| (p[k] as i32 - accent[k] as i32).abs() <= 24)
}

#[test]
fn bl2649_the_swipe_arrow_is_a_24_px_accent_glyph_at_the_origin_pointing_the_way_and_fades_in_200_ms() {
    let accent = sankasi_ui::theme::Theme::dark().accent;
    let origin = (320.0f64, 180.0f64);
    for (dir, tip, tail, wing) in [
        (Dir::Left, (-9i32, 0i32), (9i32, 0i32), (-3i32, 6i32)),
        (Dir::Right, (9, 0), (-9, 0), (3, 6)),
        (Dir::Up, (0, -9), (0, 9), (6, -3)),
        (Dir::Down, (0, 9), (0, -9), (6, 3)),
    ] {
        let mut s = state();
        // starts in the future: full strength however long the frame takes to compose
        s.gesture_feedback.swipe = Some(Arrow { origin, dir, at: Instant::now() + Duration::from_secs(1) });
        let f = capture_screenshot(&s).unwrap();
        let at = |d: (i32, i32)| px(&f, (origin.0 as i32 + d.0) as u32, (origin.1 as i32 + d.1) as u32);
        assert!(is_accent(at(tip), accent) || is_accent(at((tip.0 / 2, tip.1 / 2)), accent), "{dir:?}: the tip is accent");
        assert!(is_accent(at(tail), accent) || is_accent(at((tail.0 / 2, tail.1 / 2)), accent), "{dir:?}: the shaft reaches the tail");
        // the head's wings: accent pixels on both sides of the shaft near the tip
        let wings = [(wing.0, wing.1), (wing.0 * if dir == Dir::Left || dir == Dir::Right { 1 } else { -1 }, wing.1 * if dir == Dir::Left || dir == Dir::Right { -1 } else { 1 })];
        let side = |a: i32, b: i32| (-1..=1).any(|d1| (-1..=1).any(|d2| is_accent(at((a + d1, b + d2)), accent)));
        assert!(side(wings[0].0, wings[0].1) && side(wings[1].0, wings[1].1), "{dir:?}: both wings of the head: {wings:?}");
        // nothing beyond the 24 px box
        assert!(!is_accent(px(&f, (origin.0 + 14.0) as u32, (origin.1 + 14.0) as u32), accent) && px(&f, (origin.0 - 20.0) as u32, (origin.1 - 20.0) as u32) == [BG; 3], "{dir:?}: inside 24 x 24");
    }
    // the fade: the shaft pixel goes from accent to the backdrop over 200 ms on the standard easing (the frame takes a few ms, so bracket it)
    let mut last = f32::MAX;
    for ms in [0u64, 40, 80, 120, 160] {
        let mut s = state();
        let at = Instant::now() - Duration::from_millis(ms);
        s.gesture_feedback.swipe = Some(Arrow { origin, dir: Dir::Left, at });
        let (b, f, a) = (Instant::now(), capture_screenshot(&s).unwrap(), Instant::now());
        let op = |t: Instant| 1.0 - standard_ease(t.saturating_duration_since(at).as_secs_f32() / FADE.as_secs_f32());
        let ch = |op: f32| BG as f32 + (accent[2] as f32 - BG as f32) * op;
        let got = px(&f, origin.0 as u32 + 4, origin.1 as u32)[2] as f32;
        let (lo, hi) = (ch(op(a)).min(ch(op(b))), ch(op(a)).max(ch(op(b))));
        assert!(got >= lo - 8.0 && got <= hi + 8.0, "{ms} ms: shaft {got} outside {lo:.0}..{hi:.0}");
        assert!(last == f32::MAX || got <= last + 8.0, "fading: {last} then {got}");
        last = got;
    }
    let mut s = state();
    s.gesture_feedback.swipe = Some(Arrow { origin, dir: Dir::Left, at: Instant::now() - FADE - Duration::from_millis(5) });
    let plain = capture_screenshot(&state()).unwrap();
    assert_eq!(capture_screenshot(&s).unwrap(), plain, "after 200 ms nothing is left");
}

#[test]
fn bl2649_the_pinch_badge_shows_the_percentage_near_the_pointer_in_caption_text() {
    let mut s = state();
    s.gesture_feedback.pinch = Some(Badge { percent: 150, pos: (300.0, 200.0), ended: None });
    let plain = capture_screenshot(&state()).unwrap();
    let f = capture_screenshot(&s).unwrap();
    // changed pixels lie in a small box at the pointer plus 16 px, and there are ink pixels (the digits) in it
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut ink = 0;
    for y in 0..H {
        for x in 0..W {
            if px(&f, x, y) != px(&plain, x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                if px(&f, x, y).iter().all(|c| *c > 150) {
                    ink += 1;
                }
            }
        }
    }
    assert!(x0 >= 300 + 14 && y0 >= 200 + 14 && x1 <= 300 + 16 + 60 && y1 <= 200 + 16 + 30, "the badge is by the pointer: {x0},{y0} to {x1},{y1}");
    assert!(ink >= 15, "the digits are drawn: {ink} ink pixels");
    assert!(x1 - x0 >= 24 && y1 - y0 >= 12, "a badge, not a dot: {}x{}", x1 - x0, y1 - y0);
    // it fades away after the pinch ends
    s.gesture_feedback.pinch = Some(Badge { percent: 150, pos: (300.0, 200.0), ended: Some(Instant::now() - FADE - Duration::from_millis(5)) });
    assert_eq!(capture_screenshot(&s).unwrap(), plain);
}

#[test]
fn bl2649_the_long_press_ring_is_32_px_in_an_accent_stroke_clockwise_from_12_and_full_at_the_trigger() {
    let accent = sankasi_ui::theme::Theme::dark().accent;
    let (cx, cy) = (320u32, 180u32);
    let ring_at = |held: Duration| {
        let mut s = state();
        s.gesture_feedback.hold = Some(Hold { origin: (cx as f64, cy as f64), started: Instant::now() - held, ended: None });
        capture_screenshot(&s).unwrap()
    };
    // half way (the progress is about a half; the frame takes a few ms): 3 o'clock and 6 o'clock are drawn, 9 o'clock not
    let f = ring_at(HOLD_TRIGGER / 2 + Duration::from_millis(10));
    let at = |f: &[u8], dx: i32, dy: i32| px(f, (cx as i32 + dx) as u32, (cy as i32 + dy) as u32);
    assert!(is_accent(at(&f, 15, 0), accent), "3 o'clock is in the first half turn: {:?}", at(&f, 15, 0));
    assert!(is_accent(at(&f, 0, -15), accent), "12 o'clock is where it starts");
    assert!(!is_accent(at(&f, -15, 0), accent), "9 o'clock is not reached at about half");
    assert!(!is_accent(at(&f, 0, 0), accent), "the ring is hollow");
    assert!(!is_accent(at(&f, 18, 0), accent) && !is_accent(at(&f, 0, 18), accent), "32 px across: nothing outside radius 16");
    // complete at the trigger
    let full = ring_at(HOLD_TRIGGER + Duration::from_millis(40));
    for (dx, dy) in [(15, 0), (0, 15), (-15, 0), (0, -15)] {
        assert!(is_accent(at(&full, dx, dy), accent), "full ring at ({dx},{dy})");
    }
    // early release leaves nothing; a haptic device: nothing at all
    let mut s = state();
    s.gesture_feedback.haptic = true;
    s.gesture_feedback.hold = Some(Hold { origin: (cx as f64, cy as f64), started: Instant::now() - Duration::from_millis(400), ended: None });
    s.gesture_feedback.swipe = Some(Arrow { origin: (100.0, 100.0), dir: Dir::Up, at: Instant::now() });
    s.gesture_feedback.pinch = Some(Badge { percent: 120, pos: (50.0, 50.0), ended: None });
    assert_eq!(capture_screenshot(&s).unwrap(), capture_screenshot(&state()).unwrap(), "a haptic device: the visual stand-ins are off");
}
