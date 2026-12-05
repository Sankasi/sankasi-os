//! BL3272 / BL3273: the compositor's side of 1.25x and 1.5x on a virtual 2560 x 1440 output: the logical desktop, the scale it composes at, and
//! the pointer drawn at the output's own scale. (The client side, text and icon grids and row sizes, is crates/sankasi-toolkit/tests/
//! bl3272_bl3273_hidpi.rs.) Needs real hardware for how it looks on a physical 14 inch panel.
use crate::state::{CompositorState, OutputConfig};

fn state_at(scale: f64) -> CompositorState {
    CompositorState::new(OutputConfig { name: "HIDPI-1".into(), physical_size: (2560, 1440), scale, ..Default::default() })
}

#[test]
fn bl3272_a_2560x1440_panel_at_1_25x_is_a_2048x1152_desktop_composed_at_2x_and_scaled_down_once() {
    let s = state_at(1.25);
    assert_eq!(s.output.logical_size(), (2048, 1152));
    assert_eq!(s.output.buffer_scale(), 2);
    assert_eq!(s.output.render_size(), (4096, 2304));
    assert!(s.output.is_fractional_scale());
}

#[test]
fn bl3273_a_2560x1440_panel_at_1_5x_is_a_1707x960_desktop() {
    let s = state_at(1.5);
    assert_eq!(s.output.logical_size(), (1707, 960));
    assert_eq!(s.output.buffer_scale(), 2);
}

/// The size of the pointer's ink on the frame: the box of what differs between the frame with it and without.
fn cursor_box(scale: f64) -> (u32, u32) {
    let mut s = state_at(scale);
    s.cursor_position = (600.0, 400.0);
    let with = crate::shell::fractional_exact::compose_fractional_frame(&s, true).unwrap();
    let without = crate::shell::fractional_exact::compose_fractional_frame(&s, false).unwrap();
    let (w, _) = s.output.physical_size;
    let (mut x0, mut x1, mut y0, mut y1) = (u32::MAX, 0u32, u32::MAX, 0u32);
    for (i, (a, b)) in with.chunks_exact(4).zip(without.chunks_exact(4)).enumerate() {
        if a != b {
            let (x, y) = (i as u32 % w, i as u32 / w);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    assert!(x1 >= x0, "the pointer is drawn at scale {scale}");
    (x1 - x0 + 1, y1 - y0 + 1)
}

#[test]
fn bl3273_the_pointer_is_drawn_at_1_5x_its_nominal_size_and_1_25x() {
    let one = cursor_box(1.0);
    for f in [1.25f64, 1.5] {
        let b = cursor_box(f);
        let (rw, rh) = (b.0 as f64 / one.0 as f64, b.1 as f64 / one.1 as f64);
        assert!((rw - f).abs() < 0.12 && (rh - f).abs() < 0.12, "{f}x: the pointer is {b:?} against {one:?} at 1x (ratios {rw:.2} {rh:.2})");
    }
}
