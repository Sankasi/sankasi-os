//! BL129: Alt+Tab window switcher renders live thumbnails from window content.
//!
//! Creates multiple windows with distinct solid-colour client buffers, opens
//! the switcher via Alt+Tab, renders it to a pixel buffer, and asserts that
//! each card contains pixels matching its window's colour — proving the
//! switcher blits live thumbnails from client_pixels on the CPU path.
//!
//! This guards against regressions where thumbnail rendering is removed or
//! broken, leaving users with only icons and text in the switcher.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// BL9033: the tiles that are not selected recede to 70 % (BL3951, focus-ring-and-rulings 3.3), so a preview's solid colour is found either at its full value
/// (the selected tile) or scaled by 0.70 over the panel (every other tile). These tests used to expect the full value on every tile.
fn colour_near(px: [i32; 3], target: [u8; 3], tol: i32) -> bool {
    let near = |scale: f32| (0..3).all(|c| (px[c] - (target[c] as f32 * scale).round() as i32).abs() <= tol);
    near(1.0) || near(0.72)
}

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL129-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn app_buffer(w: u32, h: u32, rgba: [u8; 4]) -> ClientBufferPixels {
    let mut pixels = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for _ in 0..(w as usize * h as usize) {
        pixels.extend_from_slice(&rgba);
    }
    ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels,
    }
}

/// Count pixels in a rect that match a target colour within tolerance.
fn count_colour_in_rect(
    frame: &[u8],
    width: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    target: [u8; 3],
    tol: i32,
) -> u64 {
    let mut count = 0u64;
    for row in y..(y + h).min(width) {
        for col in x..(x + w).min(width) {
            let idx = ((row * width + col) * 4) as usize;
            if idx + 2 < frame.len() {
                let r = frame[idx] as i32;
                let g = frame[idx + 1] as i32;
                let b = frame[idx + 2] as i32;
                if colour_near([r, g, b], target, tol) {
                    count += 1;
                }
            }
        }
    }
    count
}

#[test]
fn bl129_switcher_renders_live_thumbnails_from_client_pixels() {
    let mut state = headless_state();

    // Create three windows with distinct solid colours.
    let colours: [[u8; 4]; 3] = [
        [0xff, 0x00, 0x00, 0xff], // red
        [0x00, 0xff, 0x00, 0xff], // green
        [0x00, 0x00, 0xff, 0xff], // blue
    ];
    let names = ["Red App", "Green App", "Blue App"];
    let app_ids = ["com.test.red", "com.test.green", "com.test.blue"];

    for i in 0..3 {
        let wid = WindowId((i + 1) as u64);
        let rect = Rect {
            x: 100 + i as i32 * 200,
            y: 100,
            width: 400,
            height: 300,
        };
        windows::add_window(&mut state, wid, names[i].into(), rect, app_ids[i].into());
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.client_pixels = Some(app_buffer(rect.width, rect.height, colours[i]));
    }

    // Open the switcher (simulates Alt+Tab).
    windows::switcher_step(&mut state, false, false);
    assert!(
        state.switcher.is_some(),
        "BL129: switcher must be open after switcher_step"
    );

    // Render the switcher into a pixel buffer.
    let w = 1920u32;
    let h = 1080u32;
    let mut frame = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame, w, h, &state, 1);

    // The switcher panel should have non-zero content.
    let non_zero = frame.iter().filter(|&&b| b > 0).count();
    assert!(
        non_zero > 1000,
        "BL129: switcher panel must have visible content ({} non-zero pixels)",
        non_zero
    );

    // Each window's thumbnail colour should appear somewhere in the frame.
    // We scan the entire frame for each target colour with generous tolerance
    // since thumbnails are downscaled and alpha-blended onto the panel.
    let tol = 40i32; // generous tolerance for downscale + blend artefacts
    for (i, colour) in colours.iter().enumerate() {
        let target = [colour[0], colour[1], colour[2]];
        let count = count_colour_in_rect(&frame, w, 0, 0, w, h, target, tol);
        assert!(
            count >= 50,
            "BL129: window {} ({}) thumbnail colour {:?} must appear in switcher \
             (found {} matching pixels, need >= 50). Live thumbnails may not be \
             rendering from client_pixels.",
            i,
            names[i],
            target,
            count
        );
    }
}

#[test]
fn bl129_switcher_thumbnail_absent_when_no_client_pixels() {
    let mut state = headless_state();

    // Create a window WITHOUT client_pixels (no buffer submitted yet).
    let wid = WindowId(1);
    let rect = Rect {
        x: 100,
        y: 100,
        width: 400,
        height: 300,
    };
    windows::add_window(&mut state, wid, "Empty App".into(), rect, "com.test.empty".into());
    // client_pixels is None by default.

    // Open the switcher.
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some());

    // Render — should not panic even with no client_pixels.
    let w = 1920u32;
    let h = 1080u32;
    let mut frame = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame, w, h, &state, 1);

    // Panel should still render (icon + text fallback).
    let non_zero = frame.iter().filter(|&&b| b > 0).count();
    assert!(
        non_zero > 100,
        "BL129: switcher must render even without client_pixels ({} non-zero pixels)",
        non_zero
    );
}