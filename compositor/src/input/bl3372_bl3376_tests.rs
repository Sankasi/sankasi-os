//! BL3372 / BL3376: dragging a window into one of the four corners shows a quarter-snap preview (the zone is the 16 px square inward from
//! the corner, on both axes), releasing in it commits a window of exactly 50% x 50% of the work area at that corner, and leaving the
//! zone before the release cancels with no preview and no timer left behind. Through the real pointer path over a real output.
use super::InputSeat;
use crate::state::{CompositorState, OutputConfig, Rect, SnapPreview, SnapRequest, WindowId};
use crate::windows::TileZone;

fn desktop() -> (CompositorState, InputSeat) {
    let mut state = CompositorState::new(OutputConfig {
        name: "A".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    });
    state.shell_surfaces.clear();
    state.display_modes.reduced_motion = false;
    (state, InputSeat::new_test(1920, 1080))
}

fn add(state: &mut CompositorState) -> WindowId {
    let wid = WindowId(3372);
    let geometry = Rect { x: 600, y: 300, width: 800, height: 500 };
    crate::windows::add_window(state, wid, "BL3372".into(), geometry, "bl3372".into());
    state.motion.active.remove(&wid);
    state.windows.get_mut(&wid).unwrap().geometry = geometry;
    wid
}

fn put(seat: &mut InputSeat, state: &mut CompositorState, x: f64, y: f64) {
    seat.cursor.x = x;
    seat.cursor.y = y;
    state.cursor_position = (x, y);
}

fn go(seat: &mut InputSeat, state: &mut CompositorState, x: f64, y: f64) {
    let (cx, cy) = state.cursor_position;
    seat.simulate_pointer_motion(x - cx, y - cy, state);
    assert_eq!(state.cursor_position, (x, y));
}

/// Press the title bar of the window.
fn grab(seat: &mut InputSeat, state: &mut CompositorState, id: WindowId) {
    put(seat, state, 900.0, 284.0);
    seat.update_focus_from_cursor(state);
    seat.simulate_pointer_button(272, true, state);
    assert_eq!(seat.drag_window, Some(id));
}

const CORNERS: [(&str, f64, f64, SnapPreview, TileZone); 4] = [
    ("top-left", 1.0, 1.0, SnapPreview::TopLeft, TileZone::TopLeft),
    ("top-right", 1918.0, 1.0, SnapPreview::TopRight, TileZone::TopRight),
    ("bottom-left", 1.0, 1078.0, SnapPreview::BottomLeft, TileZone::BottomLeft),
    ("bottom-right", 1918.0, 1078.0, SnapPreview::BottomRight, TileZone::BottomRight),
];

#[test]
fn bl3376_the_zone_reaches_16_px_inward_from_each_corner_on_both_axes_and_no_further() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state);
    grab(&mut seat, &mut state, id);
    let (w, h) = (1919.0, 1079.0);
    // the last pixel inside the zone and the first outside it, for each corner
    for (name, ex, ey, want, _) in CORNERS {
        let (sx, sy) = (if ex < 960.0 { 1.0 } else { -1.0 }, if ey < 540.0 { 1.0 } else { -1.0 });
        let corner = (if ex < 960.0 { 0.0 } else { w }, if ey < 540.0 { 0.0 } else { h });
        go(&mut seat, &mut state, corner.0 + sx * 16.0, corner.1 + sy * 16.0);
        assert_eq!(state.windows[&id].snap_preview, Some(want), "{name}: 16 px in on both axes is inside the zone");
        // BL2525 (later) made the edge zone 32 px: just outside the 16 px corner square the pointer is in the edge zone, so the preview is the
        // half snap of that side, not a quarter
        let half = if ex < 960.0 { SnapPreview::Left } else { SnapPreview::Right };
        go(&mut seat, &mut state, corner.0 + sx * 17.0, corner.1 + sy * 17.0);
        assert_eq!(state.windows[&id].snap_preview, Some(half), "{name}: 17 px in is outside the corner square (the half snap)");
        // one axis in the corner square is not a corner
        go(&mut seat, &mut state, corner.0 + sx * 10.0, corner.1 + sy * 40.0);
        assert_eq!(state.windows[&id].snap_preview, Some(half), "{name}: one axis alone is not a corner");
        // past the 32 px edge zone on both axes: no snap at all
        go(&mut seat, &mut state, corner.0 + sx * 40.0, corner.1 + sy * 40.0);
        assert_eq!(state.windows[&id].snap_preview, None, "{name}: 40 px in is outside every zone");
    }
    // the edge strip beside a corner is still the half snap
    go(&mut seat, &mut state, 1.0, 540.0);
    assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::Left));
}

