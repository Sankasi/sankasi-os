//! BL169: sankasi-terminal must stay maximized at the usable area after map.
//!
//! Regression test for a compositor bug where the real sankasi-terminal is
//! un-maximized to 800x600 shortly after mapping. The client correctly sends
//! set_maximized() and commits a full-size buffer, but the compositor sends
//! a subsequent non-maximized configure(800,600,[]) that overrides it.
//!
//! This test launches the real sankasi-terminal binary against a headless
//! compositor, waits for the window to appear and settle, then asserts:
//! 1. The window geometry matches the usable area (output minus top bar).
//! 2. The window's maximized flag is true.
//! 3. No subsequent configure shrinks the window below the usable area.
//!
//! MUST FAIL if the compositor sends a non-maximized configure after map.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// RAII guard that kills the child process on drop.
struct Kill(Option<Child>);
impl Kill {
    fn new(c: Child) -> Self {
        Self(Some(c))
    }
    fn take(&mut self) -> Option<Child> {
        self.0.take()
    }
}
impl Drop for Kill {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Top bar height from compositor/src/windows/mod.rs TOP_BAR_HEIGHT.
const TOP_BAR_HEIGHT: u32 = 28;
/// SSD titlebar height from compositor/src/ssd.rs TITLEBAR_HEIGHT.
/// Maximised windows with chrome have their geometry.y offset by this amount
/// below the top bar, so the usable height is output - TOP_BAR - TITLEBAR.
const TITLEBAR_HEIGHT: u32 = 28;

#[test]
fn bl169_sankasi_terminal_stays_maximized_after_map() {
    // Build sankasi-terminal if not already built.
    let terminal_bin = std::path::Path::new(env!("CARGO_TARGET_DIR"))
        .join("debug")
        .join("sankasi-terminal");
    if !terminal_bin.exists() {
        let status = Command::new("cargo")
            .args(["build", "-p", "sankasi-terminal"])
            .env("CARGO_TARGET_DIR", env!("CARGO_TARGET_DIR"))
            .status()
            .expect("failed to build sankasi-terminal");
        assert!(status.success(), "sankasi-terminal build failed");
    }

    let out = OutputConfig {
        name: "bl169-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let socket_path = sock.socket_path().to_path_buf();
    let display_name = socket_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // Launch real sankasi-terminal.
    let child = Command::new(&terminal_bin)
        .env("WAYLAND_DISPLAY", &display_name)
        .env("DBUS_SESSION_BUS_ADDRESS", "")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn sankasi-terminal");
    let mut guard = Kill::new(child);

    // Pump compositor until the terminal window appears and settles.
    // The client calls set_maximized() immediately, so we wait for a
    // maximized window to appear, then continue pumping to detect any
    // subsequent un-maximize configure.
    let t0 = Instant::now();
    let mut window_found = false;
    let mut settle_deadline = None;
    while t0.elapsed() < Duration::from_secs(30) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );

        // Check for a maximized window with non-zero geometry.
        for ws in state.windows.values() {
            if ws.geometry.width > 0 && ws.geometry.height > 0 && ws.maximized {
                if !window_found {
                    window_found = true;
                    // Give the compositor time to send any spurious
                    // un-maximize configure (the bug sends serial 10
                    // within ~500ms of the initial maximize).
                    settle_deadline = Some(Instant::now() + Duration::from_secs(3));
                }
                break;
            }
        }

        if let Some(deadline) = settle_deadline {
            if Instant::now() >= deadline {
                break;
            }
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    assert!(
        window_found,
        "BL169 FAILED: sankasi-terminal must create a maximized window within 30 seconds"
    );

    // Extra pump cycles to ensure any late un-maximize configure is processed.
    for _ in 0..40 {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // ASSERT: find the sankasi-terminal window and verify it is still maximized
    // at the usable area size.
    let usable_w = out.physical_size.0;
    // Maximised windows with chrome sit below both the top bar and the SSD
    // titlebar: geometry.y = TOP_BAR_HEIGHT + TITLEBAR_HEIGHT, and the content
    // height is output minus both reserves.
    let usable_h = out.physical_size.1 - TOP_BAR_HEIGHT - TITLEBAR_HEIGHT;
    let expected_y = (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT) as i32;

    let mut found_terminal = false;
    for ws in state.windows.values() {
        // Identify the terminal window by app_id or by being the largest maximized window.
        let is_terminal = ws.app_id.contains("terminal")
            || ws.app_id.contains("sankasi-terminal")
            || (ws.maximized && ws.geometry.width >= usable_w - 10);

        if !is_terminal {
            continue;
        }

        found_terminal = true;

        eprintln!(
            "BL169: window app_id='{}' geometry=({},{}) {}x{} maximized={} fullscreen={}",
            ws.app_id,
            ws.geometry.x,
            ws.geometry.y,
            ws.geometry.width,
            ws.geometry.height,
            ws.maximized,
            ws.fullscreen
        );

        // CRITICAL ASSERTION: window must still be maximized.
        assert!(
            ws.maximized,
            "BL169 FAILED: sankasi-terminal was un-maximized after map! \
             geometry={}x{} maximized=false. \
             The compositor sent a non-maximized configure after the client's \
             set_maximized() + buffer commit. Check wayland_socket.rs for code \
             paths that send configure(800,600,[]) after map — likely in \
             toggle_maximize_now TS9 fallback or place_window.",
            ws.geometry.width,
            ws.geometry.height
        );

        // ASSERT: geometry must match usable area (within tolerance for rounding).
        let width_diff = (ws.geometry.width as i32 - usable_w as i32).unsigned_abs();
        let height_diff = (ws.geometry.height as i32 - usable_h as i32).unsigned_abs();
        assert!(
            width_diff <= 4 && height_diff <= 4,
            "BL169 FAILED: sankasi-terminal maximized geometry {}x{} does not match \
             usable area {}x{} (diff: w={}, h={}). \
             The compositor may have sent a configure with wrong dimensions.",
            ws.geometry.width,
            ws.geometry.height,
            usable_w,
            usable_h,
            width_diff,
            height_diff
        );

        // ASSERT: window position must be at (0, expected_y) for maximized with chrome.
        assert!(
            ws.geometry.x == 0 && ws.geometry.y == expected_y,
            "BL169 FAILED: maximized terminal at ({},{}) instead of (0,{}). \
             Window is not positioned at the usable area origin.",
            ws.geometry.x,
            ws.geometry.y,
            expected_y
        );
    }

    assert!(
        found_terminal,
        "BL169 FAILED: could not find sankasi-terminal window in compositor state. \
         Found {} windows total.",
        state.windows.len()
    );

    // Capture screenshot to verify the terminal actually rendered content.
    if let Ok(frame) = shell::capture_screenshot(&state) {
        let ground = [0x1a_u8, 0x1a, 0x1e];
        let mut non_ground = 0u64;
        let fw = out.physical_size.0;
        let fh = out.physical_size.1;
        // Sample the centre of the usable area (avoid top bar).
        let sample_y = TOP_BAR_HEIGHT + 100;
        let sample_h = 200u32;
        for row in sample_y..(sample_y + sample_h).min(fh) {
            for col in 100..(fw - 100) {
                let idx = ((row * fw + col) * 4) as usize;
                if idx + 2 < frame.len() {
                    let r = frame[idx];
                    let g = frame[idx + 1];
                    let b = frame[idx + 2];
                    if (r as i32 - ground[0] as i32).unsigned_abs() > 8
                        || (g as i32 - ground[1] as i32).unsigned_abs() > 8
                        || (b as i32 - ground[2] as i32).unsigned_abs() > 8
                    {
                        non_ground += 1;
                    }
                }
            }
        }
        eprintln!(
            "BL169: terminal rendered {} non-ground pixels in sample region",
            non_ground
        );
        assert!(
            non_ground >= 100,
            "BL169 FAILED: terminal window exists but has no visible content \
             ({} non-ground pixels). The compositor may not be compositing \
             the terminal's buffers.",
            non_ground
        );
    }

    eprintln!("BL169 PASSED: sankasi-terminal stays maximized at usable area");

    // Clean up.
    if let Some(mut c) = guard.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}