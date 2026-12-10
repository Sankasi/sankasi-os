//! BL1122: Switcher thumbnail aspect ratio — thumbnails maintain correct window
//! aspect ratio without distortion. Headless test creates windows with distinct
//! aspect ratios (wide, tall, square), opens the switcher, renders a frame, and
//! verifies each thumbnail's bounding box in the rendered output matches the
//! expected aspect-preserving fit inside the card well.
//!
//! The switcher's thumbnail fitting code (switcher.rs line ~512) computes
//! `k = min(well_w / cp_w, well_h / cp_h)` and centres the result. This test
//! proves that code path produces correctly proportioned thumbnails for windows
//! whose source buffers have non-square aspect ratios.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL1122-TEST".into(),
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

/// Render a reference with the same opaque clients, but their RGB channels black.
/// Only client thumbnail colour changes; the panel, shadow, icon and label do not.
/// This makes the shape measurement independent of the surrounding UI's alpha.
fn black_client_reference(state: &mut CompositorState, w: u32, h: u32) -> Vec<u8> {
    let mut saved = Vec::new();
    for (id, window) in &mut state.windows {
        if let Some(buffer) = &mut window.client_pixels {
            saved.push((*id, buffer.pixels.clone()));
            for pixel in buffer.pixels.chunks_exact_mut(4) { pixel[..3].fill(0); }
        }
    }
    let mut reference = vec![0; (w * h * 4) as usize];
    switcher::draw(&mut reference, w, h, state, 1);
    for (id, pixels) in saved {
        state.windows.get_mut(&id).unwrap().client_pixels.as_mut().unwrap().pixels = pixels;
    }
    reference
}

/// Scan a horizontal band of the frame for the first and last columns containing
/// client-colour pixels above `alpha_thresh`, returning the measured width of the
/// drawn region. Used to measure the actual thumbnail span in the rendered frame.
fn measure_horizontal_span(frame: &[u8], reference: &[u8], w: u32, h: u32, y_start: u32, y_end: u32, alpha_thresh: u8) -> Option<(u32, u32)> {
    let mut first_x = w;
    let mut last_x = 0u32;
    for y in y_start..y_end.min(h) {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 3 < frame.len() && idx + 3 < reference.len()
                && frame[idx + 3] > alpha_thresh
                && frame[idx..idx + 3] != reference[idx..idx + 3] {
                first_x = first_x.min(x);
                last_x = last_x.max(x);
            }
        }
    }
    if last_x >= first_x {
        Some((first_x, last_x - first_x + 1))
    } else {
        None
    }
}

/// Scan a vertical band of the frame for the first and last rows containing
/// non-background pixels above `alpha_thresh`, returning the measured height.
fn measure_vertical_span(frame: &[u8], reference: &[u8], w: u32, h: u32, x_start: u32, x_end: u32, alpha_thresh: u8) -> Option<(u32, u32)> {
    let mut first_y = h;
    let mut last_y = 0u32;
    for y in 0..h {
        for x in x_start..x_end.min(w) {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 3 < frame.len() && idx + 3 < reference.len()
                && frame[idx + 3] > alpha_thresh
                && frame[idx..idx + 3] != reference[idx..idx + 3] {
                first_y = first_y.min(y);
                last_y = last_y.max(y);
            }
        }
    }
    if last_y >= first_y {
        Some((first_y, last_y - first_y + 1))
    } else {
        None
    }
}