#[test]
fn bl3372_the_preview_grows_in_over_the_fast_token_and_is_gone_with_its_timer_when_the_zone_is_left_before_the_release() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state);
    let size = (state.windows[&id].geometry.width, state.windows[&id].geometry.height);
    grab(&mut seat, &mut state, id);
    go(&mut seat, &mut state, 1915.0, 5.0);
    assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::TopRight), "BL3376: entering the top-right zone shows the preview");
    let (zone, since) = state.motion.snap_preview_at[&id];
    assert_eq!(zone, SnapPreview::TopRight);
    // the grow-in: it has just begun, and it is the 140 ms fast token that runs it
    assert!(crate::windows::motion::snap_preview_progress(&state, id) < 1.0, "BL3372: it grows in, it does not pop");
    assert!(crate::windows::motion::event_progress("window.snap_preview", since - std::time::Duration::from_millis(140), false) >= 0.999, "settled after 140 ms");
    assert!(crate::windows::motion::event_progress("window.snap_preview", since - std::time::Duration::from_millis(100), false) < 0.999, "still running at 100 ms");
    // moving inside the zone keeps the same grow-in running (it does not restart on every motion event)
    go(&mut seat, &mut state, 1912.0, 8.0);
    assert_eq!(state.motion.snap_preview_at[&id].1, since);
    // out of the zone before the release: the preview and its timer are gone and the window is only where the pointer left it
    go(&mut seat, &mut state, 1400.0, 500.0);
    assert_eq!(state.windows[&id].snap_preview, None);
    assert!(state.motion.snap_preview_at.get(&id).is_none(), "no residual timer");
    seat.simulate_pointer_button(272, false, &mut state);
    let g = state.windows[&id].geometry;
    assert_eq!((g.width, g.height), size, "BL3376: the window is unchanged by the cancelled snap");
    assert!(crate::windows::tiled_zone(&state, id).is_none(), "and is not tiled");
}

#[test]
fn bl3372_releasing_in_each_corner_leaves_the_window_exactly_a_quarter_of_the_work_area_at_that_corner() {
    for (name, ex, ey, _, zone) in CORNERS {
        let (mut state, mut seat) = desktop();
        let id = add(&mut state);
        grab(&mut seat, &mut state, id);
        // out of the zone first, then back in and release (BL3376: drag back in and release, the snap commits)
        go(&mut seat, &mut state, 960.0, 500.0);
        go(&mut seat, &mut state, ex, ey);
        seat.simulate_pointer_button(272, false, &mut state);
        // the release queues the snap for the zone (the Wayland side applies it with the same snap_to_tile)
        let req = match zone {
            TileZone::TopLeft => SnapRequest::TopLeft,
            TileZone::TopRight => SnapRequest::TopRight,
            TileZone::BottomLeft => SnapRequest::BottomLeft,
            _ => SnapRequest::BottomRight,
        };
        assert_eq!(state.pending_snap.last(), Some(&(id, req)), "{name}: the release commits the quarter snap");
        crate::windows::snap_to_tile(&mut state, id, zone).unwrap();
        assert_eq!(crate::windows::tiled_zone(&state, id), Some(zone), "{name}: tiled in its quarter");
        // BL3160 insets every snap zone by SNAP_MARGIN (8 px) from the work area, so the quarter is exactly half of that inset area
        // (the row says origin (0,0); the margin is the standing BL3160 rule and is flagged on the row)
        let m = sankasi_pane::SNAP_MARGIN as i32;
        let area = crate::windows::tile_area_for_window(&state, id);
        let (iw, ih) = (area.width as i32 - 2 * m, area.height as i32 - 2 * m);
        let g = state.windows[&id].geometry;
        let tb = crate::ssd::TITLEBAR_HEIGHT as i32;
        let (hw, hh) = (iw / 2, ih / 2);
        let right = matches!(zone, TileZone::TopRight | TileZone::BottomRight);
        let bottom = matches!(zone, TileZone::BottomLeft | TileZone::BottomRight);
        let want_x = area.x + m + if right { hw } else { 0 };
        let want_y = area.y + m + if bottom { hh } else { 0 };
        let (frame_y, frame_h) = (g.y - tb, g.height as i32 + tb);
        let near = |a: i32, b: i32| (a - b).abs() <= 1;
        assert!(near(g.x, want_x), "{name}: x {} want {want_x}", g.x);
        assert!(near(frame_y, want_y), "{name}: y {frame_y} want {want_y}");
        let want_w = if right { iw - hw } else { hw };
        assert!(near(g.width as i32, want_w), "{name}: width {} want {want_w}", g.width);
        let want_h = if bottom { ih - hh } else { hh };
        assert!(near(frame_h, want_h), "{name}: frame height {frame_h} want {want_h}");
        assert!(state.windows[&id].snap_preview.is_none(), "{name}: the preview is gone after the release");
        assert!(state.motion.snap_preview_at.get(&id).is_none());
    }
}

