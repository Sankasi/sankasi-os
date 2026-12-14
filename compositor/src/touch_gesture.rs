//! BL2030 (docs/design/fluid.md section 13): the touch in progress is decided by the recognizer set of `sankasi_motion::recognizer`
//! (click, press, pan, magnification, rotation, with their priorities and the raw stream), not by ad-hoc thresholds. A touch
//! that goes down on a window's title bar becomes a drag of the window the moment the pan begins (the click and the press
//! yield to it); a touch that stays and lifts is a click and focuses the window under it. The touch itself is still forwarded to
//! the clients through `pending_touch_events`.

use crate::state::CompositorState;
use sankasi_motion::recognizer::{Arena, Event, Kind, State};
use std::time::Duration;

fn since(state: &CompositorState, time: u32) -> Duration {
    Duration::from_millis(time.saturating_sub(state.touch_t0) as u64)
}

/// A finger went down at desktop point (x, y). Slot 0 starts single-finger gestures;
/// slot 1 begins two-finger touchscreen scroll (BL9107).
pub fn down(state: &mut CompositorState, slot: u32, x: f64, y: f64, time: u32) {
    if slot == 0 {
        state.touch_arena = Arena::standard();
        state.touch_t0 = time;
        state.touch_pos = (x, y);
        state.touch_drag = None;
        state.touch_scroll_active = false;
        state.touch_scroll_prev_mid = None;
        state.touch_pos1 = None;
        state.touch_down_at = Some(std::time::Instant::now());
        state.touch_start = (x, y);
        state.touch_emulated_press = false;
        state.touch_arena.feed(Event::Down { t: Duration::ZERO, x, y });
        // a touch on a title bar may become a drag of its window
        let target = crate::windows::pointer_window(state, x as i32, y as i32);
        let on_titlebar = target.is_some_and(|id| state.windows.get(&id).is_some_and(|ws| crate::ssd::hit_test_titlebar(ws, x as i32, y as i32)));
        if on_titlebar {
            state.touch_drag = target.map(|id| (id, false));
        }
        // BL9107: a client without wl_touch (our apps, the top bar, the launcher) and the compositor's own chrome (title bars and
        // traffic lights, the desktop and its menu) get the touch as a pointer: a tap clicks, a pan presses, drags and releases.
        state.touch_emulating = on_titlebar || target.is_none_or(|id| !state.touch_capable_windows.contains(&id));
    } else if slot == 1 {
        // BL9107: second finger lands — begin two-finger scroll, cancel any single-finger drag.
        state.touch_pos1 = Some((x, y));
        state.touch_down_at = None;
        // BL9107: the second finger turns the touch into a scroll: an emulated drag in progress is released where it is
        if state.touch_emulated_press {
            state.touch_pointer_intents.push(crate::state::TouchPointerIntent::Left(false));
            state.touch_emulated_press = false;
        }
        state.touch_emulating = false;
        if let Some((id, _)) = state.touch_drag.take() {
            // cancel the in-progress window drag; the window stays where it is.
            let _ = crate::windows::end_move(state, id);
        }
        // seed the midpoint so the first motion produces a delta from here.
        let mid_x = (state.touch_pos.0 + x) / 2.0;
        let mid_y = (state.touch_pos.1 + y) / 2.0;
        state.touch_scroll_prev_mid = Some((mid_x, mid_y));
        state.touch_scroll_active = true;
        // fail single-finger recognizers so they don't fire after scroll ends.
        state.touch_arena.feed(Event::Up { t: since(state, time), x: state.touch_pos.0, y: state.touch_pos.1 });
    }
}

