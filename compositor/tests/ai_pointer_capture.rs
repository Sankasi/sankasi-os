//! Capture test: verify the coral AI pointer and action label are rendered
//! during Ask Sankasi step execution. Sets ai_pointer position and ai_action_label
//! on CompositorState, captures a screenshot, draws the AI pointer overlay,
//! and checks that coral pixels (#D86473 = RGB 216,100,115) appear at the
//! pointer location and the label pill is visible nearby.

use sankasi_compositor::shell::{capture_screenshot, draw_ai_pointer_overlay_pub};
use sankasi_compositor::state::{CompositorState, OutputConfig};

const OUT: (u32, u32) = (1920, 1080);
const PILL_BG: [u8; 3] = [31, 31, 31]; // #1F1F1F label pill background

fn make_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: OUT,
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Capture a screenshot and then draw the AI pointer overlay on it.
/// capture_screenshot alone may skip the overlay when there are no
/// surfaces (compose_frame path at scale 1), so we call the overlay
/// drawer explicitly to test the rendering in isolation.
fn capture_with_ai_overlay(state: &CompositorState) -> Vec<u8> {
    let mut frame = capture_screenshot(state).expect("capture should succeed");
    draw_ai_pointer_overlay_pub(&mut frame, OUT.0, OUT.1, 1.0, state);
    frame
}

fn pixel(frame: &[u8], x: u32, y: u32, w: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    if i + 2 < frame.len() {
        [frame[i], frame[i + 1], frame[i + 2]]
    } else {
        [0, 0, 0]
    }
}

/// The colour the pointer is drawn in: Ask Sankasi's coral.
fn accent(_state: &CompositorState) -> [u8; 3] {
    [216, 100, 115] // Ask Sankasi's coral #D86473
}

/// Check if a pixel is approximately the accent (within tolerance for anti-aliasing).
fn is_accentish(state: &CompositorState, p: [u8; 3]) -> bool {
    let a = accent(state);
    (0..3).all(|i| (p[i] as i32 - a[i] as i32).unsigned_abs() <= 30)
}

/// Check if a pixel is approximately the dark pill background.
fn is_pill_bg(p: [u8; 3]) -> bool {
    let dr = (p[0] as i32 - PILL_BG[0] as i32).unsigned_abs();
    let dg = (p[1] as i32 - PILL_BG[1] as i32).unsigned_abs();
    let db = (p[2] as i32 - PILL_BG[2] as i32).unsigned_abs();
    dr <= 25 && dg <= 25 && db <= 25
}

#[test]
fn ai_pointer_accent_circle_visible_on_capture() {
    let mut state = make_state();

    // Position the AI pointer at a known location
    let px: i32 = 400;
    let py: i32 = 300;
    state.ai_pointer = Some((px, py));
    state.ai_last_action_ns = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64,
    );

    let frame = capture_with_ai_overlay(&state);
    assert_eq!(
        frame.len(),
        (OUT.0 * OUT.1 * 4) as usize,
        "frame size mismatch"
    );

    // The coral circle centre should have coral-ish pixels
    let center = pixel(&frame, px as u32, py as u32, OUT.0);
    assert!(
        is_accentish(&state, center),
        "AI pointer centre at ({px},{py}) should be the accent, got {:?}",
        center
    );

    // Check a few points around the circle (radius ~11 px logical at scale 1)
    for (dx, dy) in [(0i32, -8i32), (0, 8), (-8, 0), (8, 0)] {
        let p = pixel(&frame, (px + dx) as u32, (py + dy) as u32, OUT.0);
        assert!(
            is_accentish(&state, p),
            "AI pointer at offset ({dx},{dy}) should be the accent, got {:?}",
            p
        );
    }
}

#[test]
fn ai_pointer_label_pill_visible_after_click() {
    let mut state = make_state();

    let px: i32 = 500;
    let py: i32 = 400;
    state.ai_pointer = Some((px, py));
    state.ai_action_label = Some("Clicked".to_string());
    state.ai_last_action_ns = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64,
    );

    let frame = capture_with_ai_overlay(&state);

    // The label pill is drawn to the right of the pointer circle:
    // pill_x = x + radius + 8*k ≈ px + 19, pill_y ≈ py - 10
    // Scan a small region for the dark pill background colour.
    let mut found_pill = false;
    for dy in -12i32..=12 {
        for dx in 19i32..=80 {
            let p = pixel(&frame, (px + dx) as u32, (py + dy) as u32, OUT.0);
            if is_pill_bg(p) {
                found_pill = true;
                break;
            }
        }
        if found_pill {
            break;
        }
    }
    assert!(
        found_pill,
        "label pill should be visible near AI pointer at ({px},{py}) with label 'Clicked'"
    );
}

