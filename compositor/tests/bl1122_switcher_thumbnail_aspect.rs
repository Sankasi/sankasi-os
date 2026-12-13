//! BL1122: Switcher thumbnail aspect ratio — headless test.
//!
//! Creates windows with distinct non-square aspect ratios (wide 16:9 and tall
//! 9:16), opens the switcher, renders it to a pixel buffer, and verifies that
//! each thumbnail's rendered bounding box preserves the source window's aspect
//! ratio within tolerance. This guards against distortion where thumbnails are
//! stretched to fill the card well instead of being fitted with aspect kept.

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
        name: "BL1122-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Create a solid-colour client buffer at the given dimensions.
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

/// Scan a rectangular region of an RGBA frame and return the bounding box of
/// pixels matching `target` within `tol`. Returns `(min_x, min_y, max_x, max_y)`
/// or `None` if no matching pixels found.
fn bounding_box_of_colour(
    frame: &[u8],
    width: u32,
    height: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
    target: [u8; 3],
    tol: i32,
) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in ry..(ry + rh).min(height) {
        for x in rx..(rx + rw).min(width) {
            let idx = ((y * width + x) * 4) as usize;
            if idx + 2 < frame.len() {
                let r = frame[idx] as i32;
                let g = frame[idx + 1] as i32;
                let b = frame[idx + 2] as i32;
                if colour_near([r, g, b], target, tol) {
                    found = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
    }
    if found {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

#[test]
fn bl1122_switcher_thumbnails_preserve_window_aspect_ratio() {
    let mut state = headless_state();

    // Two windows with distinctly different aspect ratios:
    //   Wide: 800×450 (16:9 ≈ 1.778)
    //   Tall: 450×800 (9:16 ≈ 0.563)
    // Both use unique solid colours so we can locate their thumbnails.
    let specs: [(u32, u32, [u8; 4], &str, &str); 2] = [
        (800, 450, [0xff, 0x40, 0x00, 0xff], "Wide App", "com.test.wide"),
        (450, 800, [0x00, 0x40, 0xff, 0xff], "Tall App", "com.test.tall"),
    ];

    for (i, &(bw, bh, colour, name, app_id)) in specs.iter().enumerate() {
        let wid = WindowId((i + 1) as u64);
        let rect = Rect {
            x: 100 + i as i32 * 300,
            y: 100,
            width: bw,
            height: bh,
        };
        windows::add_window(&mut state, wid, name.into(), rect, app_id.into());
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.client_pixels = Some(app_buffer(bw, bh, colour));
    }

    // Open the switcher.
    windows::switcher_step(&mut state, false, false);
    assert!(
        state.switcher.is_some(),
        "BL1122: switcher must be open after switcher_step"
    );

    // Render the switcher into a pixel buffer at 1× scale.
    let fw = 1920u32;
    let fh = 1080u32;
    let mut frame = vec![0u8; (fw * fh * 4) as usize];
    switcher::draw(&mut frame, fw, fh, &state, 1);

    // For each window, locate its thumbnail by colour and measure the
    // bounding box. The rendered aspect ratio must match the source
    // window's aspect ratio within tolerance.
    let tol = 30i32; // colour-match tolerance for downscaled + blended pixels
    let aspect_tol = 0.15f32; // allow 15 % deviation from true aspect ratio

    for &(bw, bh, colour, name, _) in &specs {
        let target = [colour[0], colour[1], colour[2]];
        let bbox = bounding_box_of_colour(&frame, fw, fh, 0, 0, fw, fh, target, tol);
        assert!(
            bbox.is_some(),
            "BL1122: thumbnail colour {:?} for {} not found in switcher frame",
            target,
            name
        );
        let (min_x, min_y, max_x, max_y) = bbox.unwrap();
        let thumb_w = (max_x.saturating_sub(min_x) + 1) as f32;
        let thumb_h = (max_y.saturating_sub(min_y) + 1) as f32;

        // Guard against degenerate bounding boxes from noise pixels.
        assert!(
            thumb_w > 20.0 && thumb_h > 20.0,
            "BL1122: {} thumbnail bounding box too small ({:.0}×{:.0}), likely noise",
            name,
            thumb_w,
            thumb_h
        );

        let src_aspect = bw as f32 / bh as f32;
        let thumb_aspect = thumb_w / thumb_h;
        let ratio = thumb_aspect / src_aspect;

        assert!(
            ratio >= (1.0 - aspect_tol) && ratio <= (1.0 + aspect_tol),
            "BL1122: {} thumbnail aspect {:.3} deviates from source {:.3} \
             (ratio {:.3}, tolerance ±{:.0}%). Thumbnail may be distorted.",
            name,
            thumb_aspect,
            src_aspect,
            ratio,
            aspect_tol * 100.0
        );
    }
}

/// Negative test: a square window must render a roughly square thumbnail,
/// confirming the aspect-ratio logic doesn't accidentally stretch squares.
#[test]
fn bl1122_square_window_renders_square_thumbnail() {
    let mut state = headless_state();

    let size = 600u32;
    let colour = [0x00, 0xff, 0x80, 0xff]; // green-cyan
    let wid = WindowId(1);
    let rect = Rect {
        x: 200,
        y: 200,
        width: size,
        height: size,
    };
    windows::add_window(&mut state, wid, "Square App".into(), rect, "com.test.square".into());
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.client_pixels = Some(app_buffer(size, size, colour));

    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some());

    let fw = 1920u32;
    let fh = 1080u32;
    let mut frame = vec![0u8; (fw * fh * 4) as usize];
    switcher::draw(&mut frame, fw, fh, &state, 1);

    let target = [colour[0], colour[1], colour[2]];
    let bbox = bounding_box_of_colour(&frame, fw, fh, 0, 0, fw, fh, target, 30);
    assert!(bbox.is_some(), "BL1122: square window thumbnail not found");
    let (min_x, min_y, max_x, max_y) = bbox.unwrap();
    let tw = (max_x.saturating_sub(min_x) + 1) as f32;
    let th = (max_y.saturating_sub(min_y) + 1) as f32;

    assert!(
        tw > 20.0 && th > 20.0,
        "BL1122: square thumbnail too small ({:.0}×{:.0})",
        tw,
        th
    );

    let aspect = tw / th;
    assert!(
        aspect >= 0.85 && aspect <= 1.15,
        "BL1122: square window thumbnail aspect {:.3} deviates from 1.0",
        aspect
    );
}