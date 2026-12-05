//! BL2992: dragging a window between monitors keeps its logical size (dp), keeps the pointer's place in the window, follows the pointer
//! on every motion event, and lands inside the destination with at least an 8 px margin where it would hang over. Through the real
//! pointer path (`InputSeat`) over a real two-output desktop.
use super::InputSeat;
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

fn config(name: &str, size: (u32, u32), scale: f64) -> OutputConfig {
    OutputConfig { name: name.into(), physical_size: size, scale, refresh_hz: 60, ..Default::default() }
}

/// A 1920x1080 primary at 1.0 and, right of it, 2880x1620 at 1.5 (also 1920x1080 logical, at x = 1920).
fn desktop() -> (CompositorState, InputSeat) {
    let mut state = CompositorState::new(config("A", (1920, 1080), 1.0));
    state.display_modes.reduced_motion = true;
    state.register_secondary_output(config("B", (2880, 1620), 1.5), (1920, 0));
    (state, InputSeat::new_test(1920, 1080))
}

fn add(state: &mut CompositorState, id: u64, geometry: Rect) -> WindowId {
    let wid = WindowId(id);
    crate::windows::add_window(state, wid, "BL2992".into(), geometry, "bl2992".into());
    state.motion.active.remove(&wid);
    state.windows.get_mut(&wid).unwrap().geometry = geometry;
    wid
}

fn put_pointer(seat: &mut InputSeat, state: &mut CompositorState, x: f64, y: f64) {
    seat.cursor.x = x;
    seat.cursor.y = y;
    state.cursor_position = (x, y);
}

fn move_pointer_to(seat: &mut InputSeat, state: &mut CompositorState, x: f64, y: f64) {
    let (cx, cy) = state.cursor_position;
    seat.simulate_pointer_motion(x - cx, y - cy, state);
    assert_eq!(state.cursor_position, (x, y), "the pointer is where it was sent");
}

#[test]
fn an_800_by_600_window_dragged_from_the_1x_monitor_to_the_1_5x_monitor_keeps_its_size_and_its_grab_point_on_every_motion() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state, 1, Rect { x: 100, y: 200, width: 800, height: 600 });
    // press on the title bar, 300 px in
    put_pointer(&mut seat, &mut state, 400.0, 184.0);
    seat.update_focus_from_cursor(&mut state);
    seat.simulate_pointer_button(272, true, &mut state);
    assert_eq!(seat.drag_window, Some(id));
    let g0 = state.windows[&id].geometry;
    let grab = (400 - g0.x, 184 - g0.y);
    let mut crossed_at = None;
    for step in 1..=60 {
        let (px, py) = (400.0 + step as f64 * 40.0, 184.0 + step as f64 * 3.0);
        move_pointer_to(&mut seat, &mut state, px, py);
        let g = state.windows[&id].geometry;
        assert_eq!((g.width, g.height), (800, 600), "step {step}: the logical size never changes, on either monitor");
        assert_eq!((g.x, g.y), (px as i32 - grab.0, py as i32 - grab.1), "step {step}: the pointer keeps its place in the window (no lag)");
        if crossed_at.is_none() && crate::windows::output_for_window(&state, id) == 1 {
            crossed_at = Some(g.x);
        }
    }
    assert!(crossed_at.is_some(), "the window ends up on the second monitor");
    // release in the middle of the second monitor: it stays exactly where the pointer put it
    let (px, py) = (state.cursor_position.0 as i32, state.cursor_position.1 as i32);
    let before = state.windows[&id].geometry;
    seat.simulate_pointer_button(272, false, &mut state);
    let g = state.windows[&id].geometry;
    assert_eq!(g, before, "it lands at the pointer");
    assert_eq!(crate::windows::output_for_window(&state, id), 1);
    assert_eq!((g.x, g.y), (px - grab.0, py - grab.1));
    assert!(g.x >= 1920 + 8 && g.x + 800 <= 3840 - 8 && g.y >= 8, "inside the destination: {g:?}");
    // and it was not snapped to the primary's right half or anything else
    assert!(state.pending_snap.iter().all(|(_, r)| matches!(r, crate::state::SnapRequest::Unsnap)), "no snap on the way: {:?}", state.pending_snap);
    assert!(!state.windows[&id].tiled);
}

#[test]
fn a_window_dropped_hanging_over_the_destinations_edge_is_moved_in_with_an_8_px_margin() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state, 1, Rect { x: 100, y: 200, width: 800, height: 600 });
    put_pointer(&mut seat, &mut state, 400.0, 184.0);
    seat.update_focus_from_cursor(&mut state);
    seat.simulate_pointer_button(272, true, &mut state);
    // far right and low: the window's right edge would be past the monitor's (3840) and its bottom past 1080
    move_pointer_to(&mut seat, &mut state, 3700.0, 1000.0);
    let hanging = state.windows[&id].geometry;
    assert!(hanging.x + 800 > 3840 && hanging.y + 600 > 1080, "it hangs over while dragged: {hanging:?}");
    seat.simulate_pointer_button(272, false, &mut state);
    let g = state.windows[&id].geometry;
    assert_eq!((g.width, g.height), (800, 600), "the size is the same");
    assert_eq!(g.x + 800, 3840 - 8, "8 px from the right edge: {g:?}");
    assert_eq!(g.y + 600, 1080 - 8, "8 px from the bottom edge: {g:?}");
    assert_eq!(crate::windows::output_for_window(&state, id), 1);
}

