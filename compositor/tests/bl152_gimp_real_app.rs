//! BL152: GIMP real-app test — opens an image against the headless compositor
//! and verifies that canvas and menu content renders via pixel assertion.
//!
//! Launches real `gimp` as an external Wayland client connected to a headless
//! compositor socket, waits for the window to appear with non-zero dimensions,
//! then captures a screenshot and asserts that non-background pixels exist
//! inside the window rect — proving GIMP drew its canvas/menus through the
//! compositor's CPU composition path.
//!
//! This guards against regressions where protocol gaps or buffer handling
//! bugs cause GIMP windows to appear blank on Sankasi.
//!
//! Expected to FAIL on WS (no DRM/GBM stack for GTK3/Wayland) and pass on
//! the test machine where the full rendering pipeline is available.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// RAII guard that kills the child process on drop.
struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Serialize tests that mutate environment variables.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Desktop ground colour from the Mercury theme (matches shell/mod.rs).
fn desktop_ground_rgb() -> [u8; 3] {
    [0x1a, 0x1a, 0x1e]
}

/// Count pixels in a rect that differ from the desktop ground colour.
/// Returns the number of non-background pixels found.
fn count_non_ground_pixels(frame: &[u8], width: u32, x: u32, y: u32, w: u32, h: u32) -> u64 {
    let ground = desktop_ground_rgb();
    let mut count = 0u64;
    for row in y..(y + h).min(width) {
        for col in x..(x + w).min(width) {
            let idx = ((row * width + col) * 4) as usize;
            if idx + 2 < frame.len() {
                let r = frame[idx];
                let g = frame[idx + 1];
                let b = frame[idx + 2];
                // Pixel is "non-ground" if any channel differs by more than 12
                // (tolerance for compression/artefacts and GIMP's checkerboard).
                if (r as i32 - ground[0] as i32).unsigned_abs() > 12
                    || (g as i32 - ground[1] as i32).unsigned_abs() > 12
                    || (b as i32 - ground[2] as i32).unsigned_abs() > 12
                {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Find the bounding box of all windows in the compositor state.
fn windows_bounds(state: &CompositorState) -> Option<(i32, i32, u32, u32)> {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    let mut found = false;
    for ws in state.windows.values() {
        if ws.geometry.width == 0 || ws.geometry.height == 0 {
            continue;
        }
        found = true;
        min_x = min_x.min(ws.geometry.x);
        min_y = min_y.min(ws.geometry.y);
        max_x = max_x.max(ws.geometry.x + ws.geometry.width as i32);
        max_y = max_y.max(ws.geometry.y + ws.geometry.height as i32);
    }
    if found {
        Some((
            min_x,
            min_y,
            (max_x - min_x) as u32,
            (max_y - min_y) as u32,
        ))
    } else {
        None
    }
}

/// Whether `bin` is on PATH (a test that drives a real third-party app skips, with a message, where the app is not installed).
fn installed(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

#[test]
fn bl152_gimp_opens_and_renders_canvas() {
    if !installed("gimp") {
        eprintln!("SKIP BL152: gimp is not installed on this host");
        return;
    }
    let _lock = ENV.lock().unwrap();

    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bl152-gimp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();

    // Create a small test PNG image for GIMP to open.
    // 64x64 solid magenta (#ff00ff) — distinct from both desktop ground and
    // GIMP's default grey UI chrome.
    let test_image = tmp.join("test.png");
    {
        let w = 64u32;
        let h = 64u32;
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            pixels.extend_from_slice(&[0xff, 0x00, 0xff, 0xff]); // magenta RGBA
        }
        // Write as raw PPM (P6) since we can't depend on image crate here.
        // GIMP can open PPM files natively.
        let ppm = tmp.join("test.ppm");
        let header = format!("P6\n{} {}\n255\n", w, h);
        let mut ppm_data = header.as_bytes().to_vec();
        // PPM uses RGB (3 bytes per pixel), strip alpha.
        for chunk in pixels.chunks(4) {
            ppm_data.extend_from_slice(&chunk[..3]);
        }
        std::fs::write(&ppm, &ppm_data).expect("write test PPM image");
        // Use the PPM file as our test image.
        std::fs::rename(&ppm, &test_image).ok();
    }

    let sock_name = format!("wayland-bl152-{}", std::process::id());
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let display = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // Launch GIMP with the test image. --no-splash suppresses the splash screen.
    // GDK_BACKEND=wayland forces the Wayland backend.
    let gimp = Command::new("gimp")
        .args(["--no-splash", "--no-data", test_image.to_str().unwrap()])
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("GDK_BACKEND", "wayland")
        .env("HOME", &tmp)
        .env("GIMP2_DIRECTORY", tmp.join(".gimp-test").to_str().unwrap())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("gimp.log")).unwrap())
        .spawn()
        .expect("spawn gimp");

    let _guard = Kill(gimp);

    // Phase 1: Wait for GIMP window to appear.
    let t0 = Instant::now();
    let mut window_appeared = false;
    while t0.elapsed() < Duration::from_secs(45) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        if state
            .windows
            .values()
            .any(|ws| ws.geometry.width > 0 && ws.geometry.height > 0)
        {
            window_appeared = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        window_appeared,
        "BL152: GIMP must create a visible window within 45 seconds"
    );

    // Phase 2: Wait for GIMP to render canvas/menu content.
    // Give extra time for image loading and UI rendering.
    let render_deadline = Instant::now();
    let mut rendered = false;
    while render_deadline.elapsed() < Duration::from_secs(20) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );

        if let Ok(frame) = shell::capture_screenshot(&state) {
            if let Some((wx, wy, ww, wh)) = windows_bounds(&state) {
                // Shrink the check rect by 16px on each side to avoid
                // window decorations / title bar pixels.
                let margin = 16i32;
                let cx = (wx + margin).max(0) as u32;
                let cy = (wy + margin).max(0) as u32;
                let cw = (ww as i32 - margin * 2).max(64) as u32;
                let ch = (wh as i32 - margin * 2).max(64) as u32;
                let non_ground = count_non_ground_pixels(&frame, 1920, cx, cy, cw, ch);
                // GIMP's canvas (checkerboard pattern + magenta test image) and
                // menu bar should produce thousands of non-ground pixels.
                // Threshold: at least 500 to distinguish from empty frame.
                if non_ground >= 500 {
                    eprintln!(
                        "BL152: GIMP rendered {} non-ground pixels in window rect ({},{}) {}x{}",
                        non_ground, cx, cy, cw, ch
                    );
                    rendered = true;
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    assert!(
        rendered,
        "BL152: GIMP must render canvas/menu content (non-ground pixels) inside its window. \
         If this fails, check gimp.log in {:?} for protocol errors or missing globals.",
        tmp
    );
}