#[test]
fn bl3375_ctrl_super_t_toggles_always_on_top_and_super_t_alone_still_opens_the_terminal() {
    let (mut state, seat) = desktop();
    let id = add(&mut state);
    crate::windows::set_focus(&mut state, Some(id));
    let chord = super::KeyModifiers { ctrl: true, super_key: true, ..Default::default() };
    seat.simulate_key_with_modifiers(20, chord, &mut state);
    assert!(crate::windows::is_always_on_top(&state, id), "Ctrl+Super+T turns it on");
    seat.simulate_key_with_modifiers(20, chord, &mut state);
    assert!(!crate::windows::is_always_on_top(&state, id), "and off again");
    assert!(!state.pending_terminal_launch, "it did not launch a Terminal");
    // Super+T alone is not this chord
    let super_only = super::KeyModifiers { super_key: true, ..Default::default() };
    seat.simulate_key_with_modifiers(20, super_only, &mut state);
    assert!(!crate::windows::is_always_on_top(&state, id), "Super+T alone leaves the window as it is");
}

// ---- BL3387: the compositor's log out / shut down fade -------------------------------------------------------------------------------

#[test]
fn bl3387_the_exit_fade_is_220_ms_to_the_splash_colour_then_hands_the_action_to_logind() {
    use crate::state::{exit_fade_alpha, exit_handoff_due, EXIT_FADE_COLOUR, EXIT_FADE_MS};
    use std::time::{Duration, Instant};
    assert_eq!(EXIT_FADE_MS, 220, "the base token");
    assert_eq!(EXIT_FADE_COLOUR, [0x0A, 0x0A, 0x0A], "Plymouth's Obsidian background");
    assert_eq!(exit_fade_alpha(None, false), 0.0, "no fade before a power action");
    let now = Instant::now();
    assert!(exit_fade_alpha(Some(now), false) < 0.1, "it begins at the desktop as it is");
    let mid = exit_fade_alpha(Some(now - Duration::from_millis(110)), false);
    assert!(mid > 0.5 && mid < 1.0, "eased, half way through: {mid}");
    assert_eq!(exit_fade_alpha(Some(now - Duration::from_millis(220)), false), 1.0, "settled at 220 ms");
    assert_eq!(exit_fade_alpha(Some(now - Duration::from_secs(30)), false), 1.0, "and it stays there until the power goes off");
    assert_eq!(exit_fade_alpha(Some(now), true), 1.0, "Reduce motion: the final pose at once");
    // the hand-off waits for the fade, and is immediate when reduced
    assert!(!exit_handoff_due(now, now + Duration::from_millis(219), false));
    assert!(exit_handoff_due(now, now + Duration::from_millis(220), false));
    assert!(exit_handoff_due(now, now, true));
}

#[test]
fn bl3387_the_frame_ends_on_the_splash_colour_and_the_frame_loop_runs_while_it_fades() {
    let (mut state, _seat) = desktop();
    state.display_modes.reduced_motion = false;
    let mut px = vec![200u8, 120, 40, 255].repeat(64);
    crate::shell::draw_session_fade(&mut px, &state);
    assert_eq!(&px[..4], &[200, 120, 40, 255], "untouched while no power action is under way");
    state.exit_fade_at = Some(std::time::Instant::now());
    assert!(crate::windows::motion::exit_fade_animating(&state), "frames keep coming during the fade");
    state.exit_fade_at = Some(std::time::Instant::now() - std::time::Duration::from_millis(400));
    assert!(!crate::windows::motion::exit_fade_animating(&state), "and stop once it has settled");
    let mut px = vec![200u8, 120, 40, 255].repeat(64);
    crate::shell::draw_session_fade(&mut px, &state);
    assert!(px.chunks_exact(4).all(|p| p == [0x0A, 0x0A, 0x0A, 255]), "every pixel is the splash background");
}

