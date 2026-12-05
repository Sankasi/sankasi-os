//! A live Reduce Motion sample must settle old hover/focus state permanently.
use sankasi_top_bar_native::{
    glyphs,
    motion::{self, HighlightTransition},
};
use std::time::{Duration, Instant};
fn frame(value: f64, focus: bool) -> Vec<u8> {
    let mut pm = tiny_skia::Pixmap::new(100, 60).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(20, 24, 28, 255));
    if focus {
        glyphs::draw_focus_ring(
            &mut pm,
            8.0,
            8.0,
            60.0,
            32.0,
            [128, 184, 240],
            value as f32,
            1.0,
        );
    } else {
        glyphs::draw_button_states(
            &mut pm,
            8.0,
            8.0,
            60.0,
            32.0,
            motion::button_state(value, 0.0, false),
            [44, 56, 68],
            [68, 104, 144],
            [128, 184, 240],
            1.0,
        );
    }
    pm.data().to_vec()
}
#[test]
fn bl621_reduced_hover_focus_endpoint_cannot_reanimate_when_preference_is_disabled() {
    for focus in [false, true] {
        for target in [false, true] {
            for ms in [1, 17, 70, 139] {
                let start = Instant::now();
                let mut fade = HighlightTransition::settled(!target, start);
                fade.retarget(target, start, false);
                let now = start + Duration::from_millis(ms);
                let endpoint = target as u8 as f64;
                let mid = fade.frame_value(now, false);
                assert_ne!(mid, endpoint);
                assert_eq!(fade.frame_value(now, true), endpoint);
                assert!(!fade.needs_frame(now, true));
                for later in [0, 1, 16, 140, 1000] {
                    let now = now + Duration::from_millis(later);
                    let actual = fade.frame_value(now, false);
                    assert_eq!(
                        actual, endpoint,
                        "focus={focus} target={target} reduce at {ms} ms, then +{later} ms"
                    );
                    assert_eq!(frame(actual, focus), frame(endpoint, focus));
                    assert!(!fade.needs_frame(now, false));
                }
                fade.retarget(!target, now, false);
                assert_eq!(
                    fade.frame_value(now, false),
                    endpoint,
                    "a subsequent new input starts continuously"
                );
                assert!(fade.needs_frame(now, false));
            }
        }
    }
}
