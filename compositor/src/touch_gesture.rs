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
/// BL9813 (design review 14 Dec 6:01 PM: "via touch i'm not able use window controls such as close"): is (x, y) on a window's
/// compositor-drawn chrome: its title bar or one of its controls (the traffic lights, Tile, the pin)? `hit_test_titlebar`
/// leaves the controls out (it is the drag area), so a tap on a light of a window whose client takes wl_touch itself
/// (XWayland, Chrome, Slack) was sent to the app instead of clicking the light.
pub fn on_chrome(state: &CompositorState, x: f64, y: f64) -> Option<crate::state::WindowId> {
    if let Some((id, ..)) = light_near(state, x, y) {
        return Some(id);
    }
    let (xi, yi) = (x as i32, y as i32);
    let id = crate::windows::pointer_window(state, xi, yi)?;
    let ws = state.windows.get(&id)?;
    let inside = |r: crate::state::Rect| r.width > 0 && xi >= r.x && xi < r.x + r.width as i32 && yi >= r.y && yi < r.y + r.height as i32;
    let control = crate::ssd::hit_test_button(ws, xi, yi).is_some()
        || inside(crate::ssd::tile_button_rect(ws))
        || inside(crate::ssd::pin_button_rect(ws));
    (control || crate::ssd::hit_test_titlebar(ws, xi, yi)).then_some(id)
}

/// BL9813: the touch target of a traffic light is 44 x 44 px (Apple HIG) centred on the light, larger than the 22 px light and
/// reaching past the window's edge. The light of the topmost window whose target holds (x, y), the nearest when targets of
/// neighbouring lights overlap: (window, button index, the light's centre). The light itself must be visible there (no other
/// window over it).
pub const LIGHT_TARGET: f64 = 44.0;
pub fn light_near(state: &CompositorState, x: f64, y: f64) -> Option<(crate::state::WindowId, usize, f64, f64)> {
    let half = LIGHT_TARGET / 2.0;
    let mut seen = Vec::new();
    for (dx, dy) in [(0.0, 0.0), (0.0, half), (0.0, -half), (half, 0.0), (-half, 0.0), (half, half), (-half, half), (half, -half), (-half, -half)] {
        let Some(id) = crate::windows::pointer_window(state, (x + dx) as i32, (y + dy) as i32) else { continue };
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let Some(ws) = state.windows.get(&id) else { continue };
        if !(ws.chrome || crate::ssd::unified(ws)) || ws.fullscreen || ws.minimized {
            continue;
        }
        let best = crate::ssd::button_rects(ws)
            .iter()
            .enumerate()
            .filter(|(_, r)| r.width > 0 && r.height > 0)
            .map(|(i, r)| (i, r.x as f64 + r.width as f64 / 2.0, r.y as f64 + r.height as f64 / 2.0))
            .filter(|&(_, cx, cy)| (x - cx).abs() <= half && (y - cy).abs() <= half)
            .filter(|&(_, cx, cy)| crate::windows::pointer_window(state, cx as i32, cy as i32) == Some(id))
            .min_by(|a, b| ((x - a.1).powi(2) + (y - a.2).powi(2)).total_cmp(&((x - b.1).powi(2) + (y - b.2).powi(2))));
        if let Some((i, cx, cy)) = best {
            return Some((id, i, cx, cy));
        }
    }
    None
}

/// BL9939: the launcher's app grid is under this point: a finger dragged up or down there scrolls it.
/// BL9947: so it does in an X11 window (a list of chats, a page): its app gets the pointer and not the touch, so it cannot tell a finger
/// from a mouse, and a press and drag would select the text under it.
fn over_scrolling_list(state: &CompositorState, x: f64, y: f64) -> bool {
    match crate::shell::client_surface_at(state, x, y).and_then(|(id, _)| state.shell_surfaces.get(&id)) {
        Some(s) if s.namespace == "sankasi-launcher" => true,
        _ => crate::windows::pointer_window(state, x as i32, y as i32).is_some_and(crate::xwayland::is_x11_window) && on_chrome(state, x, y).is_none(),
    }
}

/// BL10033: a finger's travel as a scroll of this window, for an app that does not read touches. An X11 scroll counts in wheel steps, 10 px
/// to the step (Xwayland) and an app moves about 120 px for a step; smithay multiplies by the X11 scale besides.
pub fn scroll_gain(state: &CompositorState, target: Option<crate::state::WindowId>) -> f64 {
    const PX_PER_UNIT: f64 = 12.0;
    if target.is_some_and(crate::xwayland::is_x11_window) { 1.0 / (PX_PER_UNIT * state.x11_scale.max(1.0)) } else { 1.0 }
}