#[test]
fn bl3375_the_pin_is_a_28_px_target_8_px_after_the_controls_and_a_click_on_it_toggles_always_on_top() {
    let (mut state, mut seat) = desktop();
    let id = add(&mut state);
    state.windows.get_mut(&id).unwrap().chrome = true;
    crate::windows::set_focus(&mut state, Some(id));
    let ws = &state.windows[&id];
    let pin = crate::ssd::pin_button_rect(ws);
    assert_eq!((pin.width, pin.height), (28, 28), "one standard pointer target");
    let tile = crate::ssd::tile_button_rect(ws);
    let before = if tile.width > 0 { tile.x + tile.width as i32 } else { crate::ssd::button_rects(ws)[1].x + 28 };
    if crate::ssd::buttons_left() {
        assert_eq!(pin.x, before + 8, "8 px after the controls group");
    } else {
        // buttons at the right: the pin is 8 px before the Tile control (or the pod), toward the title
        let start = if tile.width > 0 { tile.x } else { crate::ssd::button_rects(ws)[0].x };
        assert_eq!(pin.x + 28 + 8, start, "8 px before the controls group");
    }
    assert_eq!(crate::ssd::hit_test_button(ws, pin.x + 14, pin.y + 14), Some(crate::ssd::PIN_BUTTON));
    assert!(!crate::ssd::hit_test_titlebar(ws, pin.x + 14, pin.y + 14), "the pin is not a drag handle");
    if crate::ssd::buttons_left() {
        assert_eq!(crate::ssd::controls_end(ws), pin.x + 28, "the title starts after it");
    }
    // a click on it (press and release over it) toggles; again turns it off
    for want in [true, false] {
        put(&mut seat, &mut state, (pin.x + 14) as f64, (pin.y + 14) as f64);
        seat.update_focus_from_cursor(&mut state);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(crate::windows::is_always_on_top(&state, id), want, "after the click");
        assert_eq!(state.windows[&id].always_on_top, want, "the window's own flag follows");
    }
    // the swap runs 80 ms (the instant token) and not at all under Reduce motion
    state.display_modes.reduced_motion = false;
    crate::windows::toggle_always_on_top(&mut state, id);
    assert!(crate::ssd::pin_swap_progress(&state.windows[&id], false) < 1.0);
    assert_eq!(crate::ssd::PIN_SWAP_MS, 80);
    state.display_modes.reduced_motion = true;
    crate::windows::toggle_always_on_top(&mut state, id);
    assert!(state.windows[&id].pin_toggled_at.is_none(), "Reduce motion: no swap");
}

// ---- BL3375 (always-on-top-pin.md 1.4, 1.5, 1.7): hover fade, tooltip, keyboard, accessible state, unified reservation -----------------

fn pin_window() -> (CompositorState, InputSeat, WindowId) {
    let (mut state, seat) = desktop();
    let id = add(&mut state);
    state.windows.get_mut(&id).unwrap().chrome = true;
    crate::windows::set_focus(&mut state, Some(id));
    (state, seat, id)
}

#[test]
fn bl3375_the_pin_fades_its_hover_in_140_ms_and_shows_a_tooltip_after_400_ms_until_a_key_or_the_toggle_dismisses_it() {
    use std::time::{Duration, Instant};
    let (mut state, _seat, id) = pin_window();
    state.display_modes.reduced_motion = false;
    let pin = crate::ssd::pin_button_rect(&state.windows[&id]);
    // the pointer enters the pin
    crate::windows::set_hovered_button(&mut state, id, Some(crate::ssd::PIN_BUTTON));
    let ws = &state.windows[&id];
    assert_eq!(crate::ssd::PIN_HOVER_MS, 140);
    assert!(crate::ssd::pin_hover_progress(ws) < 0.3, "the fill has only begun");
    assert!(!crate::ssd::pin_tip_visible(ws), "no tooltip yet");
    // 140 ms in: the fill is full; 399 ms: still no tooltip; 400 ms: the tooltip
    let at = |ms: u64| Some((true, Instant::now() - Duration::from_millis(ms), 140u32));
    state.windows.get_mut(&id).unwrap().pin_hover = at(150);
    assert_eq!(crate::ssd::pin_hover_progress(&state.windows[&id]), 1.0);
    state.windows.get_mut(&id).unwrap().pin_hover = at(380);
    assert!(!crate::ssd::pin_tip_visible(&state.windows[&id]), "before 400 ms");
    state.windows.get_mut(&id).unwrap().pin_hover = at(420);
    assert!(crate::ssd::pin_tip_visible(&state.windows[&id]), "after 400 ms");
    // the text names what a click would do and the shortcut
    assert_eq!(crate::ssd::pin_tip_text(false), "Keep on top \u{2014} press Alt+F5 to enable");
    assert_eq!(crate::ssd::pin_tip_text(true), "Always on top \u{2014} press Alt+F5 to disable");
    // it sits under the pin, on screen
    let r = crate::shell::pin_tooltip_rect(&state, &state.windows[&id]);
    assert_eq!(r.y, pin.y + 28 + 4);
    assert!(r.x >= 8 && r.x + r.width as i32 <= 1920 - 8);
    // a key press dismisses it, and it stays away until the pointer leaves and returns
    let seat = InputSeat::new_test(1920, 1080);
    seat.simulate_key_with_modifiers(30, super::KeyModifiers::default(), &mut state);
    assert!(!crate::ssd::pin_tip_visible(&state.windows[&id]), "a key press dismisses it");
    crate::windows::set_hovered_button(&mut state, id, None);
    crate::windows::set_hovered_button(&mut state, id, Some(crate::ssd::PIN_BUTTON));
    state.windows.get_mut(&id).unwrap().pin_hover = at(450);
    assert!(crate::ssd::pin_tip_visible(&state.windows[&id]), "it comes back on the next visit");
    // so does the toggle
    crate::windows::toggle_always_on_top(&mut state, id);
    assert!(!crate::ssd::pin_tip_visible(&state.windows[&id]), "the toggle dismisses it");
    // under Reduce motion the fill is at once
    state.display_modes.reduced_motion = true;
    crate::windows::set_hovered_button(&mut state, id, None);
    crate::windows::set_hovered_button(&mut state, id, Some(crate::ssd::PIN_BUTTON));
    assert_eq!(crate::ssd::pin_hover_progress(&state.windows[&id]), 1.0);
}