/// A finger moved at desktop point (x, y). Slot 0 drives single-finger gestures;
/// slot 0 or 1 with two fingers active drives touchscreen scroll (BL9107).
pub fn motion(state: &mut CompositorState, slot: u32, x: f64, y: f64, time: u32) {
    if slot == 0 {
        state.touch_pos = (x, y);
    } else if slot == 1 {
        state.touch_pos1 = Some((x, y));
    } else {
        return;
    }
    // BL9107: two-finger touchscreen scroll — compute midpoint delta and emit scroll.
    if state.touch_scroll_active {
        if let (Some(p1), Some(prev)) = (state.touch_pos1, state.touch_scroll_prev_mid) {
            let mid_x = (state.touch_pos.0 + p1.0) / 2.0;
            let mid_y = (state.touch_pos.1 + p1.1) / 2.0;
            let dx = mid_x - prev.0;
            let dy = mid_y - prev.1;
            state.touch_scroll_prev_mid = Some((mid_x, mid_y));
            if dx.abs() > 0.1 || dy.abs() > 0.1 {
                let target = crate::windows::pointer_window(state, mid_x as i32, mid_y as i32);
                state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(
                    crate::state::ScrollEvent {
                        source: crate::state::ScrollSource::Finger,
                        v: Some(-dy),
                        h: Some(-dx),
                        v120: None,
                        h120: None,
                    },
                    mid_x,
                    mid_y,
                    target,
                ));
            }
        }
        return;
    }
    if slot != 0 {
        return;
    }
    let t = since(state, time);
    state.touch_arena.feed(Event::Move { t, x, y });
    // BL9107: long-press on desktop or shell surface opens context menu.
    if state.touch_arena.state(Kind::Press) == State::Began && state.desktop_menu.is_none() {
        let over_shell = crate::input::right_click_is_over_a_shell_surface(state, x, y);
        let over_window = crate::windows::pointer_window(state, x as i32, y as i32);
        if !over_shell && over_window.is_none() {
            state.desktop_menu = Some(crate::desktop_menu::DesktopMenu::open(
                x as i32, y as i32, crate::desktop_menu::SortBy::Name,
            ));
            state.wayland_dirty = true;
        } else if state.touch_emulating {
            // BL9270: over an app (or the top bar, a title bar) that does not take touches itself, a long-press is a secondary
            // click where the finger rests, so Files, Settings, Terminal and Store open their own context menus (a title bar its
            // window menu). A touch-aware client gets the held touch and decides for itself.
            use crate::state::TouchPointerIntent::{Move, Right};
            state.touch_pointer_intents.extend([Move(x, y), Right(true), Right(false)]);
        }
    }
    // BL9107: a pan off a title bar is a pointer drag (select text, move a slider, drag a file): press where the finger went
    // down, follow it, release on lift
    if state.touch_emulating && state.touch_drag.is_none() && matches!(state.touch_arena.state(Kind::Pan), State::Began | State::Changed) {
        use crate::state::TouchPointerIntent::{Left, Move};
        if !state.touch_emulated_press {
            let (sx, sy) = state.touch_start;
            state.touch_pointer_intents.extend([Move(sx, sy), Left(true)]);
            state.touch_emulated_press = true;
        }
        state.touch_pointer_intents.push(Move(x, y));
    }
    if let Some((id, began)) = state.touch_drag {
        if matches!(state.touch_arena.state(Kind::Pan), State::Began | State::Changed) {
            if began {
                let _ = crate::windows::update_move(state, id, x as i32, y as i32);
            } else if crate::windows::begin_move(state, id, x as i32, y as i32).is_ok() {
                state.touch_drag = Some((id, true));
            }
        }
    }
}

/// A finger lifted. Slot 1 ends two-finger scroll; slot 0 completes single-finger gestures.
pub fn up(state: &mut CompositorState, slot: u32, time: u32) {
    if slot == 1 {
        // BL9107: second finger lifted — end two-finger scroll.
        state.touch_pos1 = None;
        state.touch_scroll_active = false;
        state.touch_scroll_prev_mid = None;
        // emit axis_stop so clients know the finger scroll ended (kinetic scroll starts here).
        let mid_x = state.touch_pos.0;
        let mid_y = state.touch_pos.1;
        let target = crate::windows::pointer_window(state, mid_x as i32, mid_y as i32);
        state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(
            crate::state::ScrollEvent {
                source: crate::state::ScrollSource::Finger,
                v: Some(0.0),
                h: Some(0.0),
                v120: None,
                h120: None,
            },
            mid_x,
            mid_y,
            target,
        ));
        return;
    }
    if slot != 0 {
        return;
    }
    // if two-finger scroll was active, also clean up on slot 0 lift.
    if state.touch_scroll_active {
        state.touch_scroll_active = false;
        state.touch_scroll_prev_mid = None;
        state.touch_pos1 = None;
    }
    state.touch_down_at = None;
    let (x, y) = state.touch_pos;
    let t = since(state, time);
    state.touch_arena.feed(Event::Up { t, x, y });
    if let Some((id, true)) = state.touch_drag.take() {
        let _ = crate::windows::end_move(state, id);
    }
    // a click completes only without movement: it focuses the window under the finger
    let clicked = state.touch_arena.state(Kind::Click) == State::Ended;
    if clicked {
        if let Some(id) = crate::windows::pointer_window(state, x as i32, y as i32) {
            crate::windows::set_focus(state, Some(id));
        }
    }
    // BL9107: the emulated pointer: a drag is released where the finger lifted, a tap is a left click there. A long-press is
    // neither (its menu stays open under the finger).
    use crate::state::TouchPointerIntent::{Left, Move};
    if state.touch_emulated_press {
        state.touch_pointer_intents.extend([Move(x, y), Left(false)]);
    } else if state.touch_emulating && clicked {
        state.touch_pointer_intents.extend([Move(x, y), Left(true), Left(false)]);
    }
    state.touch_emulated_press = false;
    state.touch_emulating = false;
}

