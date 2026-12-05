//! BL263: Screenshots must composite ALL client-drawn layer surfaces, including
//! TopBar and popups (layer >= ABOVE_WINDOWS). Previously the CPU draw path
//! skipped these surfaces, causing screenshots to show stale bar content and
//! miss popups entirely.
//!
//! This test creates a fake TopBar-like client-drawn surface at layer 20
//! (ABOVE_WINDOWS) with distinctive pixels, takes a screenshot via
//! capture_screenshot, and asserts the distinctive pixels appear in the frame.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId,
};

/// The distinctive colour we paint into the fake TopBar surface.
const TOPBAR_R: u8 = 0xDE;
const TOPBAR_G: u8 = 0xAD;
const TOPBAR_B: u8 = 0xBE;

/// Count pixels matching the distinctive TopBar colour in a frame.
fn count_topbar_pixels(frame: &[u8], width: u32, height: u32) -> u64 {
    let mut count = 0u64;
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            if idx + 2 < frame.len() {
                if frame[idx] == TOPBAR_R && frame[idx + 1] == TOPBAR_G && frame[idx + 2] == TOPBAR_B
                {
                    count += 1;
                }
            }
        }
    }
    count
}

fn make_test_config() -> OutputConfig {
    OutputConfig {
        name: "TEST-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

fn make_distinctive_pixels(w: u32, h: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for i in 0..(w * h) as usize {
        pixels[i * 4] = r;
        pixels[i * 4 + 1] = g;
        pixels[i * 4 + 2] = b;
        pixels[i * 4 + 3] = 255;
    }
    pixels
}

/// BL263: A client-drawn surface at layer >= ABOVE_WINDOWS must appear in
/// capture_screenshot output. This is the exact bug reported: TopBar surfaces
/// were skipped by the CPU draw path because of the `ss.layer < ABOVE_WINDOWS`
/// guard, so screenshots showed stale bar content.
#[test]
fn bl263_screenshot_includes_above_windows_layer_surfaces() {
    let config = make_test_config();
    let mut state = CompositorState::new(config);

    // Create a client-drawn shell surface simulating a TopBar at layer 20 (ABOVE_WINDOWS).
    let bar_w = 400u32;
    let bar_h = 32u32;
    let id = ShellSurfaceId(9000);
    shell::add_shell_surface(
        &mut state,
        id,
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: bar_w,
            height: bar_h,
        },
        20, // ABOVE_WINDOWS
    );

    // Mark as client_drawn and attach pixel buffer so capture_screenshot can blit it.
    if let Some((_sid, ss)) = state.shell_surfaces.iter_mut().find(|(sid, _)| **sid == id) {
        ss.client_drawn = true;
        ss.visible = true;
        ss.client_pixels = Some(ClientBufferPixels {
            width: bar_w,
            height: bar_h,
            scale: 1,
            pixels: make_distinctive_pixels(bar_w, bar_h, TOPBAR_R, TOPBAR_G, TOPBAR_B),
        });
    }

    // Take a screenshot — this is the path that was broken.
    let frame = shell::capture_screenshot(&state).expect("capture_screenshot must succeed");

    let (w, h) = state.output.physical_size;
    let topbar_count = count_topbar_pixels(&frame, w, h);

    assert!(
        topbar_count > 0,
        "BL263: screenshot must include TopBar pixels (layer >= ABOVE_WINDOWS), \
         found {} matching pixels in {}x{} frame. \
         The CPU draw path must composite ALL client-drawn layer surfaces.",
        topbar_count,
        w,
        h
    );
}

/// BL263: A popup surface (also above windows) must appear in screenshots.
#[test]
fn bl263_screenshot_includes_popup_surfaces() {
    let config = make_test_config();
    let mut state = CompositorState::new(config);

    // Create a popup-like surface at layer 25 (above TopBar).
    let pop_w = 200u32;
    let pop_h = 150u32;
    let pop_r: u8 = 0xCA;
    let pop_g: u8 = 0xFE;
    let pop_b: u8 = 0x42;
    let id = ShellSurfaceId(9001);
    shell::add_shell_surface(
        &mut state,
        id,
        ShellKind::ControlCentre,
        Rect {
            x: 100,
            y: 50,
            width: pop_w,
            height: pop_h,
        },
        25, // above TopBar
    );

    if let Some((_sid, ss)) = state.shell_surfaces.iter_mut().find(|(sid, _)| **sid == id) {
        ss.client_drawn = true;
        ss.visible = true;
        ss.client_pixels = Some(ClientBufferPixels {
            width: pop_w,
            height: pop_h,
            scale: 1,
            pixels: make_distinctive_pixels(pop_w, pop_h, pop_r, pop_g, pop_b),
        });
    }

    let frame = shell::capture_screenshot(&state).expect("capture_screenshot must succeed");

    let (w, h) = state.output.physical_size;
    let mut popup_count = 0u64;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 2 < frame.len()
                && frame[idx] == pop_r
                && frame[idx + 1] == pop_g
                && frame[idx + 2] == pop_b
            {
                popup_count += 1;
            }
        }
    }

    assert!(
        popup_count > 0,
        "BL263: screenshot must include popup pixels (layer 25), \
         found {} matching pixels. Popups must not be skipped by CPU draw.",
        popup_count
    );
}

