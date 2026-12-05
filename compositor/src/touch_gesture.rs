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

/// The first finger went down at desktop point (x, y).
pub fn down(state: &mut CompositorState, slot: u32, x: f64, y: f64, time: u32) {
    if slot != 0 {
        return;
    }
    state.touch_arena = Arena::standard();
    state.touch_t0 = time;
    state.touch_pos = (x, y);
    state.touch_drag = None;
    state.touch_arena.feed(Event::Down { t: Duration::ZERO, x, y });
    // a touch on a title bar may become a drag of its window
    if let Some(id) = crate::windows::pointer_window(state, x as i32, y as i32) {
        if state.windows.get(&id).is_some_and(|ws| crate::ssd::hit_test_titlebar(ws, x as i32, y as i32)) {
            state.touch_drag = Some((id, false));
        }
    }
}

pub fn motion(state: &mut CompositorState, slot: u32, x: f64, y: f64, time: u32) {
    if slot != 0 {
        return;
    }
    state.touch_pos = (x, y);
    let t = since(state, time);
    state.touch_arena.feed(Event::Move { t, x, y });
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

pub fn up(state: &mut CompositorState, slot: u32, time: u32) {
    if slot != 0 {
        return;
    }
    let (x, y) = state.touch_pos;
    let t = since(state, time);
    state.touch_arena.feed(Event::Up { t, x, y });
    if let Some((id, true)) = state.touch_drag.take() {
        let _ = crate::windows::end_move(state, id);
    }
    // a click completes only without movement: it focuses the window under the finger
    if state.touch_arena.state(Kind::Click) == State::Ended {
        if let Some(id) = crate::windows::pointer_window(state, x as i32, y as i32) {
            crate::windows::set_focus(state, Some(id));
        }
    }
}

/// All touches were cancelled (palm rejection).
pub fn cancel(state: &mut CompositorState) {
    if let Some((id, true)) = state.touch_drag.take() {
        let _ = crate::windows::end_move(state, id);
    }
    state.touch_arena = Arena::standard();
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