/// All touches were cancelled (palm rejection).
pub fn cancel(state: &mut CompositorState) {
    if let Some((id, true)) = state.touch_drag.take() {
        let _ = crate::windows::end_move(state, id);
    }
    // BL9107: clean up two-finger scroll state on cancel.
    state.touch_scroll_active = false;
    state.touch_scroll_prev_mid = None;
    state.touch_pos1 = None;
    state.touch_down_at = None;
    if state.touch_emulated_press {
        state.touch_pointer_intents.push(crate::state::TouchPointerIntent::Left(false));
    }
    state.touch_emulated_press = false;
    state.touch_emulating = false;
    state.touch_arena = Arena::standard();
}

/// BL9107: called from the frame loop. A finger held still sends no motion events, so once it has been down for the press hold
/// this feeds the recognizer a stationary move at the finger's position, which begins the press (long-press = context menu).
/// One-shot per touch; returns true when it fed the move (the caller redraws).
pub fn tick(state: &mut CompositorState, now: std::time::Instant) -> bool {
    let Some(at) = state.touch_down_at else { return false };
    let held = now.saturating_duration_since(at);
    if state.touch_scroll_active || held < sankasi_motion::recognizer::PRESS_HOLD {
        return false;
    }
    state.touch_down_at = None;
    if state.touch_arena.state(Kind::Press) != State::Possible {
        return false;
    }
    let (x, y) = state.touch_pos;
    let time = state.touch_t0.wrapping_add(held.as_millis() as u32);
    motion(state, 0, x, y, time);
    true
}

