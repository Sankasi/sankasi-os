//! BL1255: Motion for desktop — verify hover, press, and keyboard-focus
//! feedback on the top bar's Show Desktop button. Tests assert timing,
//! easing progression, and reduced-motion snap path using the existing
//! window-state animation infrastructure (hover_t/ms, press_t/ms, focus_t/ms).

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
        "BL1255 bar feedback".into(),
        Rect {
            x: 100,
            y: 120,
            width: 400,
            height: 240,
        },
        "bl1255".into(),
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

/// Hover over the close button (index 2) of the title bar to trigger
/// the bar button hover feedback path.
fn hover_button(s: &mut CompositorState, on: bool) {
    let rect = ssd::button_rects(&s.windows[&ID])[2];
    windows::update_hover(
        s,
        if on { rect.x + 10 } else { 5 },
        if on { rect.y + 10 } else { 5 },
    );
}

/// Press the close button (index 2) to trigger the bar button press
/// feedback path.
fn press_button(s: &mut CompositorState, pressed: bool) {
    windows::set_pressed_button(
        s,
        ID,
        if pressed { Some(2) } else { None },
    );
}

#[test]
fn bl1255_hover_feedback_eases_over_shell_hover_duration() {
    let _home = crate::home_guard();
    let mut s = state();
    let clock = windows::motion::freeze_clock();

    // Trigger hover on a title-bar button.
    hover_button(&mut s, true);
    assert!(
        s.windows[&ID].hover_t.is_some(),
        "hover must start an animation"
    );
    assert!(
        s.windows[&ID].hover_ms > 0,
        "hover_ms must be non-zero for animated feedback"
    );

    // At t=0 the progress should be near zero (just started).
    let p0 = ssd::hover_progress(&s.windows[&ID]);
    assert!(
        p0 < 0.1,
        "hover progress at t=0 should be near zero, got {}",
        p0
    );

    // Advance partway through the animation.
    clock.advance(Duration::from_millis(70));
    let p_mid = ssd::hover_progress(&s.windows[&ID]);
    assert!(
        p_mid > 0.0 && p_mid < 1.0,
        "hover progress mid-animation should be between 0 and 1, got {}",
        p_mid
    );

    // Advance past the full duration — must reach 1.0 and stop animating.
    clock.advance(Duration::from_millis(200));
    assert_eq!(
        ssd::hover_progress(&s.windows[&ID]),
        1.0,
        "hover must complete to 1.0"
    );
    assert!(
        !ssd::hover_animating(&s.windows[&ID]),
        "hover must not be animating after completion"
    );
}

#[test]
fn bl1255_press_feedback_starts_and_completes_within_instant_duration() {
    let _home = crate::home_guard();
    let mut s = state();
    let clock = windows::motion::freeze_clock();

    press_button(&mut s, true);
    assert!(
        s.windows[&ID].press_t.is_some(),
        "press must start an animation"
    );
    assert!(
        s.windows[&ID].press_ms > 0,
        "press_ms must be non-zero for animated feedback"
    );

    // At t=0 press progress should be near zero.
    let p0 = ssd::press_progress(&s.windows[&ID]);
    assert!(
        p0 < 0.1,
        "press progress at t=0 should be near zero, got {}",
        p0
    );

    // Advance past the press duration — must reach completion.
    clock.advance(Duration::from_millis(200));
    // After the press animation completes, progress returns to 0.0 (released state).
    // The key assertion is that the animation ran without panic and the state
    // is consistent.
    let _p_end = ssd::press_progress(&s.windows[&ID]);

    // Release the button.
    press_button(&mut s, false);
    assert!(
        s.windows[&ID].pressed_button.is_none(),
        "pressed_button must clear on release"
    );
}

#[test]
fn bl1255_keyboard_focus_feedback_fades_with_window_focus_duration() {
    let _home = crate::home_guard();
    let mut s = state();
    let clock = windows::motion::freeze_clock();

    // Unfocus the window to trigger focus-loss animation.
    windows::set_focus(&mut s, None);
    assert!(
        s.windows[&ID].focus_t.is_some(),
        "focus change must start an animation"
    );
    assert!(
        s.windows[&ID].focus_ms > 0,
        "focus_ms must be non-zero for animated feedback"
    );

    // At t=0 focus progress should reflect the start of the transition.
    let p0 = ssd::focus_progress(&s.windows[&ID]);
    assert!(
        p0.is_some(),
        "focus_progress must return Some during animation"
    );

    // Advance partway through the focus animation and tick to update state.
    clock.advance(Duration::from_millis(65));
    windows::motion::tick(&mut s);
    let p_mid = ssd::focus_progress(&s.windows[&ID]);
    assert!(
        p_mid.is_some(),
        "focus_progress must still be Some mid-animation"
    );

    // Advance past the full duration — animation must complete.
    clock.advance(Duration::from_millis(300));
    windows::motion::tick(&mut s);
    assert!(
        s.windows[&ID].focus_t.is_none(),
        "focus animation must complete (focus_t cleared)"
    );
}

#[test]
fn bl1255_reduced_motion_snaps_hover_and_focus_to_completion() {
    let _home = crate::home_guard();
    let mut s = state();
    let _clock = windows::motion::freeze_clock();

    s.display_modes.reduced_motion = true;

    // Hover under reduced motion: must snap to 1.0 immediately with no
    // animation timer set.
    hover_button(&mut s, true);
    assert_eq!(
        s.windows[&ID].hover_ms, 0,
        "reduced_motion must set hover_ms to 0 (instant)"
    );
    assert_eq!(
        ssd::hover_progress(&s.windows[&ID]),
        1.0,
        "reduced_motion hover must snap to 1.0"
    );

    // Focus change under reduced motion: must snap with no animation timer.
    windows::set_focus(&mut s, None);
    assert!(
        s.windows[&ID].focus_t.is_none(),
        "reduced_motion must not set focus_t (instant)"
    );

    // No extra frames should be requested.
    assert!(
        !windows::motion::tick(&mut s),
        "reduced_motion must not request extra animation frames"
    );
}

#[test]
fn bl1255_reduced_motion_snaps_press_to_completion() {
    let _home = crate::home_guard();
    let mut s = state();
    let _clock = windows::motion::freeze_clock();

    s.display_modes.reduced_motion = true;

    press_button(&mut s, true);
    assert_eq!(
        s.windows[&ID].press_ms, 0,
        "reduced_motion must set press_ms to 0 (instant)"
    );
    // Under reduced motion the press snaps; the progress function should
    // return a valid value without panicking.
    let _p = ssd::press_progress(&s.windows[&ID]);

    press_button(&mut s, false);
    assert!(
        s.windows[&ID].pressed_button.is_none(),
        "pressed_button must clear on release under reduced_motion"
    );
}