#[test]
fn ai_pointer_hidden_after_4s_idle() {
    let mut state = make_state();

    let px: i32 = 600;
    let py: i32 = 500;
    state.ai_pointer = Some((px, py));
    // Set last action to 6 seconds ago (beyond hold + fade)
    let six_secs_ago = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        - 6_000_000_000;
    state.ai_last_action_ns = Some(six_secs_ago);

    let frame = capture_with_ai_overlay(&state);

    // The pointer should NOT be drawn — centre pixel should not be coral
    let center = pixel(&frame, px as u32, py as u32, OUT.0);
    assert!(
        !is_accentish(&state, center),
        "AI pointer should be hidden after 4 s idle, but centre is coral-ish {:?}",
        center
    );
}

fn now_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
}

/// The label is real text (Inter), not dots: white pixels inside the pill, more than a row of dots would give.
#[test]
fn ai_pointer_label_is_drawn_as_text() {
    let mut state = make_state();
    let (px, py) = (500i32, 400i32);
    state.ai_pointer = Some((px, py));
    state.ai_action_label = Some("Clicking Save".to_string());
    state.ai_last_action_ns = Some(now_ns());
    let frame = capture_with_ai_overlay(&state);
    let mut white = 0;
    for dy in -12i32..=16 {
        for dx in 19i32..=130 {
            let p = pixel(&frame, (px + dx) as u32, (py + dy) as u32, OUT.0);
            if p.iter().all(|c| *c > 200) {
                white += 1;
            }
        }
    }
    assert!(
        white > 60,
        "label text should show light pixels, got {white}"
    );
}

/// The overlay fades over the second after the 3 s hold: half way through, the circle is a blend, not the accent.
#[test]
fn ai_pointer_fades_out_after_hold() {
    let mut state = make_state();
    state.ai_pointer = Some((700, 500));
    state.ai_last_action_ns = Some(now_ns() - 3_500_000_000);
    let a = state.ai_overlay_alpha(now_ns()).expect("still fading");
    assert!(a > 0.2 && a < 0.8, "alpha mid fade: {a}");
    state.ai_last_action_ns = Some(now_ns() - 4_200_000_000);
    assert!(state.ai_overlay_alpha(now_ns()).is_none());
    state.ai_last_action_ns = Some(now_ns() - 2_000_000_000);
    assert_eq!(state.ai_overlay_alpha(now_ns()), Some(1.0));
}

/// A click draws a ripple ring around the click point, in the accent.
#[test]
fn ai_pointer_click_ripple_ring_visible() {
    let mut state = make_state();
    let (px, py) = (800i32, 600i32);
    state.ai_pointer = Some((px + 200, py + 200)); // pointer elsewhere
    // Record the ripple timestamp immediately before rendering. The renderer
    // reads SystemTime::now() internally, so we measure the actual age after
    // capture to compute the expected radius deterministically.
    let ripple_ts = now_ns();
    state.ai_click_ripple = Some((px, py, ripple_ts));
    state.ai_last_action_ns = Some(now_ns());
    let frame = capture_with_ai_overlay(&state);
    // Compute the actual age using the renderer's clock (re-read now to match
    // what draw_ai_pointer_overlay_at uses internally). The ring radius formula
    // from shell/mod.rs: r = (9 + 22 * progress) where progress = age_ms / 450.
    let render_now = now_ns();
    let age_ms = render_now.saturating_sub(ripple_ts) / 1_000_000;
    let expected_radius = if age_ms < 450 {
        (9.0 + 22.0 * (age_ms as f32 / 450.0)).round() as i32
    } else {
        31 // animation complete; ring at max radius
    };
    // Search ±2 px around the expected radius for anti-aliasing tolerance.
    let lo = (expected_radius - 2).max(0);
    let hi = expected_radius + 2;
    let hit = (lo..=hi).any(|dx| {
        let p = pixel(&frame, (px + dx) as u32, py as u32, OUT.0);
        p[0] > 120 && p[0] as i32 > p[1] as i32 + 40
    });
    assert!(
        hit,
        "a ripple ring pixel (coral blend) at expected radius {} (age {} ms, searched {}..={})",
        expected_radius, age_ms, lo, hi
    );
}

/// The glide: a move to a far point passes through points on the way (never a jump), and arrives.
#[test]
fn ai_pointer_glides_between_points() {
    let mut state = make_state();
    state.ai_pointer = Some((100, 100));
    state.ai_pointer_target = Some((900, 100));
    let start = now_ns() - 100_000_000;
    state.ai_pointer_anim_start_ns = Some(start);
    state.tick_ai_pointer_animation();
    let (x, _) = state.ai_pointer.unwrap();
    assert!(x > 100 && x < 900, "mid glide x={x}");
    state.ai_pointer_anim_start_ns = Some(now_ns() - 1_000_000_000);
    state.ai_pointer_from = None;
    state.tick_ai_pointer_animation();
    assert_eq!(state.ai_pointer, Some((900, 100)));
}

