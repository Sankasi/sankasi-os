//! Sample the actual button painter with the same timer/press state used by
//! single-output and multi-output top-bar rendering. No Wayland server needed.
use sankasi_top_bar_native::{
    glyphs,
    motion::{self, HighlightTransition, PressTransition},
};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

fn frame(hover: f64, press: f64, focus: f32, scale: f32) -> Vec<u8> {
    let mut pm = Pixmap::new((80.0 * scale) as u32, (48.0 * scale) as u32).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(16, 20, 24, 255));
    let state = motion::button_state(hover, press, false);
    glyphs::draw_button_states(
        &mut pm,
        8.0,
        8.0,
        56.0,
        32.0,
        state,
        [44, 56, 68],
        [68, 104, 144],
        [128, 184, 240],
        scale,
    );
    glyphs::draw_focus_ring(&mut pm, 8.0, 8.0, 56.0, 32.0, [128, 184, 240], focus, scale);
    pm.data().to_vec()
}

#[test]
fn bl621_press_timer_drives_80ms_rendered_frames_and_then_goes_idle() {
    for scale in [1.0, 1.5, 2.0] {
        let start = Instant::now();
        let mut press = PressTransition::new(start);
        press.retarget(true, start, false);
        let mut tracked = Some(("Volume".into(), press));
        let rest = frame(0.0, 0.0, 0.0, scale);
        let mut different = 0;
        let mut previous = rest.clone();
        for ms in (0..=80).step_by(8) {
            assert!(
                motion::tick_press(&mut tracked, false),
                "timer must request the endpoint frame at {ms}ms"
            );
            let amount = tracked
                .as_mut()
                .unwrap()
                .1
                .frame_value(start + Duration::from_millis(ms), false);
            // BL1002 (later): press feedback follows the shell.press ease-in token, as the compositor title-bar controls do
            let expected = sankasi_motion::registry()
                .event("shell.press")
                .expect("shell.press token")
                .curve
                .eval(ms as f64 / 80.0);
            assert!(
                (amount - expected).abs() < 1e-5,
                "press uses the shell.press curve"
            );
            let actual = frame(0.0, amount, 0.0, scale);
            if actual != previous {
                different += 1;
            }
            if ms > 0 {
                assert_ne!(
                    actual, rest,
                    "press must be visible independently of hover at {ms}ms"
                );
            }
            previous = actual;
        }
        assert!(
            different >= 9,
            "actual painted press frames must change throughout 80ms"
        );
        assert_eq!(previous, frame(0.0, 1.0, 0.0, scale));
        let stride = (80.0 * scale) as usize;
        let center = (((24.0 * scale) as usize) * stride + (32.0 * scale) as usize) * 4;
        assert_eq!(
            &previous[center..center + 4],
            &[68, 104, 144, 255],
            "a full press paints the selected token even without hover"
        );
        assert!(
            !motion::tick_press(&mut tracked, false),
            "held endpoint must stop requesting redraws"
        );
        assert!(tracked.is_some(), "holding retains the pressed state");
        tracked
            .as_mut()
            .unwrap()
            .1
            .retarget(false, start + Duration::from_millis(100), false);
        for ms in (0..=80).step_by(8) {
            assert!(motion::tick_press(&mut tracked, false));
            let amount = tracked
                .as_mut()
                .unwrap()
                .1
                .frame_value(start + Duration::from_millis(100 + ms), false);
            let actual = frame(0.0, amount, 0.0, scale);
            if ms == 80 {
                assert_eq!(actual, rest);
            }
        }
        assert!(!motion::tick_press(&mut tracked, false));
        assert!(
            tracked.is_none(),
            "release must stop the animation timer and discard its state"
        );
    }
}

#[test]
fn bl621_quick_release_reverses_without_a_rendered_jump() {
    let start = Instant::now();
    for ms in [1, 8, 17, 39, 79] {
        let mut press = PressTransition::new(start);
        press.retarget(true, start, false);
        let now = start + Duration::from_millis(ms);
        let before = press.frame_value(now, false);
        let pixels = frame(0.22, before, 0.0, 1.5);
        press.retarget(false, now, false);
        assert_eq!(before, press.frame_value(now, false));
        assert_eq!(pixels, frame(0.22, press.value(now, false), 0.0, 1.5));
        assert!(press.value(now + Duration::from_millis(20), false) < before);
        assert_eq!(
            press.frame_value(now + Duration::from_millis(80), false),
            0.0
        );
    }
}