/// BL10033: from here on the finger is the X11 app's, as a touch: it went down where it did, and what follows is sent as it comes. The touch
/// the Wayland side knows so far went to nobody (the window was not its target), so it is ended first.
/// A scroll emulated in its place moved Chrome's page 10 to 23 px for each px of the finger: an X11 scroll counts in wheel steps.
fn hand_over(state: &mut CompositorState, id: crate::state::WindowId, (x, y): (f64, f64), time: u32) {
    use crate::state::PendingTouchEvent::{Down, Frame, Up};
    state.pending_touch_events.extend([Up { slot: 0, time }, Frame, Down { slot: 0, x, y, time, target: Some(id) }, Frame]);
    take_over(state);
}

/// The client has the fingers now: nothing is emulated for this touch any more.
fn take_over(state: &mut CompositorState) {
    state.touch_native = true;
    state.touch_emulating = false;
    state.touch_down_at = None;
    state.touch_light = None;
}

/// The X11 window under (x, y) whose app reads touches, when the point is in its content.
fn x11_touch_window(state: &CompositorState, x: f64, y: f64) -> Option<crate::state::WindowId> {
    if crate::shell::client_surface_at(state, x, y).is_some() || on_chrome(state, x, y).is_some() {
        return None;
    }
    crate::windows::pointer_window(state, x as i32, y as i32).filter(|id| state.touch_x11_windows.contains(id))
}