/// The cached CPU frame (the live path when the GPU hands over) draws the pointer above the desktop and takes it
/// away when it expires, leaving the pixels as they were.
#[test]
fn ai_pointer_cached_frame_draws_and_restores() {
    use sankasi_compositor::shell::{compose_cached, FrameCache};
    let mut state = make_state();
    let mut fc = FrameCache::default();
    compose_cached(&state, &mut fc, true, false, None).unwrap();
    let before = fc.pixels.clone();
    let (px, py) = (640i32, 360i32);
    state.ai_pointer = Some((px, py));
    state.ai_action_label = Some("Clicking Save".to_string());
    state.ai_last_action_ns = Some(now_ns());
    compose_cached(&state, &mut fc, true, false, None).unwrap();
    let at = pixel(&fc.pixels, px as u32, py as u32, OUT.0);
    assert!(
        is_accentish(&state, at),
        "cached frame pointer centre {at:?}"
    );
    assert_ne!(before, fc.pixels);
    // moving it: the old place is the desktop again
    state.ai_pointer = Some((1200, 700));
    state.ai_last_action_ns = Some(now_ns());
    compose_cached(&state, &mut fc, true, false, None).unwrap();
    let old = pixel(&fc.pixels, px as u32, py as u32, OUT.0);
    assert!(
        !is_accentish(&state, old),
        "old place restored, got {old:?}"
    );
    let new = pixel(&fc.pixels, 1200, 700, OUT.0);
    assert!(is_accentish(&state, new), "new place drawn {new:?}");
    // it expires: the frame is the desktop again, as before
    state.ai_last_action_ns = Some(now_ns() - 5_000_000_000);
    compose_cached(&state, &mut fc, true, false, None).unwrap();
    assert_eq!(before, fc.pixels, "after expiry the frame is as it was");
}

/// Draw the pointer with a label at scale `k` on a plain frame and return it with the pill's centre row.
fn pill_frame(k: f32, label: &str) -> (Vec<u8>, i32, i32) {
    let mut state = make_state();
    let (px, py) = (300i32, 200i32);
    state.ai_pointer = Some((px, py));
    state.ai_action_label = Some(label.to_string());
    state.ai_last_action_ns = Some(now_ns());
    let mut frame = vec![90u8; (OUT.0 * OUT.1 * 4) as usize];
    draw_ai_pointer_overlay_pub(&mut frame, OUT.0, OUT.1, k, &state);
    // the pill's centre row: pill_y + pill_h / 2 = y + 4k
    let cy = (py as f32 * k + 4.0 * k).round() as i32;
    (frame, (px as f32 * k) as i32, cy)
}

/// The label pill is one capsule with ONE outline: along its centre row coral shows only at the two ends, and between
/// the ends no row of the pill's body has a coral (vertical stroke) pixel. (It was a rectangle stroke plus two circle
/// strokes: a coral line near each end, inside the caps.)
fn assert_pill_has_no_inner_stroke(k: f32) {
    let (frame, x0, cy) = pill_frame(k, "Clicking Save");
    let coral = |x: i32, y: i32| {
        let p = pixel(&frame, x as u32, y as u32, OUT.0);
        // coral, also blended with the dark fill by the thin stroke's anti-aliasing: red clearly above green
        p[0] as i32 - p[1] as i32 > 28 && p[0] > 70
    };
    // the pill starts right of the pointer circle (11k) and its gap (8k)
    let from = x0 + (19.0 * k) as i32;
    let to = from + (240.0 * k) as i32;
    let edge: Vec<i32> = (from..to).filter(|&x| coral(x, cy)).collect();
    assert!(!edge.is_empty(), "the pill's outline is drawn (k={k})");
    let (xl, xr) = (*edge.first().unwrap(), *edge.last().unwrap());
    let outline = (2.0 * k).ceil() as i32 + 1;
    let inner = (xl + outline + 1)..(xr - outline);
    assert!(
        inner.len() > (20.0 * k) as i32 as usize,
        "a pill with a body (k={k})"
    );
    let band = (5.0 * k) as i32;
    for y in (cy - band)..=(cy + band) {
        for x in inner.clone() {
            assert!(
                !coral(x, y),
                "coral stroke inside the pill's body at ({x},{y}) k={k}: the outline must be one capsule"
            );
        }
    }
    // and the outline at each end is thin: one stroke, not two next to each other
    let left_run = edge
        .iter()
        .take_while(|&&x| x < xl + (6.0 * k) as i32)
        .count() as i32;
    assert!(
        left_run <= outline + 1,
        "single thin outline at the left end, got {left_run} columns (k={k})"
    );
}

#[test]
fn ai_pointer_pill_has_no_interior_vertical_stroke() {
    assert_pill_has_no_inner_stroke(1.0);
}

#[test]
fn ai_pointer_pill_has_no_interior_vertical_stroke_at_scale_2() {
    assert_pill_has_no_inner_stroke(2.0);
}