#[test]
fn a_window_dropped_still_straddling_the_two_monitors_goes_wholly_onto_the_one_under_the_pointer() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state, 1, Rect { x: 100, y: 200, width: 800, height: 600 });
    put_pointer(&mut seat, &mut state, 400.0, 184.0);
    seat.update_focus_from_cursor(&mut state);
    seat.simulate_pointer_button(272, true, &mut state);
    // the pointer is 120 px into the second monitor, 300 px into the window: 180 px of the window is still on the first
    move_pointer_to(&mut seat, &mut state, 2040.0, 400.0);
    let g = state.windows[&id].geometry;
    assert!(g.x < 1920, "straddling: {g:?}");
    let y_before = g.y;
    seat.simulate_pointer_button(272, false, &mut state);
    let g = state.windows[&id].geometry;
    assert_eq!(g.x, 1920 + 8, "wholly on the destination, 8 px from its left edge: {g:?}");
    assert_eq!(g.y, y_before, "unchanged vertically");
}

#[test]
fn a_drop_on_the_same_monitor_is_not_touched_by_the_crossing_rules() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state, 1, Rect { x: 100, y: 200, width: 800, height: 600 });
    put_pointer(&mut seat, &mut state, 400.0, 184.0);
    seat.update_focus_from_cursor(&mut state);
    seat.simulate_pointer_button(272, true, &mut state);
    move_pointer_to(&mut seat, &mut state, 700.0, 500.0);
    let before = state.windows[&id].geometry;
    seat.simulate_pointer_button(272, false, &mut state);
    assert_eq!(state.windows[&id].geometry, before);
}

#[test]
fn the_title_bar_reaches_the_top_of_a_monitor_whose_bar_is_off_but_not_under_the_bar_of_one_whose_bar_is_on() {
    let (mut state, mut seat) = desktop();
    // the second monitor's bar is switched off (BL2469): no strip there
    state.set_bar_outputs([("B".to_string(), false)].into_iter().collect());
    assert!(state.bar_enabled_on("A") && !state.bar_enabled_on("B"));
    let id = add(&mut state, 1, Rect { x: 100, y: 300, width: 800, height: 600 });
    put_pointer(&mut seat, &mut state, 400.0, 284.0);
    seat.update_focus_from_cursor(&mut state);
    seat.simulate_pointer_button(272, true, &mut state);
    // up to the very top of the first monitor: the title bar (32 px) stays under the 28 px bar
    move_pointer_to(&mut seat, &mut state, 400.0, 2.0);
    assert_eq!(state.windows[&id].geometry.y - crate::ssd::TITLEBAR_HEIGHT as i32, 28, "under the bar on the monitor that has one");
    // over to the second monitor and up: no strip, the title bar reaches y = 0
    move_pointer_to(&mut seat, &mut state, 2400.0, 2.0);
    assert_eq!(state.windows[&id].geometry.y - crate::ssd::TITLEBAR_HEIGHT as i32, 0, "no reserved strip on the monitor with its bar off");
}

#[test]
fn the_shared_edge_of_two_monitors_is_not_a_snap_edge_but_the_primarys_outer_edge_is() {
    use crate::state::SnapPreview;
    let (mut state, mut seat) = desktop();
    let id = add(&mut state, 1, Rect { x: 100, y: 300, width: 800, height: 600 });
    put_pointer(&mut seat, &mut state, 400.0, 284.0);
    seat.update_focus_from_cursor(&mut state);
    seat.simulate_pointer_button(272, true, &mut state);
    // the primary's right edge borders the second monitor: crossing it shows no snap outline
    move_pointer_to(&mut seat, &mut state, 1910.0, 500.0);
    assert!(state.windows[&id].snap_preview.is_none(), "the inner edge: {:?}", state.windows[&id].snap_preview);
    // the second monitor's own left edge: the same edge from the other side
    move_pointer_to(&mut seat, &mut state, 1925.0, 500.0);
    assert!(state.windows[&id].snap_preview.is_none());
    // snapping is the primary output's: its outer left edge snaps, the second monitor's outer right edge does not
    move_pointer_to(&mut seat, &mut state, 3830.0, 500.0);
    assert!(state.windows[&id].snap_preview.is_none());
    move_pointer_to(&mut seat, &mut state, 2.0, 500.0);
    assert!(matches!(state.windows[&id].snap_preview, Some(SnapPreview::Left)), "{:?}", state.windows[&id].snap_preview);
}