/// The touchpad pinch: it feeds the same recognizers; a component that has not begun while the other has is noise and is not
/// passed on.
pub fn pinch(state: &mut CompositorState, p: &mut crate::state::PendingPinchEvent) {
    use crate::input::SwipePhase;
    if p.phase == SwipePhase::Begin {
        state.pinch_arena = Arena::standard();
    }
    state.pinch_arena.feed(Event::Pinch { t: Duration::from_millis(p.time_msec as u64), scale: p.scale, angle: p.rotation });
    let (mag, rot) = (state.pinch_arena.state(Kind::Magnification), state.pinch_arena.state(Kind::Rotation));
    if mag == State::Began && rot != State::Began {
        p.rotation = 0.0;
    }
    if rot == State::Began && mag != State::Began {
        p.scale = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{OutputConfig, Rect, WindowId};

    fn state_with_window() -> (CompositorState, WindowId) {
        let mut s = CompositorState::new(OutputConfig { name: "H".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        let id = WindowId(1);
        crate::windows::add_window(&mut s, id, "t".into(), Rect { x: 200, y: 200, width: 400, height: 300 }, "org.example.touch".into());
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = Rect { x: 200, y: 200, width: 400, height: 300 };
        ws.chrome = true;
        s.motion.active.clear();
        (s, id)
    }

    #[test]
    fn a_touch_that_goes_down_on_the_title_bar_and_pans_drags_the_window_and_a_still_touch_clicks_it() {
        let (mut s, id) = state_with_window();
        let bar = crate::ssd::titlebar_rect(&s.windows[&id]);
        let (bx, by) = ((bar.x + bar.width as i32 / 2) as f64, (bar.y + bar.height as i32 / 2) as f64);
        let x0 = s.windows[&id].geometry.x;
        // down on the bar, a little movement under the threshold: nothing is a drag yet
        down(&mut s, 0, bx, by, 1000);
        motion(&mut s, 0, bx + 2.0, by, 1010);
        assert_eq!(s.windows[&id].geometry.x, x0, "under the movement threshold the touch is not yet a pan");
        assert_eq!(s.touch_arena.state(Kind::Pan), State::Possible);
        // past it: the pan begins, the click and the press yield, the window follows the finger
        motion(&mut s, 0, bx + 12.0, by, 1030);
        assert_eq!(s.touch_arena.state(Kind::Pan), State::Began);
        assert_eq!((s.touch_arena.state(Kind::Click), s.touch_arena.state(Kind::Press)), (State::Failed, State::Failed));
        motion(&mut s, 0, bx + 52.0, by, 1060);
        assert_eq!(s.windows[&id].geometry.x, x0 + 40, "the window moved with the finger, 40 px since the drag began");
        up(&mut s, 0, 1090);
        assert_eq!(s.touch_arena.state(Kind::Pan), State::Ended);
        assert!(s.touch_drag.is_none());

        // a quick still touch: a click, which focuses the window under the finger
        let (mut s2, id2) = state_with_window();
        assert_ne!(s2.focused_window, Some(id2));
        down(&mut s2, 0, 400.0, 400.0, 5000);
        up(&mut s2, 0, 5060);
        assert_eq!(s2.touch_arena.state(Kind::Click), State::Ended);
        assert_eq!(s2.focused_window, Some(id2), "the click focused the window");
        assert_eq!(s2.touch_arena.raw_stream().len(), 2, "the raw stream saw the down and the up");
    }

    /// BL9107: two-finger vertical drag on the touchscreen emits scroll events with Finger source.
    #[test]
    fn bl9107_two_finger_touchscreen_scroll_emits_axis_events() {
        let (mut s, _id) = state_with_window();
        // slot 0 down at (400, 300)
        down(&mut s, 0, 400.0, 300.0, 1000);
        assert!(!s.touch_scroll_active, "single finger does not start scroll");
        // slot 1 down at (500, 300) — begins two-finger scroll
        down(&mut s, 1, 500.0, 300.0, 1010);
        assert!(s.touch_scroll_active, "second finger starts two-finger scroll");
        assert!(s.touch_pos1.is_some());
        // both fingers move down by 20px — midpoint moves from (450,300) to (450,320)
        motion(&mut s, 0, 400.0, 320.0, 1020);
        motion(&mut s, 1, 500.0, 320.0, 1020);
        // should have emitted at least one scroll event with negative dy (scroll up = content moves down)
        let scroll_events: Vec<_> = s.pending_pointer_events.iter().filter(|e| {
            matches!(e, crate::state::PendingPointerEvent::Axis(sc, _, _, _) if sc.source == crate::state::ScrollSource::Finger)
        }).collect();
        assert!(!scroll_events.is_empty(), "BL9107: two-finger drag must emit Finger-source scroll events");
        if let crate::state::PendingPointerEvent::Axis(sc, _, _, _) = &scroll_events[0] {
            assert!(sc.v.is_some(), "vertical scroll component present");
            assert!(sc.v.unwrap() < 0.0, "downward finger motion produces negative v (scroll up)");
        }
        // slot 1 up ends scroll and emits axis_stop
        let before = s.pending_pointer_events.len();
        up(&mut s, 1, 1030);
        assert!(!s.touch_scroll_active, "slot 1 lift ends two-finger scroll");
        assert!(s.pending_pointer_events.len() > before, "axis_stop emitted on slot 1 lift");
    }

    /// BL9107: second finger landing during a title-bar drag cancels the drag.
    #[test]
    fn bl9107_second_finger_cancels_single_finger_drag() {
        let (mut s, id) = state_with_window();
        let bar = crate::ssd::titlebar_rect(&s.windows[&id]);
        let bx = (bar.x + bar.width as i32 / 2) as f64;
        let by = (bar.y + bar.height as i32 / 2) as f64;
        down(&mut s, 0, bx, by, 1000);
        // pan past threshold to begin drag
        motion(&mut s, 0, bx + 20.0, by, 1020);
        assert!(s.touch_drag.is_some(), "single-finger drag began on title bar");
        // second finger lands — drag must be cancelled
        down(&mut s, 1, bx + 100.0, by + 50.0, 1030);
        assert!(s.touch_drag.is_none(), "BL9107: second finger cancels single-finger drag");
        assert!(s.touch_scroll_active, "two-finger scroll is now active");
    }

    /// BL9107: a finger held perfectly still on the desktop (no motion events at all) opens the context menu once the press
    /// hold passes, through the frame loop's tick; a still finger on a window does not, and a quick tap never does.
    #[test]
    fn bl9107_still_finger_long_press_on_the_desktop_opens_the_menu_through_the_tick() {
        let (mut s, _id) = state_with_window();
        down(&mut s, 0, 1000.0, 600.0, 1000);
        let at = s.touch_down_at.expect("the down stamps the press timer");
        let sig_before = crate::gpu::base_signature(&s, None);
        assert!(!tick(&mut s, at + Duration::from_millis(200)), "before the press hold nothing happens");
        assert!(s.desktop_menu.is_none());
        assert!(tick(&mut s, at + Duration::from_millis(520)), "past the press hold the tick feeds the recognizer");
        assert_eq!(s.touch_arena.state(Kind::Press), State::Began);
        assert!(s.desktop_menu.is_some(), "BL9107: a still long-press on the desktop opens the context menu");
        assert_ne!(crate::gpu::base_signature(&s, None), sig_before, "the menu opening outside an input event must change the frame's signature, or the frame is skipped and the menu not drawn");
        assert!(crate::shell::winmenu::menu_rect(&s, 1).is_some_and(|r| r.width > 0), "the desktop menu is a damage item of its layer (GPU path)");
        assert!(!tick(&mut s, at + Duration::from_millis(900)), "one-shot per touch");
        up(&mut s, 0, 1700);
        assert_ne!(s.touch_arena.state(Kind::Click), State::Ended, "the long-press is not also a click");

        // on a window: the press begins but the desktop menu stays shut (the app gets the touch itself)
        let (mut s2, _) = state_with_window();
        down(&mut s2, 0, 400.0, 400.0, 1000);
        let at2 = s2.touch_down_at.unwrap();
        tick(&mut s2, at2 + Duration::from_millis(600));
        assert!(s2.desktop_menu.is_none());

        // a quick tap clears the timer, so a later tick cannot turn it into a press
        let (mut s3, _) = state_with_window();
        down(&mut s3, 0, 1000.0, 600.0, 1000);
        let at3 = s3.touch_down_at.unwrap();
        up(&mut s3, 0, 1060);
        assert!(!tick(&mut s3, at3 + Duration::from_millis(600)));
        assert!(s3.desktop_menu.is_none());
    }

    /// BL9107: a client without wl_touch gets the touch as a pointer (tap = click, pan = press/drag/release); a touch-aware
    /// client gets nothing extra; a long-press and a two-finger scroll are not clicks.
    #[test]
    fn bl9107_touch_emulates_the_pointer_for_targets_without_wl_touch() {
        use crate::state::TouchPointerIntent::{Left, Move};
        // tap in a window whose client has no wl_touch: a left click where the finger was
        let (mut s, id) = state_with_window();
        down(&mut s, 0, 400.0, 400.0, 1000);
        up(&mut s, 0, 1060);
        assert_eq!(s.touch_pointer_intents, vec![Move(400.0, 400.0), Left(true), Left(false)]);

        // the same tap in a touch-aware client: the client has the touch, no emulated click
        let (mut s2, id2) = state_with_window();
        s2.touch_capable_windows.insert(id2);
        down(&mut s2, 0, 400.0, 400.0, 1000);
        up(&mut s2, 0, 1060);
        assert!(s2.touch_pointer_intents.is_empty());

        // ... but its compositor-drawn title bar (traffic lights) still clicks
        let bar = crate::ssd::titlebar_rect(&s2.windows[&id2]);
        let (bx, by) = ((bar.x + 10) as f64, (bar.y + bar.height as i32 / 2) as f64);
        down(&mut s2, 0, bx, by, 2000);
        up(&mut s2, 0, 2050);
        assert_eq!(s2.touch_pointer_intents, vec![Move(bx, by), Left(true), Left(false)]);

        // a pan in the window: press where it went down, follow, release where it lifted (drag = select)
        s.touch_pointer_intents.clear();
        let _ = id;
        down(&mut s, 0, 300.0, 300.0, 3000);
        motion(&mut s, 0, 330.0, 300.0, 3030);
        motion(&mut s, 0, 360.0, 300.0, 3060);
        up(&mut s, 0, 3090);
        assert_eq!(
            s.touch_pointer_intents,
            vec![Move(300.0, 300.0), Left(true), Move(330.0, 300.0), Move(360.0, 300.0), Move(360.0, 300.0), Left(false)]
        );

        // a long-press on the desktop opens the menu and is no click on lift (the menu stays open)
        s.touch_pointer_intents.clear();
        down(&mut s, 0, 1000.0, 600.0, 4000);
        let at = s.touch_down_at.unwrap();
        tick(&mut s, at + Duration::from_millis(550));
        up(&mut s, 0, 4700);
        assert!(s.desktop_menu.is_some());
        assert!(s.touch_pointer_intents.is_empty(), "no emulated click after a long-press: {:?}", s.touch_pointer_intents);

        // a second finger during an emulated drag releases it; the scroll then emulates nothing
        s.touch_pointer_intents.clear();
        down(&mut s, 0, 300.0, 300.0, 5000);
        motion(&mut s, 0, 330.0, 300.0, 5030);
        down(&mut s, 1, 430.0, 300.0, 5040);
        assert_eq!(s.touch_pointer_intents.last(), Some(&Left(false)));
        let n = s.touch_pointer_intents.len();
        motion(&mut s, 0, 330.0, 330.0, 5060);
        motion(&mut s, 1, 430.0, 330.0, 5060);
        up(&mut s, 1, 5070);
        up(&mut s, 0, 5080);
        assert_eq!(s.touch_pointer_intents.len(), n, "two-finger scroll is not a pointer drag or click");
    }

    /// BL9270: a still long-press over an app without wl_touch is a secondary click where the finger rests (the app opens its own
    /// context menu, at 500 ms, through the tick); nothing more on lift; a touch-aware client gets only its held touch.
    #[test]
    fn bl9270_long_press_over_an_app_is_a_right_click_for_the_client_under_the_finger() {
        use crate::state::TouchPointerIntent::{Move, Right};
        let (mut s, _id) = state_with_window();
        down(&mut s, 0, 400.0, 400.0, 1000);
        let at = s.touch_down_at.unwrap();
        assert!(tick(&mut s, at + Duration::from_millis(520)));
        assert_eq!(s.touch_pointer_intents, vec![Move(400.0, 400.0), Right(true), Right(false)]);
        assert!(s.desktop_menu.is_none(), "the app's menu, not the desktop's");
        up(&mut s, 0, 1700);
        assert_eq!(s.touch_pointer_intents.len(), 3, "the lift after a long-press adds no click");

        let (mut s2, id2) = state_with_window();
        s2.touch_capable_windows.insert(id2);
        down(&mut s2, 0, 400.0, 400.0, 1000);
        let at2 = s2.touch_down_at.unwrap();
        tick(&mut s2, at2 + Duration::from_millis(520));
        up(&mut s2, 0, 1700);
        assert!(s2.touch_pointer_intents.is_empty(), "a touch-aware client decides its own long-press");
    }

    #[test]
    fn a_pinch_that_only_zooms_does_not_pass_on_a_trace_of_rotation() {
        use crate::input::SwipePhase;
        let (mut s, _) = state_with_window();
        let ev = |phase, scale, rotation, t| crate::state::PendingPinchEvent { phase, time_msec: t, fingers: 2, delta: (0.0, 0.0), scale, rotation, cancelled: false, position: (0.0, 0.0), target: None };
        let mut b = ev(SwipePhase::Begin, 1.0, 0.0, 0);
        pinch(&mut s, &mut b);
        let mut u = ev(SwipePhase::Update, 1.3, 0.004, 16);
        pinch(&mut s, &mut u);
        assert_eq!(u.scale, 1.3, "the zoom passes");
        assert_eq!(u.rotation, 0.0, "the sub-threshold rotation is noise while the zoom has begun");
        let mut r = ev(SwipePhase::Update, 1.3, 12.0, 32);
        pinch(&mut s, &mut r);
        assert_eq!((r.scale, r.rotation), (1.3, 12.0), "once rotation begins too, both pass");
    }
}
