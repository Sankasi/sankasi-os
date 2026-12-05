//! BL4263 (pc3-diag-1): at 2x the injected click at logical (42, 46) reached the compositor as (84, 92): the seat kept the physical output size
//! when the scale was applied after it was built. `process_events` follows the live logical size.
use super::*;
use crate::state::{CompositorState, OutputConfig};

#[test]
fn bl4263_the_seat_follows_a_scale_applied_after_it_was_built() {
    let out = OutputConfig { name: "HDMI-A-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() };
    let mut state = CompositorState::new(out);
    let mut seat = InputSeat::new_test(1920, 1080);
    assert_eq!(seat.output_size, (1920, 1080));
    // the display's 2x is applied after the seat exists (no update_output_geometry call, as on the test machine's start)
    state.output.scale = 2.0;
    state.outputs[0].config = state.output.clone();
    seat.process_events(&mut state).unwrap();
    assert_eq!(seat.output_size, (960, 540), "absolute coordinates are mapped over the logical desktop");
    // a corner of the device maps to the corner of the logical desktop, not past it
    seat.handle_events(vec![CollectedEvent::PointerMotionAbsolute { x: 5000.0, y: 5000.0 }], &mut state);
    assert_eq!((seat.cursor.x, seat.cursor.y), (959.0, 539.0));
}

/// BL4263 (pc3-diag-3): the the test machine Terminal is a MAXIMISED UNIFIED window at 2x (chrome=false, x=0 y=28 960 x 512 logical): the round minimise button at the logical
/// (42, 46) must act through the whole input path, not only for the floating windows of the earlier test.
#[test]
fn bl4263_the_minimise_button_of_a_maximised_unified_window_at_2x_acts() {
    use crate::state::{Rect, WindowId};
    let _side = crate::ssd::pin_buttons_side(true);
    let out = OutputConfig { name: "HDMI-A-1".into(), physical_size: (1920, 1080), scale: 2.0, refresh_hz: 60, ..Default::default() };
    let mut s = CompositorState::new(out);
    let a = WindowId(1);
    crate::windows::add_window(&mut s, a, "Terminal".into(), Rect { x: 0, y: 28, width: 960, height: 512 }, "sankasi-terminal".into());
    {
        let ws = s.windows.get_mut(&a).unwrap();
        ws.chrome = false;
        ws.maximized = true;
        ws.unified_title = Some(132);
        ws.unified_row = Some(36);
    }
    crate::windows::set_focus(&mut s, Some(a));
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.update_output_geometry(&mut s);
    let b = crate::ssd::button_rects(&s.windows[&a])[0];
    let (cx, cy) = (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2);
    assert_eq!((cx, cy), (42, 46), "the button where desk-state reported it on the test machine");
    seat.simulate_pointer_motion(cx as f64 - seat.cursor.x, cy as f64 - seat.cursor.y, &mut s);
    assert_eq!((seat.cursor.x, seat.cursor.y), (42.0, 46.0));
    let press = seat.simulate_pointer_button(272, true, &mut s);
    let release = seat.simulate_pointer_button(272, false, &mut s);
    assert_eq!((press, release), (None, None), "the compositor owns the press and the release");
    assert!(s.windows[&a].minimized, "the minimise button acted");
}

/// BL4263 (pc3-diag-5): a window menu left in its CLOSING state (the Escape that closed it set the timestamp and no frame ran the 80 ms animation out: an idle
/// compositor) took the next press as "a press anywhere else closes it": every press logged "left press returned early" and the minimise button never acted.
/// A closing menu is dropped and the press goes on; an open one still takes the press.
#[test]
fn bl4263_a_closing_window_menu_does_not_eat_the_next_press() {
    use crate::state::{Rect, WindowId};
    use crate::window_menu::{Mode, WindowMenu};
    let _side = crate::ssd::pin_buttons_side(true);
    for closing in [true, false] {
        let out = OutputConfig { name: "HDMI-A-1".into(), physical_size: (1920, 1080), scale: 2.0, refresh_hz: 60, ..Default::default() };
        let mut s = CompositorState::new(out);
        let a = WindowId(1);
        crate::windows::add_window(&mut s, a, "Terminal".into(), Rect { x: 0, y: 28, width: 960, height: 512 }, "sankasi-terminal".into());
        {
            let ws = s.windows.get_mut(&a).unwrap();
            ws.chrome = false;
            ws.maximized = true;
            ws.unified_title = Some(132);
            ws.unified_row = Some(36);
        }
        crate::windows::set_focus(&mut s, Some(a));
        // the menu belongs to ANOTHER window, so what it runs (its first row, whatever that is) cannot be mistaken for the minimise button of `a`
        let other = WindowId(2);
        crate::windows::add_window(&mut s, other, "Other".into(), Rect { x: 600, y: 300, width: 200, height: 150 }, "sankasi-files".into());
        crate::windows::set_focus(&mut s, Some(a));
        let now = std::time::Instant::now();
        s.window_menu = Some(WindowMenu { window: other, index: 0, mode: Mode::Menu, opened: now, closing: closing.then_some(now) });
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.update_output_geometry(&mut s);
        let b = crate::ssd::button_rects(&s.windows[&a])[0];
        let (cx, cy) = (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2);
        seat.simulate_pointer_motion(cx as f64 - seat.cursor.x, cy as f64 - seat.cursor.y, &mut s);
        seat.simulate_pointer_button(272, true, &mut s);
        seat.simulate_pointer_button(272, false, &mut s);
        assert!(s.window_menu.is_none(), "closing={closing}: the menu is gone after the press");
        // (an OPEN menu still takes the press: it runs the row under the pointer, whatever that does; only a closing one lets the press through to the window)
        assert_eq!(s.windows[&a].minimized, closing, "closing={closing}: the press reaches the window's minimise button only when the menu was already closing");
    }
}

/// BL185 (the test machine): clicking a notification toast must not take the focus from the window that has it: the toast is a layer surface above the windows (Overlay), the press is
/// its client's, and nothing about it is a choice of another window or of the empty desktop. bl185 on the test machine ended with no window focused.
#[test]
fn bl185_a_press_on_a_toast_leaves_the_focused_window_focused() {
    use crate::state::{ClientBufferPixels, Rect, ShellKind, ShellSurfaceId, WindowId};
    for layer in [crate::shell::ABOVE_WINDOWS, 50] {
        let out = OutputConfig { name: "HDMI-A-1".into(), physical_size: (1920, 1080), scale: 2.0, refresh_hz: 60, ..Default::default() };
        let mut s = CompositorState::new(out);
        let a = WindowId(1);
        crate::windows::add_window(&mut s, a, "xterm".into(), Rect { x: 159, y: 105, width: 642, height: 386 }, "XTerm".into());
        crate::windows::set_focus(&mut s, Some(a));
        // the toast: a 380 x 368 layer band at (580, 28) with an opaque card at its top, as on the test machine
        let rect = Rect { x: 580, y: 28, width: 380, height: 368 };
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(5001), ShellKind::Toast, rect, layer, 0, None, "sankasi-toast".into());
        let mut px = vec![0u8; 380 * 368 * 4];
        for y in 0..80usize {
            for x in 0..380usize {
                px[(y * 380 + x) * 4..(y * 380 + x) * 4 + 4].copy_from_slice(&[40, 44, 50, 255]);
            }
        }
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(5001), ClientBufferPixels { width: 380, height: 368, scale: 1, pixels: px });
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.update_output_geometry(&mut s);
        seat.simulate_pointer_motion(770.0 - seat.cursor.x, 68.0 - seat.cursor.y, &mut s);
        seat.simulate_pointer_button(272, true, &mut s);
        seat.simulate_pointer_button(272, false, &mut s);
        assert_eq!(s.focused_window, Some(a), "layer {layer}: the press on the toast left the window focused");
        assert!(s.windows[&a].focused, "layer {layer}: and its focused flag");
    }
}