#[test]
fn bl3375_the_keyboard_reaches_the_pin_with_alt_shift_f5_and_enter_or_space_toggle_it_and_escape_leaves() {
    let (mut state, seat, id) = pin_window();
    let m = |alt, shift| super::KeyModifiers { alt, shift, ..Default::default() };
    seat.simulate_key_with_modifiers(63, m(true, true), &mut state);
    assert!(state.windows[&id].pin_focused, "Alt+Shift+F5 puts the keyboard on the pin");
    // the inspect tree says so, and says whether it is on
    let controls = crate::window_menu::titlebar_controls(&state);
    let btns = controls[0]["children"].as_array().unwrap();
    let pin = btns.iter().find(|b| b["name"] == "Always on top").expect("the pin is a button in the tree");
    assert_eq!(pin["role"], "button");
    assert!(pin["states"].as_array().unwrap().iter().any(|x| x == "focused"));
    assert!(!pin["states"].as_array().unwrap().iter().any(|x| x == "pressed"), "off: not pressed");
    seat.simulate_key_with_modifiers(28, m(false, false), &mut state); // Enter
    assert!(crate::windows::is_always_on_top(&state, id), "Enter toggles it on");
    seat.simulate_key_with_modifiers(57, m(false, false), &mut state); // Space
    assert!(!crate::windows::is_always_on_top(&state, id), "Space toggles it off");
    crate::windows::toggle_always_on_top(&mut state, id);
    let controls = crate::window_menu::titlebar_controls(&state);
    let pin = controls[0]["children"].as_array().unwrap().iter().find(|b| b["name"] == "Always on top").unwrap().clone();
    assert!(pin["states"].as_array().unwrap().iter().any(|x| x == "pressed"), "on: pressed, not by colour alone");
    seat.simulate_key_with_modifiers(1, m(false, false), &mut state); // Escape
    assert!(!state.windows[&id].pin_focused, "Escape gives the focus back");
    // with the focus gone, Enter does not toggle
    let before = crate::windows::is_always_on_top(&state, id);
    seat.simulate_key_with_modifiers(28, m(false, false), &mut state);
    assert_eq!(crate::windows::is_always_on_top(&state, id), before);
}

#[test]
fn bl3375_a_unified_row_keeps_132_px_clear_and_the_pin_stands_at_its_end() {
    assert_eq!(crate::ssd::UNIFIED_INSET, 96 + 8 + 28, "the traffic lights, the gap and the pin's target");
    let (mut state, _seat, id) = pin_window();
    crate::titlebar_mgmt::set_mode(&mut state, id, Some(crate::ssd::UNIFIED_INSET));
    let ws = &state.windows[&id];
    assert!(crate::ssd::unified(ws));
    let (pin, tb) = (crate::ssd::pin_button_rect(ws), crate::ssd::titlebar_rect(ws));
    assert_eq!(pin.width, 28, "a unified window has the pin too");
    if crate::ssd::buttons_left() {
        assert_eq!(pin.x - tb.x, 96 + 8, "8 px after the traffic lights, in the client's row");
        assert_eq!(pin.x + 28 - tb.x, crate::ssd::UNIFIED_INSET as i32, "and ending exactly where the reservation ends");
    }
}
