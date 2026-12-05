//! BL2470: a maximised window moved to an output of another resolution is maximised again to that output's work area (its own
//! size below its own top bar), and the client is told the new size: it does not keep the old output's dimensions.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, Rect, WindowId},
    windows::{self, TOP_BAR_HEIGHT},
};
use std::collections::HashMap;

fn desktop() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (1920, 1080), scale: 1., ..Default::default() });
    state.register_secondary_output(OutputConfig { name: "DP-2".into(), physical_size: (2560, 1440), scale: 1., ..Default::default() }, (1920, 0));
    state
}

fn maximised_window(state: &mut CompositorState) -> WindowId {
    let id = WindowId(1);
    let area = windows::maximized_rect(state, false);
    windows::add_window(state, id, "maximised".into(), area, "bl2470".into());
    let w = state.windows.get_mut(&id).unwrap();
    w.chrome = false;
    w.maximized = true;
    w.geometry = area;
    id
}

#[test]
fn bl2470_a_maximised_window_moved_to_a_larger_output_fills_that_outputs_work_area() {
    let mut state = desktop();
    let id = maximised_window(&mut state);
    let first = state.windows[&id].geometry;
    assert_eq!((first.width, first.height), (1920, 1080 - TOP_BAR_HEIGHT), "maximised on the 1920 x 1080 output");

    state.pending_configure.clear();
    assert!(windows::move_window_to_output(&mut state, id, 1));
    let moved = state.windows[&id].geometry;
    // the new output's own area: its width and height below its own bar, at its own place (x = 1920)
    assert_eq!(moved, Rect { x: 1920, y: TOP_BAR_HEIGHT as i32, width: 2560, height: 1440 - TOP_BAR_HEIGHT }, "the 2560 x 1440 output's work area");
    assert!(state.windows[&id].maximized, "still maximised");
    assert_eq!(windows::output_for_window(&state, id), 1);
    // the client is told the new size, not left at the old one
    assert!(state.pending_configure.contains(&(id, 2560, 1440 - TOP_BAR_HEIGHT, true)), "configure: {:?}", state.pending_configure);

    // and back to the smaller one: its work area again, nothing of the larger output's size kept
    state.pending_configure.clear();
    assert!(windows::move_window_to_output(&mut state, id, 0));
    let back = state.windows[&id].geometry;
    assert_eq!((back.x, back.width), (0, 1920));
    assert!(back.height <= 1080 - TOP_BAR_HEIGHT && back.height > 1000, "the 1080 output's work area, not 1440 high: {back:?}");
    assert!(state.pending_configure.iter().any(|c| c.0 == id && c.1 == 1920 && c.3), "the client is told 1920 wide");
}

#[test]
fn bl2470_where_the_destination_has_no_bar_the_window_gets_the_whole_output() {
    let mut state = desktop();
    let id = maximised_window(&mut state);
    // the destination's bar is switched off (BL2469; the primary keeps one)
    state.set_bar_outputs(HashMap::from([("DP-2".to_string(), false)]));
    assert!(windows::move_window_to_output(&mut state, id, 1));
    assert_eq!(state.windows[&id].geometry, Rect { x: 1920, y: 0, width: 2560, height: 1440 }, "no bar on DP-2: nothing reserved");
}
