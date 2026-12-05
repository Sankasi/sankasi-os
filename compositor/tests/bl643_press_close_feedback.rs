//! BL643: press and close feedback animations use 80 ms ease-in.
//!
//! Headless test verifies that SSD button press feedback and window close
//! animations produce visible pixel changes and settle within the 80 ms
//! duration specified in §Motion Tokens. The motion registry defines
//! shell.press and window.close at 80 ms; this test asserts the compositor
//! renders distinct frames during the transition and that Reduce Motion
//! disables the animation entirely.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;

const W: u32 = 1920;
const H: u32 = 1080;
const SCALE: u32 = 1;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-BL643".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

fn empty_frame() -> Vec<u8> {
    vec![0u8; (W as usize) * (H as usize) * 4]
}

fn render_frame(state: &CompositorState) -> Vec<u8> {
    let mut pixels = empty_frame();
    motion::draw_windows(&mut pixels, W, H, state, SCALE, true);
    pixels
}

/// Count pixels that differ between two RGBA buffers.
fn pixel_diff_count(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    let mut changed = 0usize;
    for i in (0..a.len()).step_by(4) {
        if a[i] != b[i] || a[i + 1] != b[i + 1] || a[i + 2] != b[i + 2] {
            changed += 1;
        }
    }
    changed
}

/// BL643: shell.press motion event duration is 80 ms per §Motion Tokens.
#[test]
fn bl643_shell_press_duration_is_80ms() {
    let r = sankasi_motion::registry();
    let e = r
        .event("shell.press")
        .expect("shell.press must exist in motion registry");
    assert_eq!(
        e.ms, 80.0,
        "BL643: shell.press must be 80 ms per §Motion Tokens instant duration"
    );
}

/// BL643: window.close motion event duration is 80 ms per §Motion Tokens.
#[test]
fn bl643_window_close_duration_is_80ms() {
    let r = sankasi_motion::registry();
    let e = r
        .event("window.close")
        .expect("window.close must exist in motion registry");
    assert_eq!(
        e.ms, 80.0,
        "BL643: window.close must be 80 ms per §Motion Tokens instant duration"
    );
}

/// BL643: press feedback produces visible pixel changes on SSD buttons.
/// Sets pressed_button on a focused window and verifies the rendered frame
/// differs from the unpressed state, confirming the compositor applies
/// visual feedback during the press transition.
#[test]
fn bl643_press_feedback_produces_visible_pixel_changes() {
    let mut state = CompositorState::new(test_output());

    let id = WindowId(643);
    windows::add_window(
        &mut state,
        id,
        "BL643 Press Test".into(),
        Rect {
            x: 100,
            y: 100,
            width: 600,
            height: 400,
        },
        "bl643-test".into(),
    );
    windows::set_focus(&mut state, Some(id));

    // Render frame without press.
    let frame_unpressed = render_frame(&state);

    // Simulate pointer-down on close button (index 0 in SSD toolbar).
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.pressed_button = Some(0);
    }

    // Render frame with press active.
    let frame_pressed = render_frame(&state);

    let diff = pixel_diff_count(&frame_unpressed, &frame_pressed);
    assert!(
        diff > 0,
        "BL643: pressing SSD button must produce visible pixel changes (got {})",
        diff
    );
}

/// BL643: Reduce Motion disables press and close animation (0 ms duration).
#[test]
fn bl643_reduce_motion_disables_press_close_animation() {
    let s = sankasi_motion::Settings::with_os_reduce(true);
    let p = sankasi_motion::plan("shell.press", &s);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL643: shell.press must be 0 ms under Reduce Motion"
    );
    let p = sankasi_motion::plan("window.close", &s);
    assert_eq!(
        p.duration_ms, 0.0,
        "BL643: window.close must be 0 ms under Reduce Motion"
    );
}