//! BL987: Switcher thumbnail freshness — thumbnails update when window content
//! changes while the switcher is open.
//!
//! Opens the switcher, renders a frame, then mutates a window's client_pixels
//! to a different colour and renders again. The second frame must contain the
//! new colour in the thumbnail region, proving the switcher reads live pixels
//! each draw call rather than caching a snapshot taken at switcher-open time.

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
        name: "BL987-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn solid_buffer(w: u32, h: u32, rgba: [u8; 4]) -> ClientBufferPixels {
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

/// Count pixels in the entire frame matching `target` within tolerance.
fn count_colour(frame: &[u8], w: u32, h: u32, target: [u8; 3], tol: i32) -> u64 {
    let mut count = 0u64;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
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
fn bl987_thumbnail_updates_when_window_content_changes_mid_switch() {
    let mut state = headless_state();

    // Create two windows with distinct colours.
    let wid1 = WindowId(1);
    let wid2 = WindowId(2);
    let rect1 = Rect { x: 100, y: 100, width: 400, height: 300 };
    let rect2 = Rect { x: 600, y: 100, width: 400, height: 300 };

    let initial_colour: [u8; 4] = [0xff, 0x00, 0x00, 0xff]; // red
    let updated_colour: [u8; 4] = [0x00, 0xff, 0xff, 0xff]; // cyan

    windows::add_window(&mut state, wid1, "App One".into(), rect1, "com.test.one".into());
    state.windows.get_mut(&wid1).unwrap().client_pixels =
        Some(solid_buffer(rect1.width, rect1.height, initial_colour));

    windows::add_window(&mut state, wid2, "App Two".into(), rect2, "com.test.two".into());
    state.windows.get_mut(&wid2).unwrap().client_pixels =
        Some(solid_buffer(rect2.width, rect2.height, [0x00, 0xff, 0x00, 0xff]));

    // Activate both so MRU order is stable, then open the switcher.
    windows::activate(&mut state, wid1);
    windows::activate(&mut state, wid2);
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some(), "BL987: switcher must be open");

    // Render frame BEFORE content change.
    let w = 1920u32;
    let h = 1080u32;
    let mut frame_before = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame_before, w, h, &state, 1);

    // The initial colour (red) should be present; the updated colour (cyan) should not.
    let tol = 40i32;
    let red_before = count_colour(&frame_before, w, h, [0xff, 0x00, 0x00], tol);
    let cyan_before = count_colour(&frame_before, w, h, [0x00, 0xff, 0xff], tol);
    assert!(
        red_before >= 50,
        "BL987: initial red thumbnail must be visible before mutation (found {} px)",
        red_before
    );
    assert!(
        cyan_before < 50,
        "BL987: cyan must NOT appear before mutation (found {} px)",
        cyan_before
    );

    // Mutate window 1's content WHILE THE SWITCHER IS OPEN.
    state.windows.get_mut(&wid1).unwrap().client_pixels =
        Some(solid_buffer(rect1.width, rect1.height, updated_colour));

    // Render frame AFTER content change.
    let mut frame_after = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame_after, w, h, &state, 1);

    // The updated colour (cyan) must now appear in the thumbnail.
    let cyan_after = count_colour(&frame_after, w, h, [0x00, 0xff, 0xff], tol);
    assert!(
        cyan_after >= 50,
        "BL987: thumbnail must reflect updated content (cyan found {} px after mutation, need >= 50). \
         The switcher may be caching a stale snapshot instead of reading live client_pixels.",
        cyan_after
    );

    // And the frames must differ (proving the draw call actually re-read pixels).
    let changed = frame_before
        .chunks(4)
        .zip(frame_after.chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 100,
        "BL987: frames must differ after content mutation ({} pixels changed)",
        changed
    );
}

#[test]
fn bl987_multiple_windows_all_thumbnails_update_independently() {
    let mut state = headless_state();

    let colours_initial: [[u8; 4]; 3] = [
        [0xff, 0x00, 0x00, 0xff], // red
        [0x00, 0xff, 0x00, 0xff], // green
        [0x00, 0x00, 0xff, 0xff], // blue
    ];
    let colours_updated: [[u8; 4]; 3] = [
        [0xff, 0xff, 0x00, 0xff], // yellow
        [0xff, 0x00, 0xff, 0xff], // magenta
        [0x00, 0xff, 0xff, 0xff], // cyan
    ];

    for i in 0..3 {
        let wid = WindowId((i + 1) as u64);
        let rect = Rect {
            x: 100 + i as i32 * 200,
            y: 100,
            width: 400,
            height: 300,
        };
        windows::add_window(
            &mut state,
            wid,
            format!("App {}", i + 1),
            rect,
            format!("com.test.app{}", i + 1),
        );
        state.windows.get_mut(&wid).unwrap().client_pixels =
            Some(solid_buffer(rect.width, rect.height, colours_initial[i]));
        windows::activate(&mut state, wid);
    }

    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some());

    let w = 1920u32;
    let h = 1080u32;
    let mut frame_before = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame_before, w, h, &state, 1);

    // Update all three windows to new colours.
    for i in 0..3 {
        let wid = WindowId((i + 1) as u64);
        let rect = Rect {
            x: 100 + i as i32 * 200,
            y: 100,
            width: 400,
            height: 300,
        };
        state.windows.get_mut(&wid).unwrap().client_pixels =
            Some(solid_buffer(rect.width, rect.height, colours_updated[i]));
    }

    let mut frame_after = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame_after, w, h, &state, 1);

    let tol = 40i32;
    for (i, updated) in colours_updated.iter().enumerate() {
        let target = [updated[0], updated[1], updated[2]];
        let count = count_colour(&frame_after, w, h, target, tol);
        assert!(
            count >= 30,
            "BL987: window {} updated colour {:?} must appear in thumbnail (found {} px)",
            i + 1,
            target,
            count
        );
    }

    // Frames must differ substantially.
    let changed = frame_before
        .chunks(4)
        .zip(frame_after.chunks(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 500,
        "BL987: frames must differ after updating all windows ({} pixels changed)",
        changed
    );
}