/// BL1122: a wide window (2:1 aspect) produces a thumbnail whose rendered width
/// equals the well width and whose height is half the well width, preserving the
/// source aspect ratio without letterboxing or stretching.
#[test]
fn bl1122_wide_window_thumbnail_preserves_aspect_ratio() {
    let mut state = headless_state();

    // Wide window: 800x400 (2:1 aspect ratio).
    let wid = WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 800, height: 400 };
    windows::add_window(&mut state, wid, "Wide App".into(), rect, "com.test.wide".into());
    state.windows.get_mut(&wid).unwrap().client_pixels =
        Some(solid_buffer(800, 400, [0xff, 0xaa, 0x00, 0xff]));
    windows::activate(&mut state, wid);

    // Open the switcher and render.
    state.switcher = Some(sankasi_compositor::state::Switcher {
        order: vec![wid],
        index: 0,
        from: 0,
        moved: None,
        same_app: false,
        opened: std::time::Instant::now(),
        // BL2749: peek starts inactive.
        peek_hover: None,
        peek_active: false,
    });

    let (w, h) = (1920u32, 1080u32);
    let mut frame = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame, w, h, &state, 1);
    let reference = black_client_reference(&mut state, w, h);

    // The BIG metrics well is (328 - 2*12) x 172 = 304 x 172 at scale 1.
    // A 2:1 source fitted into 304x172: k = min(304/800, 172/400) = min(0.38, 0.43) = 0.38.
    // Expected thumbnail: 800*0.38 = 304 wide, 400*0.38 = 152 tall.
    // The thumbnail should be centred vertically in the 172px well, so its height
    // is less than the well height — proving aspect preservation (no stretch to fill).
    let panel = switcher::panel_rect(&state, w, h, 1).expect("BL1122: panel must be present");

    // Measure the thumbnail region within the first card's well area.
    let well_top = (panel.y + 12) as u32; // INSET=12 from top of card
    let _well_bottom = well_top + 172; // THUMB_H=172
    let well_left = (panel.x + 12) as u32;
    let well_right = well_left + 304; // CARD_W - 2*INSET = 304

    let vspan = measure_vertical_span(&frame, &reference, w, h, well_left, well_right, 30)
        .expect("BL1122: must find thumbnail pixels in well");
    let thumb_h = vspan.1;

    // The thumbnail height must be less than the well height (172) because the
    // 2:1 source is wider than the well's ~16:9 aspect. If it equalled 172, the
    // thumbnail would be stretched/distorted to fill the well.
    assert!(
        thumb_h < 172,
        "BL1122: wide (2:1) thumbnail height {} must be less than well height 172 (aspect preserved, not stretched)",
        thumb_h
    );
    // And it should be approximately 152 (800 * min(304/800, 172/400) = 304, 400 * 0.38 = 152).
    // Allow ±8 px tolerance for rounding in the integer fit computation.
    assert!(
        (144..=160).contains(&thumb_h),
        "BL1122: wide thumbnail height {} should be ~152 (±8) for 2:1 source in 304x172 well",
        thumb_h
    );
}

/// BL1122: a tall window (1:2 aspect) produces a thumbnail whose rendered height
/// equals the well height and whose width is half the well height, preserving the
/// source aspect ratio without pillarboxing or stretching.
#[test]
fn bl1122_tall_window_thumbnail_preserves_aspect_ratio() {
    let mut state = headless_state();

    // Tall window: 300x600 (1:2 aspect ratio).
    let wid = WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 300, height: 600 };
    windows::add_window(&mut state, wid, "Tall App".into(), rect, "com.test.tall".into());
    state.windows.get_mut(&wid).unwrap().client_pixels =
        Some(solid_buffer(300, 600, [0x00, 0xaa, 0xff, 0xff]));
    windows::activate(&mut state, wid);

    state.switcher = Some(sankasi_compositor::state::Switcher {
        order: vec![wid],
        index: 0,
        from: 0,
        moved: None,
        same_app: false,
        opened: std::time::Instant::now(),
        // BL2749: peek starts inactive.
        peek_hover: None,
        peek_active: false,
    });

    let (w, h) = (1920u32, 1080u32);
    let mut frame = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame, w, h, &state, 1);
    let reference = black_client_reference(&mut state, w, h);

    let panel = switcher::panel_rect(&state, w, h, 1).expect("BL1122: panel must be present");
    let well_top = (panel.y + 12) as u32;
    let well_bottom = well_top + 172;
    let well_left = (panel.x + 12) as u32;
    let _well_right = well_left + 304;

    let hspan = measure_horizontal_span(&frame, &reference, w, h, well_top, well_bottom, 30)
        .expect("BL1122: must find thumbnail pixels in well");
    let thumb_w = hspan.1;

    // A 1:2 source fitted into 304x172: k = min(304/300, 172/600) = min(1.01, 0.287) = 0.287.
    // Expected: 300*0.287 ≈ 86 wide, 600*0.287 ≈ 172 tall.
    // Width must be less than well width (304), proving no horizontal stretch.
    assert!(
        thumb_w < 304,
        "BL1122: tall (1:2) thumbnail width {} must be less than well width 304 (aspect preserved, not stretched)",
        thumb_w
    );
    assert!(
        (78..=94).contains(&thumb_w),
        "BL1122: tall thumbnail width {} should be ~86 (±8) for 1:2 source in 304x172 well",
        thumb_w
    );
}

