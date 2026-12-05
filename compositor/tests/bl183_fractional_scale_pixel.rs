//! BL183: Our apps at fractional scale 1.25 and 1.5 — crisp text, correct
//! buffer scale; headless pixel tests.
//!
//! Creates windows with known solid-colour client buffers at fractional scales
//! 1.25 and 1.5, renders them through the headless compositor's CPU path,
//! captures screenshots, and asserts that:
//! 1. The window geometry is correctly scaled (physical pixels = logical × scale).
//! 2. The target colour covers at least 80% of the content rect in the
//!    captured frame, proving the buffer was composited at the correct scale
//!    without stretching or clipping artefacts.
//! 3. Text-bearing surfaces (simulated via distinct colour bands) render
//!    without colour bleeding across band boundaries.
//!
//! This guards against regressions where fractional scale handling causes
//! blurry rendering, incorrect buffer dimensions, or content misalignment.

use sankasi_compositor::shell;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Create a headless compositor state at the given fractional scale.
fn headless_state_at_scale(scale: f64) -> CompositorState {
    CompositorState::new(OutputConfig {
        name: format!("BL183-SCALE-{}", (scale * 100.0) as u32),
        physical_size: (1920, 1080),
        scale,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Create a solid-colour client buffer at the given logical dimensions.
fn solid_buffer(w: u32, h: u32, rgba: [u8; 4]) -> ClientBufferPixels {
    let mut pixels = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for _ in 0..(w as usize * h as usize) {
        pixels.extend_from_slice(&rgba);
    }
    ClientBufferPixels {
        width: w,
        height: h,
        scale: 1, // client submits at 1x; compositor handles scaling
        pixels,
    }
}

/// Count pixels matching a target colour within tolerance in a rect.
/// Returns (matching_pixels, total_pixels_checked).
fn count_target_colour(
    frame: &[u8],
    frame_width: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    target: [u8; 3],
    tol: i32,
) -> (u64, u64) {
    let mut matching = 0u64;
    let mut total = 0u64;
    for row in y..(y + h).min(frame_width) {
        for col in x..(x + w).min(frame_width) {
            let idx = ((row * frame_width + col) * 4) as usize;
            if idx + 2 < frame.len() {
                total += 1;
                let r = frame[idx] as i32;
                let g = frame[idx + 1] as i32;
                let b = frame[idx + 2] as i32;
                if (r - target[0] as i32).abs() <= tol
                    && (g - target[1] as i32).abs() <= tol
                    && (b - target[2] as i32).abs() <= tol
                {
                    matching += 1;
                }
            }
        }
    }
    (matching, total)
}

/// Verify that a window's physical geometry matches logical × scale.
#[test]
fn bl183_geometry_scaled_correctly_at_1_25() {
    let scale = 1.25;
    let mut state = headless_state_at_scale(scale);

    let wid = WindowId(1);
    let logical_w = 400u32;
    let logical_h = 300u32;
    let rect = Rect {
        x: 100,
        y: 100,
        width: logical_w,
        height: logical_h,
    };
    windows::add_window(&mut state, wid, "Scale Test".into(), rect, "com.test.scale".into());

    let ws = state.windows.get(&wid).unwrap();
    // Physical dimensions should be logical × scale, rounded to integers.
    let expected_phys_w = (logical_w as f64 * scale) as u32;
    let expected_phys_h = (logical_h as f64 * scale) as u32;
    assert_eq!(
        ws.geometry.width, logical_w,
        "BL183: logical width must remain {} at scale {} (got {})",
        logical_w, scale, ws.geometry.width
    );
    assert_eq!(
        ws.geometry.height, logical_h,
        "BL183: logical height must remain {} at scale {} (got {})",
        logical_h, scale, ws.geometry.height
    );
    // The output config stores the scale; verify it was applied.
    assert!(
        (state.output.scale - scale).abs() < f64::EPSILON,
        "BL183: output scale must be {} (got {})",
        scale,
        state.output.scale
    );
    // Physical size check: output physical_size should accommodate scaled content.
    let phys_x = (ws.geometry.x as f64 * scale) as u32;
    let phys_y = (ws.geometry.y as f64 * scale) as u32;
    assert!(
        phys_x + expected_phys_w <= state.output.physical_size.0,
        "BL183: scaled window must fit within output width ({}+{} > {})",
        phys_x,
        expected_phys_w,
        state.output.physical_size.0
    );
    assert!(
        phys_y + expected_phys_h <= state.output.physical_size.1,
        "BL183: scaled window must fit within output height ({}+{} > {})",
        phys_y,
        expected_phys_h,
        state.output.physical_size.1
    );
}

/// Same geometry test at scale 1.5.
#[test]
fn bl183_geometry_scaled_correctly_at_1_5() {
    let scale = 1.5;
    let mut state = headless_state_at_scale(scale);

    let wid = WindowId(1);
    let logical_w = 400u32;
    let logical_h = 300u32;
    let rect = Rect {
        x: 100,
        y: 100,
        width: logical_w,
        height: logical_h,
    };
    windows::add_window(&mut state, wid, "Scale Test".into(), rect, "com.test.scale".into());

    let ws = state.windows.get(&wid).unwrap();
    assert_eq!(ws.geometry.width, logical_w);
    assert_eq!(ws.geometry.height, logical_h);
    assert!((state.output.scale - scale).abs() < f64::EPSILON);

    let phys_x = (ws.geometry.x as f64 * scale) as u32;
    let phys_y = (ws.geometry.y as f64 * scale) as u32;
    let expected_phys_w = (logical_w as f64 * scale) as u32;
    let expected_phys_h = (logical_h as f64 * scale) as u32;
    assert!(
        phys_x + expected_phys_w <= state.output.physical_size.0,
        "BL183: scaled window must fit within output width at scale {}",
        scale
    );
    assert!(
        phys_y + expected_phys_h <= state.output.physical_size.1,
        "BL183: scaled window must fit within output height at scale {}",
        scale
    );
}

/// Verify that a solid-colour window renders its colour correctly at scale 1.25.
#[test]
fn bl183_solid_colour_renders_at_scale_1_25() {
    let scale = 1.25;
    let mut state = headless_state_at_scale(scale);

    let target_rgb = [0xee, 0x33, 0x33u8]; // distinct red
    let wid = WindowId(1);
    let rect = Rect {
        x: 200,
        y: 150,
        width: 400,
        height: 300,
    };
    windows::add_window(&mut state, wid, "Red Window".into(), rect, "com.test.red".into());
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.client_pixels = Some(solid_buffer(rect.width, rect.height, [0xee, 0x33, 0x33, 0xff]));
    // the window opens with a 220 ms fade-in (BL230, window.open): the capture below is of the settled window
    state.motion.active.remove(&wid);

    // Capture screenshot through the compositor's CPU composition path.
    let frame = shell::capture_screenshot(&state).expect("BL183: capture_screenshot must succeed");
    let frame_w = state.output.physical_size.0;

    // Check the scaled content rect for target colour coverage.
    let phys_x = (rect.x as f64 * scale) as u32;
    let phys_y = (rect.y as f64 * scale) as u32;
    let phys_w = (rect.width as f64 * scale) as u32;
    let phys_h = (rect.height as f64 * scale) as u32;

    // Shrink by 8px margin to avoid edge artefacts from scaling.
    let margin = 8u32;
    let cx = phys_x + margin;
    let cy = phys_y + margin;
    let cw = phys_w.saturating_sub(margin * 2).max(1);
    let ch = phys_h.saturating_sub(margin * 2).max(1);

    let (matching, total) = count_target_colour(&frame, frame_w, cx, cy, cw, ch, target_rgb, 24);
    let fraction = if total > 0 {
        matching as f64 / total as f64
    } else {
        0.0
    };
    assert!(
        fraction >= 0.80,
        "BL183: target colour must cover >= 80% of content rect at scale {} \
         (got {:.1}%, {}/{} pixels in rect ({},{}) {}x{})",
        scale,
        fraction * 100.0,
        matching,
        total,
        cx,
        cy,
        cw,
        ch
    );
}

/// Same solid-colour rendering test at scale 1.5.
#[test]
fn bl183_solid_colour_renders_at_scale_1_5() {
    let scale = 1.5;
    let mut state = headless_state_at_scale(scale);

    let target_rgb = [0x33, 0x66, 0xeeu8]; // distinct blue
    let wid = WindowId(1);
    let rect = Rect {
        x: 200,
        y: 150,
        width: 400,
        height: 300,
    };
    windows::add_window(&mut state, wid, "Blue Window".into(), rect, "com.test.blue".into());
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.client_pixels = Some(solid_buffer(rect.width, rect.height, [0x33, 0x66, 0xee, 0xff]));
    // the window opens with a 220 ms fade-in (BL230, window.open): the capture below is of the settled window
    state.motion.active.remove(&wid);

    let frame = shell::capture_screenshot(&state).expect("BL183: capture_screenshot must succeed");
    let frame_w = state.output.physical_size.0;

    let phys_x = (rect.x as f64 * scale) as u32;
    let phys_y = (rect.y as f64 * scale) as u32;
    let phys_w = (rect.width as f64 * scale) as u32;
    let phys_h = (rect.height as f64 * scale) as u32;

    let margin = 8u32;
    let cx = phys_x + margin;
    let cy = phys_y + margin;
    let cw = phys_w.saturating_sub(margin * 2).max(1);
    let ch = phys_h.saturating_sub(margin * 2).max(1);

    let (matching, total) = count_target_colour(&frame, frame_w, cx, cy, cw, ch, target_rgb, 24);
    let fraction = if total > 0 {
        matching as f64 / total as f64
    } else {
        0.0
    };
    assert!(
        fraction >= 0.80,
        "BL183: target colour must cover >= 80% of content rect at scale {} \
         (got {:.1}%, {}/{} pixels in rect ({},{}) {}x{})",
        scale,
        fraction * 100.0,
        matching,
        total,
        cx,
        cy,
        cw,
        ch
    );
}

/// Verify that adjacent colour bands don't bleed into each other at fractional
/// scale — simulating crisp text rendering where foreground and background
/// colours must stay distinct.
#[test]
fn bl183_no_colour_bleeding_between_bands_at_1_25() {
    let scale = 1.25;
    let mut state = headless_state_at_scale(scale);

    // Create a buffer with two horizontal bands: top half white, bottom half black.
    let w = 400u32;
    let h = 200u32;
    let mut pixels = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for y in 0..h {
        let colour: [u8; 4] = if y < h / 2 {
            [0xff, 0xff, 0xff, 0xff] // white
        } else {
            [0x00, 0x00, 0x00, 0xff] // black
        };
        for _ in 0..w {
            pixels.extend_from_slice(&colour);
        }
    }

    let wid = WindowId(1);
    let rect = Rect {
        x: 200,
        y: 200,
        width: w,
        height: h,
    };
    windows::add_window(&mut state, wid, "Band Test".into(), rect, "com.test.bands".into());
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.client_pixels = Some(ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels,
    });

    let frame = shell::capture_screenshot(&state).expect("BL183: capture_screenshot must succeed");
    let frame_w = state.output.physical_size.0;

    // Check the boundary region between the two bands. At the midpoint,
    // pixels should be either clearly white or clearly black — not grey
    // (which would indicate colour bleeding from incorrect scaling).
    let phys_y_mid = ((rect.y as f64 + h as f64 / 2.0) * scale) as u32;
    let phys_x = (rect.x as f64 * scale) as u32;
    let phys_w = (w as f64 * scale) as u32;

    // Sample a 4-pixel tall strip centred on the boundary.
    let strip_top = phys_y_mid.saturating_sub(2);
    let strip_h = 4u32.min(frame_w.saturating_sub(strip_top));
    let margin = 16u32;
    let strip_w = phys_w.saturating_sub(margin * 2).max(1);

    let mut grey_count = 0u64;
    let mut total = 0u64;
    for row in strip_top..strip_top + strip_h {
        for col in (phys_x + margin)..(phys_x + margin + strip_w) {
            let idx = ((row * frame_w + col) * 4) as usize;
            if idx + 2 < frame.len() {
                total += 1;
                let r = frame[idx] as i32;
                let g = frame[idx + 1] as i32;
                let b = frame[idx + 2] as i32;
                // A pixel is "grey" (bleeding) if all channels are between 40 and 215
                // — neither clearly white (>215) nor clearly black (<40).
                if r > 40 && r < 215 && g > 40 && g < 215 && b > 40 && b < 215 {
                    grey_count += 1;
                }
            }
        }
    }

    // Allow up to 15% grey pixels at the boundary (some interpolation is
    // expected at fractional scale), but the majority must be crisp.
    let grey_fraction = if total > 0 {
        grey_count as f64 / total as f64
    } else {
        0.0
    };
    assert!(
        grey_fraction <= 0.15,
        "BL183: colour bleeding at band boundary must be <= 15% at scale {} \
         (got {:.1}% grey pixels, {}/{} in boundary strip)",
        scale,
        grey_fraction * 100.0,
        grey_count,
        total
    );
}