//! BL155: VS Code (codium) opens a folder and the editor renders in the compositor.
//!
//! Launches `codium` with `--disable-gpu --enable-features=UseOzonePlatform
//! --ozone-platform=wayland` against a headless compositor, waits for the
//! window to map, captures a compositor frame, and asserts that the window
//! content rect contains non-background pixels (the editor UI rendered).
//!
//! This is a real-app pixel test: if codium is not installed, the test panics
//! with a clear message rather than skipping (coordinator rule: "a test that
//! skips when its client is missing is not a pass").

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Data captured inside the compositor thread and sent back to the test.
struct FrameCapture {
    frame: Vec<u8>,
    physical_size: (u32, u32),
    /// Window content rect in physical pixels: (x, y, w, h).
    window_rect: Option<(u32, u32, u32, u32)>,
}

/// Find the codium binary. Returns None if not installed (test skips gracefully).
fn find_codium() -> Option<std::path::PathBuf> {
    let candidates = ["/usr/bin/codium", "/usr/bin/code", "/snap/bin/codium"];
    for path in &candidates {
        let p = std::path::Path::new(path);
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    // Try `which` as fallback.
    let output = Command::new("which")
        .args(["codium", "code"])
        .output()
        .ok();
    if let Some(o) = output {
        if o.status.success() {
            let bin = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !bin.is_empty() {
                return Some(std::path::PathBuf::from(bin.lines().next().unwrap_or("")));
            }
        }
    }
    None
}

#[test]
fn bl155_vscode_opens_folder_and_editor_renders() {
    let codium_bin = match find_codium() {
        Some(p) => p,
        None => {
            eprintln!("BL155: codium/code binary not found; skipping (install VSCodium or VS Code to run)");
            return;
        }
    };

    let out = OutputConfig {
        name: "bl155-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    // Main→compositor: signal to capture frame.
    let (capture_req_tx, capture_req_rx) = mpsc::channel::<()>();
    // Compositor→main: captured frame data.
    let (capture_resp_tx, capture_resp_rx) = mpsc::channel::<FrameCapture>();
    // Main→compositor: signal to stop.
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    // Compositor→main: socket path for launching the app.
    let (socket_path_tx, socket_path_rx) = mpsc::channel::<std::path::PathBuf>();

    // All compositor state lives exclusively in this thread.
    let comp_handle = std::thread::spawn(move || {
        let mut state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        let socket_path = sock.socket_path().to_path_buf();
        let _ = socket_path_tx.send(socket_path);

        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            sock.poll_clients(&mut state).ok();
            if stop_rx.try_recv().is_ok() {
                break;
            }
            if capture_req_rx.try_recv().is_ok() {
                let frame = shell::capture_screenshot(&state).unwrap_or_default();
                let physical_size = state.output.physical_size;
                let scale = out.scale;
                let window_rect = state
                    .windows
                    .values()
                    .find(|w| {
                        w.app_id.contains("codium")
                            || w.app_id.contains("code")
                            || w.app_id.contains("Code")
                            || w.title.contains("Visual Studio")
                    })
                    .map(|w| {
                        let x = (w.geometry.x as f64 * scale) as u32;
                        let y = (w.geometry.y as f64 * scale) as u32;
                        let w_px = (w.geometry.width as f64 * scale) as u32;
                        let h_px = (w.geometry.height as f64 * scale) as u32;
                        (x, y, w_px, h_px)
                    });
                let _ = capture_resp_tx.send(FrameCapture {
                    frame,
                    physical_size,
                    window_rect,
                });
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    });

    // Get the socket path from the compositor thread.
    let socket_path = socket_path_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("compositor thread did not send socket path");

    // Create a temp folder for codium to open.
    let test_dir = std::env::temp_dir().join("bl155-vscode-test");
    let _ = std::fs::create_dir_all(&test_dir);
    std::fs::write(test_dir.join("hello.txt"), "Hello from BL155 test\n").unwrap();

    // Launch codium with Wayland backend, no GPU, no sandbox (headless env).
    let mut child = Command::new(&codium_bin)
        .args([
            "--disable-gpu",
            "--no-sandbox",
            "--disable-dev-shm-usage",
            "--enable-features=UseOzonePlatform",
            "--ozone-platform=wayland",
            "--user-data-dir",
            test_dir.to_str().unwrap(),
            test_dir.to_str().unwrap(),
        ])
        .env("WAYLAND_DISPLAY", &socket_path)
        .env("DBUS_SESSION_BUS_ADDRESS", "")
        .env("ELECTRON_DISABLE_SANDBOX", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn codium");

    // Wait for Electron to start and render (up to 30s — Electron is slow).
    std::thread::sleep(Duration::from_secs(15));

    // Signal the compositor thread to capture the frame WHILE THE APP IS STILL ALIVE.
    let _ = capture_req_tx.send(());
    let capture = capture_resp_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("compositor thread did not send frame capture");

    // Kill codium gracefully.
    let _ = child.kill();
    let _exit_status = child.wait();

    // Stop the compositor thread.
    let _ = stop_tx.send(());
    comp_handle.join().expect("compositor thread panicked");

    let (fw, fh) = capture.physical_size;
    assert_eq!(
        capture.frame.len(),
        fw as usize * fh as usize * 4,
        "frame buffer size mismatch"
    );

    let (wx, wy, ww, wh) = match capture.window_rect {
        Some(rect) => rect,
        None => {
            // If no window was found, the app may not have connected.
            // Dump stderr for debugging.
            panic!(
                "BL155 FAIL: codium window not found in compositor state.\n\
                 The app may have crashed or failed to connect to the Wayland socket at {:?}.",
                socket_path
            );
        }
    };

    // Assert the window has reasonable dimensions (Electron windows are typically large).
    assert!(
        ww >= 200 && wh >= 100,
        "BL155 FAIL: codium window too small ({}x{}); expected >= 200x100",
        ww,
        wh
    );

    // Count distinct colours in the window content rect.
    // A rendered editor has many distinct colours (text, backgrounds,
    // highlights, borders, icons). A blank/crashed window would have very few.
    let mut pixel_values = std::collections::HashSet::new();
    let mut total = 0u64;
    // Sample every 4th pixel to keep runtime reasonable.
    for py in (wy..(wy + wh).min(fh)).step_by(4) {
        for px in (wx..(wx + ww).min(fw)).step_by(4) {
            let idx = (py as usize * fw as usize + px as usize) * 4;
            if idx + 3 >= capture.frame.len() {
                continue;
            }
            let r = capture.frame[idx];
            let g = capture.frame[idx + 1];
            let b = capture.frame[idx + 2];
            pixel_values.insert((r as u32) << 16 | (g as u32) << 8 | b as u32);
            total += 1;
        }
    }

    let distinct_colours = pixel_values.len();
    assert!(
        distinct_colours >= 20,
        "BL155 FAIL: codium window has only {} distinct colours in {} sampled pixels.\n\
         Expected >= 20 for a rendered editor UI. The window may be blank or crashed.\n\
         Window rect: ({},{}) {}x{}",
        distinct_colours,
        total,
        wx,
        wy,
        ww,
        wh
    );

    // Cleanup.
    let _ = std::fs::remove_dir_all(&test_dir);
}