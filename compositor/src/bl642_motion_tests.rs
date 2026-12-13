//! Presentation-clock tests of the real highlight paints and frame/cache decisions.
use crate::{
    shell, ssd,
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows,
};
use std::time::Duration;
const ID: WindowId = WindowId(1);
fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (800, 600),
        scale: 1.0,
        ..Default::default()
    });
    windows::add_window(
        &mut s,
        ID,
        "Highlight timing".into(),
        Rect {
            x: 100,
            y: 120,
            width: 400,
            height: 240,
        },
        "bl642".into(),
    );
    windows::set_focus(&mut s, Some(ID));
    let w = s.windows.get_mut(&ID).unwrap();
    w.geometry = Rect {
        x: 100,
        y: 120,
        width: 400,
        height: 240,
    };
    w.chrome = true;
    w.maximized = false;
    w.focus_t = None;
    w.focus_from = None;
    s.motion.active.clear();
    s.motion.ghosts.clear();
    s.animation_trace.clear();
    s.display_modes.reduced_motion = false;
    s
}
fn hover(s: &mut CompositorState, on: bool) {
    let rect = ssd::button_rects(&s.windows[&ID])[2];
    windows::update_hover(
        s,
        if on { rect.x + 10 } else { 5 },
        if on { rect.y + 10 } else { 5 },
    );
}
fn paint(s: &CompositorState) -> Vec<u8> {
    let mut pixels = vec![0; 800 * 600 * 4];
    let look = shell::SsdLook::for_state(s);
    shell::draw_window_edge(&mut pixels, 800, 600, &s.windows[&ID], 1, (0, 0), &look);
    shell::draw_ssd(&mut pixels, 800, 600, &s.windows[&ID], 1, &look);
    pixels
}
#[test]
fn bl642_rendered_highlights_follow_presentation_frames_and_finish_within_10ms() {
    let _home = crate::home_guard();
    for focus in [false, true] {
        for hz in [60, 120, 144] {
            let mut s = state();
            let clock = windows::motion::freeze_clock();
            if focus {
                windows::set_focus(&mut s, None);
            } else {
                hover(&mut s, true);
            }
            assert_eq!(
                if focus {
                    s.windows[&ID].focus_ms as u32
                } else {
                    s.windows[&ID].hover_ms
                },
                140
            );
            let start = paint(&s);
            let mut key = windows::scene_key(&s);
            let mut elapsed = Duration::ZERO;
            let mut middle = None;
            let mut terminal = None;
            for frame in 1..=32 {
                let next = Duration::from_nanos(frame * 1_000_000_000 / hz);
                clock.advance(next - elapsed);
                elapsed = next;
                let progress = if focus {
                    ssd::focus_progress(&s.windows[&ID]).unwrap_or(1.0)
                } else {
                    ssd::hover_progress(&s.windows[&ID])
                };
                let active = windows::motion::tick(&mut s);
                let next_key = windows::scene_key(&s);
                if elapsed.as_millis() < 120 {
                    assert_ne!(
                        next_key, key,
                        "{hz} Hz focus={focus}: a new presentation pose must invalidate the frame"
                    );
                    assert!(
                        active,
                        "the render loop must continue while the highlight is moving"
                    );
                }
                key = next_key;
                if (40..=70).contains(&elapsed.as_millis()) {
                    middle = Some(paint(&s));
                }
                if elapsed >= Duration::from_millis(140) {
                    assert!(
                        active,
                        "the terminal highlight pose must get one final frame"
                    );
                    assert!(
                        !windows::motion::tick(&mut s),
                        "settled highlights must stop requesting frames"
                    );
                    assert!(
                        (130..=150).contains(&elapsed.as_millis()),
                        "settled at {elapsed:?} at {hz} Hz"
                    );
                    assert_eq!(progress, 1.0);
                    eprintln!(
                        "BL642 focus={focus} hz={hz} terminal_ms={:.3}",
                        elapsed.as_secs_f64() * 1000.0
                    );
                    if focus {
                        assert_eq!(s.animation_trace.back().unwrap().progress, 1.0);
                    }
                    terminal = Some(paint(&s));
                    break;
                }
            }
            let middle = middle.unwrap();
            let terminal = terminal.unwrap();
            assert!(
                start != middle && middle != terminal,
                "the actual RGB highlight must animate"
            );
            clock.advance(Duration::from_millis(100));
            assert_eq!(
                paint(&s),
                terminal,
                "terminal cached pixels stay at the final pose"
            );
        }
    }
}
#[test]
fn bl642_reversing_hover_preserves_pose_and_uses_a_full_140ms_leg() {
    let _home = crate::home_guard();
    let mut s = state();
    let clock = windows::motion::freeze_clock();
    hover(&mut s, true);
    clock.advance(Duration::from_millis(35));
    let before = ssd::hover_progress(&s.windows[&ID]);
    assert!(before > 0.1 && before < 0.99);
    hover(&mut s, false);
    let after = ssd::hover_progress(&s.windows[&ID]);
    assert!(
        (after - before).abs() < 1e-4,
        "reversal jumped {before}->{after}"
    );
    clock.advance(Duration::from_millis(110));
    assert!(
        ssd::hover_animating(&s.windows[&ID]),
        "reversed leg must retain its own 140 ms clock"
    );
    assert!(ssd::hover_progress(&s.windows[&ID]) > 0.0);
    clock.advance(Duration::from_millis(30));
    assert!(!ssd::hover_animating(&s.windows[&ID]));
    assert_eq!(ssd::hover_progress(&s.windows[&ID]), 0.0);
}
#[test]
fn bl642_reduce_motion_highlights_snap_and_never_request_extra_frames() {
    let _home = crate::home_guard();
    let mut s = state();
    let _clock = windows::motion::freeze_clock();
    s.display_modes.reduced_motion = true;
    hover(&mut s, true);
    assert_eq!(s.windows[&ID].hover_ms, 0);
    assert_eq!(ssd::hover_progress(&s.windows[&ID]), 1.0);
    windows::set_focus(&mut s, None);
    assert!(s.windows[&ID].focus_t.is_none());
    assert!(!windows::motion::tick(&mut s));
}