#[test]
fn bl621_delayed_endpoint_still_paints_then_reduce_motion_stays_settled() {
    let start = Instant::now();
    for target in [false, true] {
        let mut highlight = HighlightTransition::settled(!target, start);
        highlight.retarget(target, start, false);
        let late = start + Duration::from_secs(2);
        assert!(
            highlight.needs_frame(late, false),
            "a delayed hover/focus endpoint still needs one painted frame"
        );
        assert_eq!(highlight.frame_value(late, false), target as u8 as f64);
        assert!(!highlight.needs_frame(late, false));
    }

    let mut press = PressTransition::new(start);
    press.retarget(true, start, false);
    let mut tracked = Some(("Volume".into(), press));
    assert!(motion::tick_press(&mut tracked, false));
    assert_eq!(
        tracked
            .as_mut()
            .unwrap()
            .1
            .frame_value(start + Duration::from_secs(2), false),
        1.0
    );
    assert!(!motion::tick_press(&mut tracked, false));
    let mut press = PressTransition::new(start);
    press.retarget(true, start, false);
    let now = start + Duration::from_millis(10);
    assert!(press.value(now, false) < 1.0);
    assert_eq!(press.frame_value(now, true), 1.0);
    assert!(!press.needs_frame(true));
    assert_eq!(
        press.frame_value(now + Duration::from_millis(1), false),
        1.0,
        "turning Reduce Motion off cannot restart the completed press"
    );
    press.retarget(false, now, true);
    assert_eq!(press.frame_value(now, true), 0.0);
}

#[test]
fn bl621_hover_and_focus_render_the_standard_curve_at_140ms_and_skip_when_reduced() {
    let start = Instant::now();
    let expected = sankasi_motion::registry().curve("standard");
    for focus in [false, true] {
        for reduced in [false, true] {
            let mut fade = HighlightTransition::settled(false, start);
            fade.retarget(true, start, reduced);
            for ms in (0..=140).step_by(10) {
                let actual = fade.frame_value(start + Duration::from_millis(ms), reduced);
                let value = if reduced {
                    1.0
                } else {
                    expected.eval(ms as f64 / 140.0)
                };
                assert!((actual - value).abs() < 1e-5);
                let paint = |v: f64| {
                    if focus {
                        frame(0.0, 0.0, v as f32, 1.5)
                    } else {
                        frame(v, 0.0, 0.0, 1.5)
                    }
                };
                assert_eq!(paint(actual), paint(value));
                if reduced {
                    assert!(!fade.needs_frame(start, true));
                }
            }
            assert!(!fade.needs_frame(start + Duration::from_millis(141), reduced));
        }
    }
    assert_eq!(motion::MINIMIZE_RESTORE_MS, 220);
    assert_eq!(motion::popover_duration_ms(false, false), 80.0);
    assert!(motion::popover_frame(false, 80.0, false).done);
    assert!(motion::popover_frame(false, 0.0, true).done);
}

#[test]
fn bl621_removed_buttons_retire_feedback_but_other_output_buttons_keep_their_endpoint() {
    use std::collections::{HashMap, HashSet};
    let start = Instant::now();
    let mut press = PressTransition::new(start);
    press.retarget(true, start, false);
    let mut tracked = Some(("App removed".to_string(), press));
    let mut hover = HashMap::new();
    for label in ["App removed", "Secondary output"] {
        let mut fade = HighlightTransition::settled(false, start);
        fade.retarget(true, start, false);
        hover.insert(label.to_string(), fade);
    }
    let mut focus = HashMap::new();
    for index in [0, 8] {
        let mut fade = HighlightTransition::settled(false, start);
        fade.retarget(true, start, false);
        focus.insert(index, fade);
    }
    let visible = HashSet::from(["Secondary output".to_string()]);
    motion::discard_missing_feedback(&visible, 1, &mut tracked, &mut hover, &mut focus);
    assert!(!motion::tick_press(&mut tracked, false));
    assert_eq!(hover.len(), 1);
    assert_eq!(focus.len(), 1);
    let late = start + Duration::from_secs(2);
    assert!(hover["Secondary output"].needs_frame(late, false));
    hover
        .get_mut("Secondary output")
        .unwrap()
        .frame_value(late, false);
    focus.get_mut(&0).unwrap().frame_value(late, false);
    assert!(!hover.values().any(|fade| fade.needs_frame(late, false)));
    assert!(!focus.values().any(|fade| fade.needs_frame(late, false)));
    motion::discard_missing_feedback(&HashSet::new(), 0, &mut tracked, &mut hover, &mut focus);
    assert!(tracked.is_none() && hover.is_empty() && focus.is_empty());
}