pub fn down(state: &mut CompositorState, slot: u32, x: f64, y: f64, time: u32) {
    if slot == 0 {
        state.touch_native = false;
        state.touch_arena = Arena::standard();
        state.touch_t0 = time;
        state.touch_pos = (x, y);
        state.touch_drag = None;
        state.touch_move_pending = false;
        state.touch_scroll_active = false;
        state.touch_scroll_prev_mid = None;
        state.touch_pos1 = None;
        state.touch_down_at = Some(std::time::Instant::now());
        state.touch_start = (x, y);
        state.touch_emulated_press = false;
        state.touch_list_scroll = None;
        state.touch_light = light_near(state, x, y);
        state.touch_arena.feed(Event::Down { t: Duration::ZERO, x, y });
        // a touch on a title bar may become a drag of its window
        let target = crate::windows::pointer_window(state, x as i32, y as i32);
        let on_titlebar = target.is_some_and(|id| state.windows.get(&id).is_some_and(|ws| crate::ssd::hit_test_titlebar(ws, x as i32, y as i32)));
        if on_titlebar {
            state.touch_drag = target.map(|id| (id, false));
        }
        // BL9107: a client without wl_touch (our apps, the top bar, the launcher) and the compositor's own chrome (title bars and
        // traffic lights, the desktop and its menu) get the touch as a pointer: a tap clicks, a pan presses, drags and releases.
        // BL9813: a light, Tile or the pin is chrome too (a tap clicks it), not only the drag area of the title bar
        state.touch_emulating = on_titlebar || on_chrome(state, x, y).is_some() || target.is_none_or(|id| !state.touch_capable_windows.contains(&id));
    } else if state.touch_native {
        // the client has the first finger and gets this one too
    } else if slot == 1 {
        // BL10033: an app that reads touches gets both fingers and pans or zooms itself; an emulated scroll besides it would move it twice
        let (sx, sy) = state.touch_start;
        let untouched = !state.touch_emulated_press && state.touch_list_scroll.is_none() && state.touch_drag.is_none();
        let own = crate::windows::pointer_window(state, sx as i32, sy as i32).filter(|id| !state.touch_emulating && state.touch_capable_windows.contains(id));
        let x11 = x11_touch_window(state, sx, sy).filter(|_| state.touch_emulating);
        if untouched && (own.is_some() || x11.is_some()) {
            let at = state.touch_pos;
            state.touch_arena.feed(Event::Up { t: since(state, time), x: at.0, y: at.1 });
            match x11 {
                Some(id) => hand_over(state, id, at, time),
                None => take_over(state),
            }
            return;
        }
        // BL9107: second finger lands — begin two-finger scroll, cancel any single-finger drag.
        state.touch_pos1 = Some((x, y));
        state.touch_down_at = None;
        // BL9107: the second finger turns the touch into a scroll: an emulated drag in progress is released where it is
        if state.touch_emulated_press {
            state.touch_pointer_intents.push(crate::state::TouchPointerIntent::Left(false));
            state.touch_emulated_press = false;
        }
        if state.touch_list_scroll.take().is_some() {
            state.touch_pointer_intents.push(crate::state::TouchPointerIntent::Scroll(0.0));
        }
        state.touch_emulating = false;
        state.touch_move_pending = false;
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
    if state.touch_native {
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
                let k = scroll_gain(state, target);
                state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(
                    crate::state::ScrollEvent {
                        source: crate::state::ScrollSource::Finger,
                        v: Some(-dy * k),
                        h: Some(-dx * k),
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
    // BL9813: a long-press on (or within the touch target of) the green light opens the tile picker, as the pointer's dwell
    // on it does; it stays open until the next tap picks a zone or closes it
    if state.touch_arena.state(Kind::Press) == State::Began && state.tile_picker.is_none() {
        if let Some((id, 1, ..)) = state.touch_light {
            crate::windows::open_tile_picker(state, id, false);
            state.touch_light = None;
            state.touch_emulating = false;
            tracing::info!(window = ?id, "touch: long-press on the green light opened the tile picker");
            return;
        }
    }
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
        use crate::state::TouchPointerIntent::{Left, Move, Scroll};
        let (sx, sy) = state.touch_start;
        if !state.touch_emulated_press && state.touch_list_scroll.is_none() {
            if let Some(id) = x11_touch_window(state, sx, sy) {
                hand_over(state, id, (sx, sy), time);
                return;
            }
        }
        // BL9939: in the launcher a pan that starts up or down scrolls the apps; one that starts sideways drags the tile
        if !state.touch_emulated_press && state.touch_list_scroll.is_none() && (y - sy).abs() > (x - sx).abs() && over_scrolling_list(state, sx, sy) {
            state.touch_pointer_intents.push(Move(sx, sy));
            state.touch_list_scroll = Some(sy);
        }
        if let Some(prev) = state.touch_list_scroll {
            if y != prev {
                state.touch_pointer_intents.push(Scroll(prev - y));
                state.touch_list_scroll = Some(y);
            }
            return;
        }
        if !state.touch_emulated_press {
            state.touch_pointer_intents.extend([Move(sx, sy), Left(true)]);
            state.touch_emulated_press = true;
        }
        state.touch_pointer_intents.push(Move(x, y));
    }
    if let Some((id, began)) = state.touch_drag {
        if matches!(state.touch_arena.state(Kind::Pan), State::Began | State::Changed) {
            if began {
                // BL9779: coalesce the drag. The finger's latest point is already in `touch_pos`; mark that a move is
                // waiting and let the frame loop apply ONE `update_move` at display refresh (`apply_move`), instead of
                // moving the window once per wl_touch motion event. A touchscreen reports a burst of motion events
                // between two frames; applying each one re-composited the window many times per frame and stuttered.
                state.touch_move_pending = true;
            } else if crate::windows::begin_move(state, id, x as i32, y as i32).is_ok() {
                state.touch_drag = Some((id, true));
            }
        }
    }
}

/// BL9779: apply the coalesced touch-drag move, once per frame at display refresh. The frame loop (the backend's
/// `poll_input`, after it has drained this pass's touch events) calls this so the window follows the finger with a single
/// `update_move` per frame — the same way a pointer drag moves a window — rather than one per wl_touch motion event.
/// `update_move` keeps the finger anchor offset (the window origin plus the finger's travel since the drag began) and
/// damages only the window's old and new rectangles through the scene diff. Returns true when the window moved, so the
/// caller marks the frame dirty.
pub fn apply_move(state: &mut CompositorState) -> bool {
    if !state.touch_move_pending {
        return false;
    }
    state.touch_move_pending = false;
    let Some((id, true)) = state.touch_drag else {
        return false;
    };
    let (x, y) = state.touch_pos;
    crate::windows::update_move(state, id, x as i32, y as i32).is_ok()
}

/// A finger lifted. Slot 1 ends two-finger scroll; slot 0 completes single-finger gestures.
pub fn up(state: &mut CompositorState, slot: u32, time: u32) {
    if state.touch_native {
        return; // BL10033: the client's touch; the next first finger starts over
    }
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
    // BL9779: the lift ends the drag; apply any last coalesced motion so the window lands where the finger left it,
    // then end the move (no pending motion survives the lift).
    apply_move(state);
    state.touch_move_pending = false;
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
    use crate::state::TouchPointerIntent::{Left, Move, Scroll};
    if state.touch_list_scroll.take().is_some() {
        state.touch_pointer_intents.push(Scroll(0.0));
    } else if state.touch_emulated_press {
        state.touch_pointer_intents.extend([Move(x, y), Left(false)]);
    } else if state.touch_emulating && clicked {
        // BL9813: a tap within a light's 44 px target clicks the light itself
        let (x, y) = state.touch_light.map_or((x, y), |(_, _, cx, cy)| (cx, cy));
        state.touch_pointer_intents.extend([Move(x, y), Left(true), Left(false)]);
    }
    state.touch_light = None;
    state.touch_emulated_press = false;
    state.touch_emulating = false;
}

/// All touches were cancelled (palm rejection).
pub fn cancel(state: &mut CompositorState) {
    state.touch_move_pending = false;
    state.touch_native = false;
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
    if state.touch_list_scroll.take().is_some() {
        state.touch_pointer_intents.push(crate::state::TouchPointerIntent::Scroll(0.0));
    }
    state.touch_emulated_press = false;
    state.touch_emulating = false;
    state.touch_light = None;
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
        // BL9779: the motion is coalesced; the frame loop applies one update per frame (apply_move is that step).
        assert!(s.touch_move_pending, "the drag's motion waits for the frame, not applied per event");
        assert_eq!(s.windows[&id].geometry.x, x0, "no per-event move: the window has not moved until the frame applies it");
        assert!(apply_move(&mut s), "the frame applies the coalesced move");
        assert_eq!(s.windows[&id].geometry.x, x0 + 40, "the window moved with the finger, 40 px since the drag began");
        up(&mut s, 0, 1090);
        assert_eq!(s.touch_arena.state(Kind::Pan), State::Ended);
        assert!(s.touch_drag.is_none());
        assert!(!s.touch_move_pending, "no pending motion survives the lift");

        // a quick still touch: a click, which focuses the window under the finger
        let (mut s2, id2) = state_with_window();
        assert_ne!(s2.focused_window, Some(id2));
        down(&mut s2, 0, 400.0, 400.0, 5000);
        up(&mut s2, 0, 5060);
        assert_eq!(s2.touch_arena.state(Kind::Click), State::Ended);
        assert_eq!(s2.focused_window, Some(id2), "the click focused the window");
        assert_eq!(s2.touch_arena.raw_stream().len(), 2, "the raw stream saw the down and the up");
    }

    /// BL9779: a touch-drag of a window coalesces its motion to ONE update per frame. A touchscreen reports a burst of
    /// motion events between two frames; none of them moves the window on its own (no per-event re-composite). The frame
    /// loop's `apply_move` applies the finger's latest point once, and a second apply with no new motion does nothing.
    #[test]
    fn bl9779_touch_drag_coalesces_a_burst_of_motion_to_one_update_per_frame() {
        let (mut s, id) = state_with_window();
        let bar = crate::ssd::titlebar_rect(&s.windows[&id]);
        let (bx, by) = ((bar.x + bar.width as i32 / 2) as f64, (bar.y + bar.height as i32 / 2) as f64);
        let x0 = s.windows[&id].geometry.x;
        down(&mut s, 0, bx, by, 1000);
        // past the movement threshold the pan begins and the drag's anchor is set here
        motion(&mut s, 0, bx + 12.0, by, 1010);
        assert_eq!(s.touch_drag, Some((id, true)), "the title-bar touch became a window drag");
        assert_eq!(s.windows[&id].geometry.x, x0, "beginning the drag does not move the window");
        // a burst of six motion events arrives before the next frame: the window must not move per event
        for i in 1..=6 {
            motion(&mut s, 0, bx + 12.0 + (i * 20) as f64, by, 1010 + i * 5);
            assert_eq!(s.windows[&id].geometry.x, x0, "no per-event move: motion {i} waits for the frame");
        }
        assert!(s.touch_move_pending, "the burst left one coalesced move waiting");
        // the frame applies the latest finger point once: 6 * 20 = 120 px of travel since the anchor
        assert!(apply_move(&mut s), "the frame applies the coalesced move");
        assert_eq!(s.windows[&id].geometry.x, x0 + 120, "the window followed the finger to its latest point");
        assert!(!s.touch_move_pending);
        // a frame with no new motion moves nothing
        assert!(!apply_move(&mut s), "no new motion, no move");
        assert_eq!(s.windows[&id].geometry.x, x0 + 120);
        up(&mut s, 0, 1100);
        assert!(s.touch_drag.is_none(), "the lift ends the drag");
        assert!(!s.touch_move_pending);
    }

    /// BL9779: the drag keeps the finger anchor offset — the window moves by the finger's travel, so the point of the
    /// window under the finger when the drag began stays under the finger (the window does not snap its origin to the finger).
    #[test]
    fn bl9779_touch_drag_keeps_the_finger_anchor_offset() {
        let (mut s, id) = state_with_window();
        let bar = crate::ssd::titlebar_rect(&s.windows[&id]);
        // grip the bar at its centre (clear of the traffic lights); the anchor offset is the half-width, non-trivial
        let (bx, by) = ((bar.x + bar.width as i32 / 2) as f64, (bar.y + bar.height as i32 / 2) as f64);
        let x0 = s.windows[&id].geometry.x;
        down(&mut s, 0, bx, by, 1000);
        motion(&mut s, 0, bx + 12.0, by, 1010); // drag begins, anchor at (bx + 12, by)
        let anchor_offset = (bx + 12.0) - x0 as f64;
        motion(&mut s, 0, bx + 200.0, by + 60.0, 1060);
        assert!(apply_move(&mut s));
        let g = s.windows[&id].geometry;
        assert_eq!(g.x, x0 + 188, "188 px of finger travel since the anchor (200 - 12)");
        assert_eq!(g.y, 200 + 60, "the vertical travel follows too");
        assert_eq!((bx + 200.0) - g.x as f64, anchor_offset, "the finger stays over the same point of the window");
        up(&mut s, 0, 1090);
    }

    /// BL9779: the lift lands the window at the finger's last point (any motion still coalesced is applied) and ends the
    /// move, clearing the drag origins so a later touch is not still dragging.
    #[test]
    fn bl9779_touch_drag_ends_on_up_and_lands_at_the_last_point() {
        let (mut s, id) = state_with_window();
        let bar = crate::ssd::titlebar_rect(&s.windows[&id]);
        let (bx, by) = ((bar.x + bar.width as i32 / 2) as f64, (bar.y + bar.height as i32 / 2) as f64);
        let x0 = s.windows[&id].geometry.x;
        down(&mut s, 0, bx, by, 1000);
        motion(&mut s, 0, bx + 12.0, by, 1010);
        motion(&mut s, 0, bx + 90.0, by, 1050); // coalesced, not yet applied
        assert_eq!(s.windows[&id].geometry.x, x0);
        up(&mut s, 0, 1080); // the lift applies the last motion and ends the move
        assert_eq!(s.windows[&id].geometry.x, x0 + 78, "the window lands where the finger left it (90 - 12)");
        assert!(s.touch_drag.is_none());
        assert!(s.windows[&id].drag_pointer_origin.is_none(), "end_move cleared the drag origin");
        assert!(s.windows[&id].drag_window_origin.is_none());
        // a fresh touch elsewhere is a new gesture, not a continuation of the old drag
        down(&mut s, 0, 400.0, 400.0, 2000);
        assert!(s.touch_drag.is_none() || s.touch_drag == Some((id, false)));
        up(&mut s, 0, 2050);
    }

    /// BL9779: an Xwayland window (registered through the X11 path, compositor-drawn title bar) drags the same way as a
    /// native one — the coalesced move follows the finger and ends on the lift.
    #[test]
    fn bl9779_touch_drag_moves_an_xwayland_window() {
        let mut s = CompositorState::new(OutputConfig { name: "H".into(), physical_size: (1280, 720), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        let mut mgr = crate::xwayland::XWaylandManager::with_defaults();
        let id = mgr.register_x11_window(&mut s, 0x0123_4567, "Chrome".into(), Rect { x: 200, y: 200, width: 400, height: 300 });
        s.motion.active.clear();
        assert!(s.windows[&id].chrome, "the X11 window has a compositor title bar to grip");
        let bar = crate::ssd::titlebar_rect(&s.windows[&id]);
        let (bx, by) = ((bar.x + bar.width as i32 / 2) as f64, (bar.y + bar.height as i32 / 2) as f64);
        let x0 = s.windows[&id].geometry.x;
        down(&mut s, 0, bx, by, 1000);
        motion(&mut s, 0, bx + 12.0, by, 1010);
        assert_eq!(s.touch_drag, Some((id, true)), "the X11 window's title bar takes the drag");
        for i in 1..=4 {
            motion(&mut s, 0, bx + 12.0 + (i * 25) as f64, by, 1010 + i * 5);
        }
        assert_eq!(s.windows[&id].geometry.x, x0, "no per-event move on the X11 window either");
        assert!(apply_move(&mut s));
        assert_eq!(s.windows[&id].geometry.x, x0 + 100, "the X11 window followed the finger (4 * 25)");
        up(&mut s, 0, 1100);
        assert!(s.touch_drag.is_none());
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
    fn bl9813_traffic_lights_have_44_px_touch_targets_and_a_long_press_on_green_opens_the_tile_picker() {
        let (mut s, id) = state_with_window();
        let lights = crate::ssd::button_rects(&s.windows[&id]);
        let c = |i: usize| (lights[i].x as f64 + lights[i].width as f64 / 2.0, lights[i].y as f64 + lights[i].height as f64 / 2.0);
        // every light answers anywhere in its 44 px box, nearest first where boxes overlap
        for i in 0..3 {
            let (cx, cy) = c(i);
            assert_eq!(light_near(&s, cx, cy).map(|l| l.1), Some(i), "the light's centre");
        }
        let left = (0..3).min_by(|&a, &b| c(a).0.total_cmp(&c(b).0)).unwrap();
        let (lx, ly) = c(left);
        let off = (lx - 20.0, ly - 20.0);
        assert!(crate::windows::pointer_window(&s, off.0 as i32, off.1 as i32).is_none_or(|w| w != id) || off.1 < 200.0,
            "the probe is outside the window's corner");
        assert_eq!(light_near(&s, off.0, off.1).map(|l| (l.0, l.1)), Some((id, left)), "20 px up-left of the outer light, past the window's edge");
        assert!(on_chrome(&s, off.0, off.1).is_some(), "so the touch is the compositor's, not the app's");
        assert_eq!(light_near(&s, lx - 30.0, ly), None, "30 px away is not a light");
        // a tap there clicks the light's centre
        down(&mut s, 0, off.0, off.1, 1000);
        up(&mut s, 0, 1060);
        use crate::state::TouchPointerIntent::{Left, Move};
        let i = s.touch_pointer_intents.iter().position(|t| matches!(t, Left(true))).expect("the tap is a click");
        assert!(matches!(s.touch_pointer_intents[i - 1], Move(x, y) if (x, y) == (lx, ly)), "{:?}", s.touch_pointer_intents);
        // a long-press within the green light's target opens the tile picker (and is not a right-click)
        let (mut s, id) = state_with_window();
        s.touch_capable_windows.insert(id);
        let (gx, gy) = { let r = crate::ssd::button_rects(&s.windows[&id])[1]; (r.x as f64 + r.width as f64 / 2.0, r.y as f64 + r.height as f64 / 2.0) };
        down(&mut s, 0, gx + 4.0, gy - 14.0, 1000);
        let at = s.touch_down_at.unwrap();
        assert!(tick(&mut s, at + Duration::from_millis(600)));
        assert_eq!(s.tile_picker, Some(id), "a long-press on green opens the tile picker, also for a touch-taking client");
        assert!(!s.tile_picker_hover, "it stays open until a tap");
        assert!(!s.touch_pointer_intents.iter().any(|t| matches!(t, crate::state::TouchPointerIntent::Right(_))), "not a right-click");
        up(&mut s, 0, 1700);
        assert_eq!(s.tile_picker, Some(id), "lifting the finger keeps it open");
        // a long-press on the red light is not the tile picker
        let (mut s, id) = state_with_window();
        let r = crate::ssd::button_rects(&s.windows[&id])[2];
        down(&mut s, 0, r.x as f64 + 11.0, r.y as f64 + 11.0, 1000);
        let at = s.touch_down_at.unwrap();
        tick(&mut s, at + Duration::from_millis(600));
        assert_eq!(s.tile_picker, None);
    }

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

    /// BL9940: a finger held still on an app icon of the bar or a launcher tile is a right click there (it opens the icon's menu) and no
    /// left click at the lift; dragged off the bar it drags the icon.
    #[test]
    fn bl9940_a_long_press_on_the_bar_or_a_launcher_tile_opens_its_menu() {
        use crate::state::TouchPointerIntent::{Left, Move, Right};
        for (kind, namespace, geometry, at) in [
            (crate::state::ShellKind::TopBar, "sankasi-top-bar", Rect { x: 0, y: 0, width: 1280, height: 28 }, (104.0, 14.0)),
            (crate::state::ShellKind::Launcher, "sankasi-launcher", Rect { x: 13, y: 36, width: 584, height: 532 }, (300.0, 200.0)),
        ] {
            let (mut s, _) = state_with_window();
            s.windows.clear();
            let id = crate::state::ShellSurfaceId(999);
            s.shell_surfaces.insert(id, crate::state::ShellSurfaceState {
                id, kind, client_dest: None, geometry,
                layer: 20, exclusive_zone_px: 0, side: None, input_region: None, texture: None, visible: true,
                texture_dirty: false, client_drawn: true, client_pixels: None, buffer_seq: 0, buffer_rows: None,
                buffer_cols: None, buffer_prev: 0, band: crate::state::ShellBand::System, event_shield: false,
                modal_backdrop: true, pass_through: false, namespace: namespace.to_string(), output_id: None,
                popover_anim_start: None, popover_anim_closing: false, blur_behind: None,
            });
            down(&mut s, 0, at.0, at.1, 1000);
            let t = s.touch_down_at.unwrap();
            tick(&mut s, t + Duration::from_millis(480));
            assert!(s.touch_pointer_intents.is_empty(), "{namespace}: not yet");
            tick(&mut s, t + Duration::from_millis(520));
            up(&mut s, 0, 1700);
            assert_eq!(s.touch_pointer_intents, vec![Move(at.0, at.1), Right(true), Right(false)], "{namespace}");
            assert!(s.desktop_menu.is_none());

            if namespace == "sankasi-top-bar" {
                s.touch_pointer_intents.clear();
                down(&mut s, 0, at.0, at.1, 3000);
                motion(&mut s, 0, at.0, 60.0, 3016);
                motion(&mut s, 0, at.0, 200.0, 3032);
                up(&mut s, 0, 3048);
                let i = &s.touch_pointer_intents;
                assert_eq!((&i[..2], &i[i.len() - 2..]), (&[Move(at.0, at.1), Left(true)][..], &[Move(at.0, 200.0), Left(false)][..]));
            }
        }
    }

    /// BL9939: one finger up or down over the launcher scrolls its apps by as much as the finger moves, and the lift starts the
    /// momentum; sideways it drags the tile, a tap clicks, a second finger or a cancel ends the scroll, and other surfaces are as before.
    #[test]
    fn bl9939_a_finger_dragged_up_over_the_launcher_scrolls_its_apps() {
        use crate::state::TouchPointerIntent::{Left, Move, Scroll};
        let with = |namespace: &str| {
            let (mut s, _) = state_with_window();
            let id = crate::state::ShellSurfaceId(999);
            s.shell_surfaces.insert(id, crate::state::ShellSurfaceState {
                id, kind: crate::state::ShellKind::Launcher, client_dest: None,
                geometry: Rect { x: 100, y: 40, width: 584, height: 532 },
                layer: 20, exclusive_zone_px: 0, side: None, input_region: None, texture: None, visible: true,
                texture_dirty: false, client_drawn: true, client_pixels: None, buffer_seq: 0, buffer_rows: None,
                buffer_cols: None, buffer_prev: 0, band: crate::state::ShellBand::System, event_shield: false,
                modal_backdrop: true, pass_through: false, namespace: namespace.to_string(), output_id: None,
                popover_anim_start: None, popover_anim_closing: false, blur_behind: None,
            });
            // the window under it takes touches itself: what the finger is over is the launcher
            s.windows.clear();
            s
        };
        let mut s = with("sankasi-launcher");
        down(&mut s, 0, 300.0, 400.0, 1000);
        motion(&mut s, 0, 301.0, 380.0, 1016);
        motion(&mut s, 0, 302.0, 350.0, 1032);
        motion(&mut s, 0, 340.0, 360.0, 1048); // sideways later: still the same scroll
        assert!(s.pending_pointer_events.is_empty());
        up(&mut s, 0, 1060);
        assert_eq!(s.touch_pointer_intents, vec![Move(300.0, 400.0), Scroll(20.0), Scroll(30.0), Scroll(-10.0), Scroll(0.0)]);

        s.touch_pointer_intents.clear();
        down(&mut s, 0, 300.0, 400.0, 2000);
        motion(&mut s, 0, 330.0, 405.0, 2016);
        up(&mut s, 0, 2032);
        assert_eq!(s.touch_pointer_intents[..2], [Move(300.0, 400.0), Left(true)], "sideways drags the tile");
        s.touch_pointer_intents.clear();
        down(&mut s, 0, 300.0, 400.0, 3000);
        up(&mut s, 0, 3050);
        assert_eq!(s.touch_pointer_intents, vec![Move(300.0, 400.0), Left(true), Left(false)], "a tap clicks");
        for second_finger in [true, false] {
            s.touch_pointer_intents.clear();
            down(&mut s, 0, 300.0, 400.0, 4000);
            motion(&mut s, 0, 300.0, 370.0, 4016);
            if second_finger { down(&mut s, 1, 400.0, 400.0, 4020) } else { cancel(&mut s) }
            assert_eq!(s.touch_pointer_intents, vec![Move(300.0, 400.0), Scroll(30.0), Scroll(0.0)]);
            if second_finger { up(&mut s, 1, 4030); up(&mut s, 0, 4040); }
            assert!(s.touch_list_scroll.is_none());
        }

        let mut other = with("sankasi-control-centre");
        down(&mut other, 0, 300.0, 400.0, 1000);
        motion(&mut other, 0, 300.0, 370.0, 1016);
        assert_eq!(other.touch_pointer_intents[..2], [Move(300.0, 400.0), Left(true)], "a slider elsewhere is still dragged");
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

    /// A window of an X11 app: one that reads touches, or not.
    fn state_with_x11(aware: bool) -> (CompositorState, WindowId) {
        let (mut s, _) = state_with_window();
        let id = WindowId(crate::xwayland::X11_WINDOW_ID_START + 1);
        crate::windows::add_window(&mut s, id, "x".into(), Rect { x: 700, y: 200, width: 400, height: 300 }, "org.example.x11".into());
        s.windows.get_mut(&id).unwrap().geometry = Rect { x: 700, y: 200, width: 400, height: 300 };
        if aware {
            s.touch_x11_windows.insert(id);
        }
        (s, id)
    }

    #[test]
    fn bl10033_a_pan_over_an_x11_app_that_reads_touches_is_handed_over_whole_and_a_tap_stays_a_click() {
        use crate::state::{PendingTouchEvent as T, TouchPointerIntent as P};
        for sideways in [0.0, 30.0] {
            let (mut s, id) = state_with_x11(true);
            down(&mut s, 0, 900.0, 400.0, 1000);
            motion(&mut s, 0, 900.0 + sideways, 380.0, 1016);
            assert!(s.touch_native);
            let at: Vec<_> = s.pending_touch_events.iter().filter_map(|e| if let T::Down { slot, x, y, target, .. } = e { Some((*slot, *x, *y, *target)) } else { None }).collect();
            assert_eq!(at, [(0, 900.0, 400.0, Some(id))], "the finger goes down where it did");
            motion(&mut s, 0, 900.0 + sideways, 300.0, 1032);
            up(&mut s, 0, 1048);
            assert!(s.touch_pointer_intents.is_empty() && s.pending_pointer_events.is_empty(), "no pointer beside the touch: {:?}", s.touch_pointer_intents);
            down(&mut s, 0, 900.0, 400.0, 2000);
            up(&mut s, 0, 2050);
            assert_eq!(s.touch_pointer_intents, [P::Move(900.0, 400.0), P::Left(true), P::Left(false)]);
            assert!(!s.touch_native);
        }
        // an app that does not read them still gets a scroll, its distance in X11's unit
        let (mut s, id) = state_with_x11(false);
        s.x11_scale = 2.0;
        down(&mut s, 0, 900.0, 400.0, 1000);
        motion(&mut s, 0, 900.0, 380.0, 1016);
        assert!(!s.touch_native && s.touch_pointer_intents.contains(&P::Scroll(20.0)), "{:?}", s.touch_pointer_intents);
        assert_eq!((scroll_gain(&s, Some(id)), scroll_gain(&s, Some(WindowId(1)))), (1.0 / 24.0, 1.0));
    }

    #[test]
    fn bl10033_two_fingers_on_an_app_that_reads_touches_make_no_scroll_beside_them() {
        use crate::state::PendingTouchEvent as T;
        let (mut s, x11) = state_with_x11(true);
        s.touch_capable_windows.insert(WindowId(1));
        for (id, x, y) in [(x11, 900.0, 400.0), (WindowId(1), 400.0, 400.0)] {
            s.pending_touch_events.clear();
            down(&mut s, 0, x, y, 1000);
            down(&mut s, 1, x + 60.0, y, 1010);
            for i in 1..6 {
                motion(&mut s, 0, x, y - 10.0 * i as f64, 1010 + 10 * i);
                motion(&mut s, 1, x + 60.0, y - 10.0 * i as f64, 1010 + 10 * i);
            }
            up(&mut s, 1, 1100);
            up(&mut s, 0, 1110);
            assert!(s.pending_pointer_events.is_empty() && s.touch_pointer_intents.is_empty(), "{id:?}: {:?}", s.pending_pointer_events);
            let handed = s.pending_touch_events.iter().filter(|e| matches!(e, T::Down { slot: 0, target, .. } if *target == Some(id))).count();
            assert_eq!(handed, (id == x11) as usize, "an X11 app is given the first finger; a Wayland one has it");
        }
    }
}