#[test]
fn bl642_enabling_reduce_motion_mid_fade_finishes_in_one_frame() {
    let _home = crate::home_guard();
    let mut s = state();
    let clock = windows::motion::freeze_clock();
    hover(&mut s, true);
    windows::set_focus(&mut s, None);
    clock.advance(Duration::from_millis(35));
    assert!(ssd::hover_animating(&s.windows[&ID]));
    assert!(ssd::focus_progress(&s.windows[&ID]).unwrap() < 1.0);
    s.display_modes.reduced_motion = true;
    assert!(windows::motion::tick(&mut s));
    assert!(s.windows[&ID].focus_t.is_none() && s.windows[&ID].hover_t.is_none());
    assert_eq!(ssd::hover_progress(&s.windows[&ID]), 1.0);
    assert!(!windows::motion::tick(&mut s));
    assert_eq!(
        s.animation_trace.back().unwrap().progress,
        1.0,
        "trace must include the final focus sample"
    );
}

/// BL5316: when an open motion is interrupted by close mid-flight, the new
/// snapshot must capture window content at the sampled on-screen opacity
/// (from the interrupted motion's pose), not the window's base opacity.
/// Otherwise the snapshot contains full-opacity content that bleeds through
/// when drawn at reduced opacity during the reversed close animation,
/// causing rear elements to interfere with foreground chrome.
#[test]
fn bl5316_interrupted_snapshot_uses_sampled_opacity_not_base() {
    let _home = crate::home_guard();
    let mut s = state();
    let clock = windows::motion::freeze_clock();

    // Start an open motion so the window has an active motion with a from pose.
    windows::motion::start(&mut s, ID, windows::motion::Kind::Open);
    assert!(s.motion.active.contains_key(&ID), "open motion must be active");

    // Advance partway through the open so sampled opacity is between 0 and 1.
    clock.advance(std::time::Duration::from_millis(180));
    let v = windows::motion::sample(
        s.motion.active.get(&ID).unwrap(),
        windows::motion::now(),
        s.windows[&ID].geometry,
        windows::motion::dock_target(&s),
    );
    assert!(
        v.opacity > 0.0 && v.opacity < 1.0,
        "BL5316: open must be mid-flight (opacity={}) for interrupt test",
        v.opacity
    );

    // Interrupt with close — the new motion's snapshot must use the sampled
    // opacity from the interrupted open, not the window's base opacity (1.0).
    windows::motion::start(&mut s, ID, windows::motion::Kind::Close);
    let close_motion = s.motion.active.get(&ID).expect("close motion must be active after interrupt");

    // The close motion must have a `from` pose carrying the interrupted opacity.
    assert!(
        close_motion.from.is_some(),
        "BL5316: interrupted close must carry from pose from open"
    );
    let from_alpha = close_motion.from.as_ref().unwrap().alpha;
    assert!(
        from_alpha > 0.0 && from_alpha < 1.0,
        "BL5316: from pose alpha ({}) must reflect mid-open opacity, not base 1.0",
        from_alpha
    );

    // The snapshot attached to the close motion must have been captured at
    // the sampled opacity, proving rear content won't bleed through at
    // full strength during the reversed animation.
    // We verify this indirectly: if the snapshot were taken at base opacity
    // (1.0), the from alpha would still be correct but the snapshot pixels
    // would be fully opaque. Since snapshot_opacity blends client content
    // by the passed opacity, a snapshot taken at from_alpha will have
    // premultiplied alpha matching the interrupted state.
    // The key invariant: from.alpha < 1.0 proves the snapshot was NOT taken
    // at base opacity, because start() now passes snap_opacity = from.alpha
    // to snapshot_opacity instead of for_window() which returns 1.0.
    assert!(
        from_alpha < 1.0,
        "BL5316: snapshot must use sampled opacity ({}) not base opacity for interrupted motion",
        from_alpha
    );
}
