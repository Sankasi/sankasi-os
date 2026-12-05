//! BL1747 (docs/design/scaling-and-splash.md section 1, Per-Monitor): a 4K output at 2x beside a 1080p output at 1x. The
//! pointer crosses their shared edge by logical coordinates, not pixels, and a window dragged across keeps its logical size.
use super::*;
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

fn mixed_state() -> CompositorState {
    let four_k = OutputConfig { name: "DP-1".into(), physical_size: (3840, 2160), scale: 2.0, refresh_hz: 60, ..Default::default() };
    let mut state = CompositorState::new(four_k);
    state.register_secondary_output(
        OutputConfig { name: "HDMI-A-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() },
        (1920, 0),
    );
    state
}

#[test]
fn bl1747_pointer_crosses_a_mixed_scale_edge_by_logical_coordinates() {
    let mut state = mixed_state();
    assert_eq!(state.outputs[0].config.logical_size(), (1920, 1080), "4K at 2x is a 1920 x 1080 desktop");
    assert_eq!(state.outputs[1].config.logical_size(), (1920, 1080));
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.update_output_geometry(&mut state);
    for y in [100.0, 540.0, 1000.0] {
        // to the edge of the 4K output at this height, then one step over it
        seat.simulate_pointer_motion(-5000.0, -5000.0, &mut state);
        seat.simulate_pointer_motion(1919.0, y, &mut state);
        assert_eq!((seat.cursor.x, seat.cursor.y), (1919.0, y), "at the edge, in logical coordinates");
        seat.simulate_pointer_motion(21.0, 0.0, &mut state);
        assert_eq!((seat.cursor.x, seat.cursor.y), (1940.0, y), "past the edge at the same logical y: neither output's factor scales it");
        assert_eq!(state.cursor_position, (seat.cursor.x, seat.cursor.y));
    }
    // the far edge of the 1080p output
    seat.simulate_pointer_motion(5000.0, 0.0, &mut state);
    assert_eq!(seat.cursor.x, 3839.0, "the desktop ends at the 1080p output's logical edge");
    assert_eq!((state.outputs[0].config.scale, state.outputs[1].config.scale), (2.0, 1.0), "moving about changes no scale");
}

#[test]
fn bl1747_a_window_dragged_across_the_edge_keeps_its_logical_size_and_both_scales() {
    let mut state = mixed_state();
    let id = WindowId(1747);
    crate::windows::add_window(&mut state, id, "BL1747".into(), Rect { x: 1500, y: 200, width: 600, height: 400 }, "bl1747".into());
    assert_eq!(crate::windows::output_for_window(&state, id), 0);
    crate::windows::begin_move(&mut state, id, 1700, 250).unwrap();
    crate::windows::update_move(&mut state, id, 2400, 250).unwrap();
    let g = state.windows[&id].geometry;
    assert_eq!((g.width, g.height), (600, 400), "the logical size is what the user sees, on either output");
    assert_eq!(g.x, 1500 + 700, "moved by the pointer's logical distance");
    assert_eq!(crate::windows::output_for_window(&state, id), 1, "its centre is on the 1080p output now");
    assert_eq!((state.outputs[0].config.scale, state.outputs[1].config.scale), (2.0, 1.0));
}