/// BL263: Below-windows surfaces still appear (regression guard).
#[test]
fn bl263_screenshot_still_includes_below_windows_surfaces() {
    let config = make_test_config();
    let mut state = CompositorState::new(config);

    // Background layer at layer 0 (below windows).
    let bg_w = 300u32;
    let bg_h = 200u32;
    let bg_r: u8 = 0x11;
    let bg_g: u8 = 0x22;
    let bg_b: u8 = 0x33;
    let id = ShellSurfaceId(9002);
    shell::add_shell_surface(
        &mut state,
        id,
        ShellKind::Wallpaper,
        Rect {
            x: 0,
            y: 0,
            width: bg_w,
            height: bg_h,
        },
        0, // below everything
    );

    if let Some((_sid, ss)) = state.shell_surfaces.iter_mut().find(|(sid, _)| **sid == id) {
        ss.client_drawn = true;
        ss.visible = true;
        ss.client_pixels = Some(ClientBufferPixels {
            width: bg_w,
            height: bg_h,
            scale: 1,
            pixels: make_distinctive_pixels(bg_w, bg_h, bg_r, bg_g, bg_b),
        });
    }

    let frame = shell::capture_screenshot(&state).expect("capture_screenshot must succeed");

    let (w, h) = state.output.physical_size;
    let mut bg_count = 0u64;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 2 < frame.len()
                && frame[idx] == bg_r
                && frame[idx + 1] == bg_g
                && frame[idx + 2] == bg_b
            {
                bg_count += 1;
            }
        }
    }

    assert!(
        bg_count > 0,
        "BL263: below-windows surfaces must still appear in screenshots (regression guard), \
         found {} matching pixels",
        bg_count
    );
}
// ---------------------------------------------------------------------------
// BL507: Screenshot tool — Super+Shift+S saves to ~/Pictures/Screenshots as PNG
// ---------------------------------------------------------------------------

/// BL507: save_screenshot creates a valid PNG file with correct dimensions.
#[test]
fn bl507_save_screenshot_creates_valid_png() {
    use std::path::PathBuf;

    let tmp = std::env::temp_dir().join("bl507_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // Create a 4×2 RGBA test frame (solid red).
    let w: u32 = 4;
    let h: u32 = 2;
    let pixel = [255u8, 0, 0, 255];
    let rgba: Vec<u8> = std::iter::repeat(pixel).take((w * h) as usize).flatten().collect();

    let path = sankasi_compositor::capture::save_screenshot(
        &tmp,
        "BL507-test",
        w,
        h,
        &rgba,
    )
    .expect("BL507: save_screenshot must succeed");

    // File must exist under Pictures/Screenshots.
    assert!(path.exists(), "BL507: screenshot file must exist at {:?}", path);
    assert!(
        path.to_string_lossy().contains("Screenshots"),
        "BL507: file must be in Screenshots directory"
    );

    // File must begin with PNG signature.
    let data = std::fs::read(&path).unwrap();
    assert!(
        data.starts_with(b"\x89PNG\r\n\x1a\n"),
        "BL507: file must have valid PNG signature"
    );

    // Decode and verify dimensions.
    let img = image::open(&path).expect("BL507: must decode as valid PNG");
    assert_eq!(img.width(), w, "BL507: PNG width must match");
    assert_eq!(img.height(), h, "BL507: PNG height must match");

    // Verify pixel content (red channel should be 255).
    let rgb = img.to_rgb8();
    assert_eq!(rgb[(0, 0)][0], 255, "BL507: red channel must be 255");
    assert_eq!(rgb[(0, 0)][1], 0, "BL507: green channel must be 0");
    assert_eq!(rgb[(0, 0)][2], 0, "BL507: blue channel must be 0");

    // Cleanup.
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// BL507: save_screenshot handles duplicate filenames by appending a counter.
#[test]
fn bl507_save_screenshot_handles_duplicate_names() {
    let tmp = std::env::temp_dir().join("bl507_dup_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let pixel = [0u8, 255, 0, 255];
    let rgba: Vec<u8> = std::iter::repeat(pixel).take(1).flatten().collect(); // 1×1 green pixel

    let path1 = sankasi_compositor::capture::save_screenshot(&tmp, "dup", 1, 1, &rgba)
        .expect("first save must succeed");
    let path2 = sankasi_compositor::capture::save_screenshot(&tmp, "dup", 1, 1, &rgba)
        .expect("second save must succeed with different name");

    assert_ne!(path1, path2, "BL507: duplicate saves must produce different paths");
    assert!(path1.exists(), "BL507: first file must still exist");
    assert!(path2.exists(), "BL507: second file must exist");

    // Cleanup.
    let _ = std::fs::remove_file(&path1);
    let _ = std::fs::remove_file(&path2);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// BL507: window_key_action maps Super+Shift+S to Screenshot.
#[test]
fn bl507_super_shift_s_maps_to_screenshot_action() {
    use sankasi_compositor::input::{window_key_action, WindowKeyAction, KeyModifiers};

    let sup_shift = KeyModifiers {
        super_key: true,
        shift: true,
        ..KeyModifiers::default()
    };

    assert_eq!(
        window_key_action(sup_shift, 31),
        Some(WindowKeyAction::Screenshot),
        "BL507: Super+Shift+S (evdev 31) must map to Screenshot"
    );
}
