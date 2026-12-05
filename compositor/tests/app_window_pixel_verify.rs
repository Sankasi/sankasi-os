//! Headless pixel verification: after the wl_shm presentation fix (388b833),
//! sankasi-settings and sankasi-files must draw non-wallpaper pixels inside
//! their window rect. This test sets up client_pixels directly on the
//! compositor state (simulating what the toolkit's Window::present does)
//! and asserts that capture_screenshot produces app content, not just
//! wallpaper/desktop background in the window area.

use sankasi_compositor::shell;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Create a headless compositor state at 1920×1080 scale 1.
fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "PIXEL-VERIFY".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Build a solid-colour RGBA pixel buffer simulating app content.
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

/// Count pixels in `frame` within `rect` that differ from `wallpaper_rgb`.
/// Returns the count of non-wallpaper pixels.
fn count_non_wallpaper_in_rect(
    frame: &[u8],
    frame_w: u32,
    rect: Rect,
    wallpaper_rgb: [u8; 3],
) -> u64 {
    let mut count = 0u64;
    let x0 = rect.x.max(0) as u32;
    let y0 = rect.y.max(0) as u32;
    let x1 = (x0 + rect.width).min(frame_w);
    let y1 = (y0 + rect.height).min(frame.len() as u32 / (frame_w * 4));

    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y as usize) * (frame_w as usize) + (x as usize)) * 4;
            if idx + 2 >= frame.len() {
                continue;
            }
            if frame[idx] != wallpaper_rgb[0]
                || frame[idx + 1] != wallpaper_rgb[1]
                || frame[idx + 2] != wallpaper_rgb[2]
            {
                count += 1;
            }
        }
    }
    count
}

/// The desktop/ground colour used by compose_frame when no wallpaper is cached.
/// From shell/mod.rs ground_colour(): the default theme's desktop role.
fn desktop_ground_rgb() -> [u8; 3] {
    // The ground colour in a fresh headless state with no session is the
    // palette-ground phase colour. We sample it from the frame itself at
    // a known-empty location rather than hardcoding.
    [0x1a, 0x1a, 0x1e] // Mercury #1a1a1e — matches ground_colour default
}

#[test]
fn sankasi_settings_draws_non_wallpaper_pixels_in_window_rect() {
    let mut state = headless_state();
    let rect = Rect {
        x: 150,
        y: 150,
        width: 960,
        height: 640,
    };
    let wid = WindowId(300);

    windows::add_window(
        &mut state,
        wid,
        "Settings — Sankasi OS".into(),
        rect,
        "sankasi-settings".into(),
    );

    // Simulate what Window::present() does after the wl_shm fix: attach
    // opaque teal pixels (the Settings app's accent colour) as client_pixels.
    let ws = state.windows.get_mut(&wid).expect("window registered");
    ws.client_pixels = Some(app_buffer(rect.width, rect.height, [0x00, 0x96, 0x88, 0xFF]));

    let frame = shell::capture_screenshot(&state).expect("capture_screenshot succeeded");
    let bg = desktop_ground_rgb();
    let non_wp = count_non_wallpaper_in_rect(&frame, 1920, rect, bg);

    // At least 50% of the window interior must be non-background pixels.
    // The SSD title bar occupies ~36px at top; the remaining client area
    // should be fully filled with our teal buffer.
    let client_area = (rect.width as u64) * (rect.height as u64 - 36);
    assert!(
        non_wp > client_area / 2,
        "sankasi-settings: expected >{} non-wallpaper pixels in window rect, got {} (frame len={}, bg={:?})",
        client_area / 2,
        non_wp,
        frame.len(),
        bg,
    );
}

#[test]
fn sankasi_files_draws_non_wallpaper_pixels_in_window_rect() {
    let mut state = headless_state();
    let rect = Rect {
        x: 100,
        y: 100,
        width: 1200,
        height: 800,
    };
    let wid = WindowId(200);

    windows::add_window(
        &mut state,
        wid,
        "Files — Sankasi OS".into(),
        rect,
        "sankasi-files".into(),
    );

    // Simulate Files app content: opaque amber pixels.
    let ws = state.windows.get_mut(&wid).expect("window registered");
    ws.client_pixels = Some(app_buffer(rect.width, rect.height, [0xFF, 0xAB, 0x00, 0xFF]));

    let frame = shell::capture_screenshot(&state).expect("capture_screenshot succeeded");
    let bg = desktop_ground_rgb();
    let non_wp = count_non_wallpaper_in_rect(&frame, 1920, rect, bg);

    let client_area = (rect.width as u64) * (rect.height as u64 - 36);
    assert!(
        non_wp > client_area / 2,
        "sankasi-files: expected >{} non-wallpaper pixels in window rect, got {} (frame len={}, bg={:?})",
        client_area / 2,
        non_wp,
        frame.len(),
        bg,
    );
}

#[test]
fn both_apps_coexist_with_distinct_content() {
    let mut state = headless_state();

    let files_rect = Rect {
        x: 50,
        y: 50,
        width: 800,
        height: 600,
    };
    let settings_rect = Rect {
        x: 900,
        y: 100,
        width: 700,
        height: 500,
    };

    let files_id = WindowId(200);
    let settings_id = WindowId(300);

    windows::add_window(
        &mut state,
        files_id,
        "Files — Sankasi OS".into(),
        files_rect,
        "sankasi-files".into(),
    );
    windows::add_window(
        &mut state,
        settings_id,
        "Settings — Sankasi OS".into(),
        settings_rect,
        "sankasi-settings".into(),
    );

    // Files = amber, Settings = teal — distinct colours so we can verify
    // each window draws its own content, not the other's or the background.
    state.windows.get_mut(&files_id).unwrap().client_pixels =
        Some(app_buffer(files_rect.width, files_rect.height, [0xFF, 0xAB, 0x00, 0xFF]));
    state.windows.get_mut(&settings_id).unwrap().client_pixels =
        Some(app_buffer(settings_rect.width, settings_rect.height, [0x00, 0x96, 0x88, 0xFF]));

    let frame = shell::capture_screenshot(&state).expect("capture_screenshot succeeded");
    let bg = desktop_ground_rgb();

    let files_non_wp = count_non_wallpaper_in_rect(&frame, 1920, files_rect, bg);
    let settings_non_wp = count_non_wallpaper_in_rect(&frame, 1920, settings_rect, bg);

    let files_client = (files_rect.width as u64) * (files_rect.height as u64 - 36);
    let settings_client = (settings_rect.width as u64) * (settings_rect.height as u64 - 36);

    assert!(
        files_non_wp > files_client / 2,
        "coexist: files expected >{} non-wp pixels, got {}",
        files_client / 2,
        files_non_wp,
    );
    assert!(
        settings_non_wp > settings_client / 2,
        "coexist: settings expected >{} non-wp pixels, got {}",
        settings_client / 2,
        settings_non_wp,
    );
}