//! Drive the production highlight clock and button painter with deterministic
//! display frames; scheduler load must not change the 140ms contract.
use sankasi_top_bar_native::{
    glyphs::{self, ButtonState},
    motion::HighlightTransition,
};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
fn frame(value: f64, focus: bool, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((40.0 * scale) as u32, (40.0 * scale) as u32).unwrap();
    if focus {
        glyphs::draw_focus_ring(
            &mut pm,
            6.0,
            6.0,
            28.0,
            28.0,
            [149, 195, 246],
            value as f32,
            scale,
        );
    } else {
        glyphs::draw_button_states(
            &mut pm,
            6.0,
            6.0,
            28.0,
            28.0,
            ButtonState {
                hover: value as f32,
                ..Default::default()
            },
            [37, 42, 50],
            [39, 58, 86],
            [149, 195, 246],
            scale,
        );
    }
    pm
}
fn ink(pm: &Pixmap) -> u64 {
    pm.pixels().iter().map(|p| p.alpha() as u64).sum()
}
#[test]
fn bl642_hover_and_focus_frames_complete_at_140ms_within_10ms() {
    let start = Instant::now();
    for focus in [false, true] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for interval in [7, 10, 16] {
                for target in [false, true] {
                    let mut fade = HighlightTransition::settled(!target, start);
                    fade.retarget(target, start, false);
                    let endpoint = ink(&frame(target as u8 as f64, focus, scale));
                    let mut previous = ink(&frame(fade.value(start, false), focus, scale));
                    let mut completed = None;
                    for ms in (0..=180).step_by(interval) {
                        let now = start + Duration::from_millis(ms);
                        let rendered = ink(&frame(fade.frame_value(now, false), focus, scale));
                        if target {
                            assert!(rendered >= previous && rendered <= endpoint);
                        } else {
                            assert!(rendered <= previous);
                        }
                        if !fade.active(now, false) {
                            assert_eq!(
                                rendered, endpoint,
                                "the completion frame must contain the endpoint"
                            );
                            assert!(
                                !fade.needs_frame(now, false),
                                "the endpoint frame stops repaint scheduling"
                            );
                            completed = Some(ms);
                            break;
                        }
                        assert!(
                            fade.needs_frame(now, false),
                            "unfinished highlights keep requesting frames"
                        );
                        previous = rendered;
                    }
                    assert!(
                        completed.unwrap().abs_diff(140) <= 10,
                        "focus={focus} scale={scale} interval={interval}: {completed:?}"
                    );
                    assert!(
                        !fade.needs_frame(start + Duration::from_secs(1), false),
                        "settled highlights stop rendering"
                    );
                }
                let mut fade = HighlightTransition::settled(false, start);
                fade.retarget(true, start, false);
                let full = ink(&frame(1.0, focus, scale));
                let halfway = ink(&frame(
                    fade.value(start + Duration::from_millis(70), false),
                    focus,
                    scale,
                ));
                assert!(
                    halfway > full * 55 / 100 && halfway < full,
                    "standard ease moves quickly then settles, with no snap"
                );
            }
        }
    }
}
#[test]
fn bl642_reversed_hover_and_focus_keep_the_current_painted_intensity() {
    let start = Instant::now();
    for focus in [false, true] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut fade = HighlightTransition::settled(false, start);
            fade.retarget(true, start, false);
            let turn = start + Duration::from_millis(37);
            let before = frame(fade.value(turn, false), focus, scale);
            fade.retarget(false, turn, false);
            assert_eq!(
                before.data(),
                frame(fade.value(turn, false), focus, scale).data(),
                "reversal must not flash to a fully highlighted frame"
            );
            let mut previous = ink(&before);
            for ms in (0..=40).step_by(5) {
                let next = ink(&frame(
                    fade.value(turn + Duration::from_millis(ms), false),
                    focus,
                    scale,
                ));
                assert!(next <= previous);
                previous = next;
            }
            let second = turn + Duration::from_millis(43);
            let before = frame(fade.value(second, false), focus, scale);
            fade.retarget(true, second, false);
            assert_eq!(
                before.data(),
                frame(fade.value(second, false), focus, scale).data(),
                "re-entry must not reset to zero"
            );
            assert_eq!(
                frame(
                    fade.value(second + Duration::from_millis(140), false),
                    focus,
                    scale
                )
                .data(),
                frame(1.0, focus, scale).data()
            );
        }
    }
}
#[test]
fn bl642_reduce_motion_snaps_and_does_not_restart_when_reenabled() {
    let start = Instant::now();
    for focus in [false, true] {
        let mut fade = HighlightTransition::settled(false, start);
        fade.retarget(true, start, false);
        let now = start + Duration::from_millis(37);
        fade.retarget(true, now, true);
        assert_eq!(
            frame(fade.value(now, true), focus, 1.25).data(),
            frame(1.0, focus, 1.25).data()
        );
        assert!(!fade.needs_frame(now, true));
        assert!(!fade.active(now, false));
        fade.retarget(false, now, true);
        assert_eq!(ink(&frame(fade.value(now, true), focus, 1.25)), 0);
        assert!(!fade.needs_frame(now, false));
    }
}