/// BL1122: a square window produces a thumbnail whose width and height are equal
/// (within rounding tolerance), confirming uniform scaling in both axes.
#[test]
fn bl1122_square_window_thumbnail_is_square() {
    let mut state = headless_state();

    // Square window: 500x500.
    let wid = WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 500, height: 500 };
    windows::add_window(&mut state, wid, "Square App".into(), rect, "com.test.square".into());
    state.windows.get_mut(&wid).unwrap().client_pixels =
        Some(solid_buffer(500, 500, [0xaa, 0xff, 0xaa, 0xff]));
    windows::activate(&mut state, wid);

    state.switcher = Some(sankasi_compositor::state::Switcher {
        order: vec![wid],
        index: 0,
        from: 0,
        moved: None,
        same_app: false,
        opened: std::time::Instant::now(),
        // BL2749: peek starts inactive.
        peek_hover: None,
        peek_active: false,
    });

    let (w, h) = (1920u32, 1080u32);
    let mut frame = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame, w, h, &state, 1);
    let reference = black_client_reference(&mut state, w, h);

    let panel = switcher::panel_rect(&state, w, h, 1).expect("BL1122: panel must be present");
    let well_top = (panel.y + 12) as u32;
    let well_bottom = well_top + 172;
    let well_left = (panel.x + 12) as u32;
    let well_right = well_left + 304;

    let hspan = measure_horizontal_span(&frame, &reference, w, h, well_top, well_bottom, 30)
        .expect("BL1122: must find thumbnail pixels in well");
    let vspan = measure_vertical_span(&frame, &reference, w, h, well_left, well_right, 30)
        .expect("BL1122: must find thumbnail pixels in well");

    let thumb_w = hspan.1;
    let thumb_h = vspan.1;

    // k = min(304/500, 172/500) = min(0.608, 0.344) = 0.344.
    // Expected: 500*0.344 = 172 both axes. Width and height must match.
    let diff = (thumb_w as i32 - thumb_h as i32).unsigned_abs();
    assert!(
        diff <= 4,
        "BL1122: square thumbnail must have equal dimensions; got {}x{} (diff {})",
        thumb_w,
        thumb_h,
        diff
    );
}

/// BL1122: two windows with different aspect ratios produce thumbnails with
/// measurably different proportions in the same frame, proving per-window aspect
/// preservation rather than a fixed thumbnail shape.
#[test]
fn bl1122_different_windows_have_different_thumbnail_proportions() {
    let mut state = headless_state();

    // Wide window and tall window side by side in MRU order.
    let wid_wide = WindowId(1);
    let wid_tall = WindowId(2);
    windows::add_window(&mut state, wid_wide, "Wide".into(), Rect { x: 0, y: 0, width: 800, height: 400 }, "com.test.wide".into());
    state.windows.get_mut(&wid_wide).unwrap().client_pixels =
        Some(solid_buffer(800, 400, [0xff, 0xaa, 0x00, 0xff]));
    windows::add_window(&mut state, wid_tall, "Tall".into(), Rect { x: 0, y: 0, width: 300, height: 600 }, "com.test.tall".into());
    state.windows.get_mut(&wid_tall).unwrap().client_pixels =
        Some(solid_buffer(300, 600, [0x00, 0xaa, 0xff, 0xff]));

    windows::activate(&mut state, wid_tall);
    windows::activate(&mut state, wid_wide);

    state.switcher = Some(sankasi_compositor::state::Switcher {
        order: vec![wid_wide, wid_tall],
        index: 0,
        from: 0,
        moved: None,
        same_app: false,
        opened: std::time::Instant::now(),
        // BL2749: peek starts inactive.
        peek_hover: None,
        peek_active: false,
    });

    let (w, h) = (1920u32, 1080u32);
    let mut frame = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut frame, w, h, &state, 1);
    let reference = black_client_reference(&mut state, w, h);

    let panel = switcher::panel_rect(&state, w, h, 1).expect("BL1122: panel must be present");
    // First card starts at panel.x + PAD (28). Second card at panel.x + PAD + CARD_W + GAP.
    let card1_left = (panel.x + 28) as u32;
    let card2_left = card1_left + 328 + 16; // CARD_W=328, GAP=16

    let well_top = (panel.y + 12) as u32;
    let _well_bottom = well_top + 172;

    // Measure each card's thumbnail height.
    let h1 = measure_vertical_span(&frame, &reference, w, h, card1_left + 12, card1_left + 304, 30)
        .expect("BL1122: the wide client must have visible thumbnail pixels").1;
    let h2 = measure_vertical_span(&frame, &reference, w, h, card2_left + 12, card2_left + 304, 30)
        .expect("BL1122: the tall client must have visible thumbnail pixels").1;

    // The wide window's thumbnail must be shorter (height-wise) than the tall
    // window's, because the wide source is constrained by width while the tall
    // source is constrained by height.
    assert!(
        h1 < h2,
        "BL1122: wide thumbnail height ({}) must be less than tall thumbnail height ({}) — different aspects produce different fits",
        h1,
        h2
    );
}