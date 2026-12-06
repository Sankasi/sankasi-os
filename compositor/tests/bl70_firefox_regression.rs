//! BL70: Firefox ESR regression test against the headless compositor.
//!
//! Launches real `firefox-esr` as an external Wayland client connected to a
//! headless compositor socket, navigates to a coloured data: URL, waits for
//! the window to appear and render, then captures a screenshot and asserts
//! that non-background pixels exist inside the window rect — proving Firefox
//! drew page content through the compositor's CPU composition path.
//!
//! This guards against regressions where protocol gaps or buffer handling
//! bugs cause Firefox windows to appear blank on Sankasi.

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

/// Target page colour for the BL70 data: URL — distinct red (#ee3333).
/// Chosen to be far from both the desktop ground (#1a1a1e) and common
/// window chrome colours so coverage measurement is unambiguous.
const TARGET_COLOUR: [u8; 3] = [0xee, 0x33, 0x33];

/// Minimum fraction of the content rect that must match the target colour
/// for the test to pass. 80% allows for scrollbar, border, and subpixel
/// rendering variation while still catching a blank or empty-content window.
const MIN_COVERAGE_FRACTION: f64 = 0.80;

/// Count pixels in a rect that match the target colour within tolerance.
/// Returns (matching_pixels, total_pixels_checked).
fn count_target_colour_pixels(
    frame: &[u8],
    width: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> (u64, u64) {
    let mut matching = 0u64;
    let mut total = 0u64;
    // Tolerance of 24 per channel accounts for GPU/CPU colour space differences,
    // compression artefacts, and subpixel rendering variations.
    let tol: i32 = 24;
    for row in y..(y + h).min(width) {
        for col in x..(x + w).min(width) {
            let idx = ((row * width + col) * 4) as usize;
            if idx + 2 < frame.len() {
                total += 1;
                let r = frame[idx] as i32;
                let g = frame[idx + 1] as i32;
                let b = frame[idx + 2] as i32;
                if (r - TARGET_COLOUR[0] as i32).abs() <= tol
                    && (g - TARGET_COLOUR[1] as i32).abs() <= tol
                    && (b - TARGET_COLOUR[2] as i32).abs() <= tol
                {
                    matching += 1;
                }
            }
        }
    }
    (matching, total)
}

/// Find the bounding box of all windows in the compositor state.
/// Returns (x, y, w, h) of the union of all window geometries.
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
        Some((min_x, min_y, (max_x - min_x) as u32, (max_y - min_y) as u32))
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
fn bl70_firefox_esr_renders_page_content() {
    if !installed("firefox-esr") {
        eprintln!("SKIP BL70: firefox-esr is not installed on this host");
        return;
    }
    let _lock = ENV.lock().unwrap();

    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bl70-firefox");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();

    // Use a unique socket name to avoid collisions with other tests.
    let sock_name = format!("wayland-bl70-{}", std::process::id());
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

    // Launch firefox-esr with a coloured data: URL that produces a solid
    // red (#ee3333) page. This distinct colour is far from desktop ground
    // and window chrome, enabling unambiguous coverage measurement.
    // The --no-remote flag prevents connecting to an existing Firefox instance.
    // MOZ_ENABLE_WAYLAND=1 forces the Wayland backend.
    let firefox = Command::new("firefox-esr")
        .args([
            "--no-remote",
            "--no-first-run",
            "--no-default-browser-check",
            "--safe-mode",
            "data:text/html,<body style='background:#ee3333;margin:0;padding:0;width:100vw;height:100vh'></body>",
        ])
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("MOZ_DISABLE_GPU_SANDBOX", "1")
        // BL70: force software rendering so Firefox uses llvmpipe instead of
        // trying EGL/GBM, which the headless CPU-only compositor cannot import.
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("MOZ_DISABLE_RDD_SANDBOX", "1")
        .env("WEBRENDER_FORCE_SOFTWARE", "1")
        .env("HOME", &tmp)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("firefox.log")).unwrap())
        .spawn()
        .expect("spawn firefox-esr");

    let _guard = Kill(firefox);

    // Pump the compositor event loop until Firefox creates a window with
    // non-zero dimensions, or timeout after 30 seconds.
    let t0 = Instant::now();
    let mut window_appeared = false;
    while t0.elapsed() < Duration::from_secs(30) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        if state.windows.values().any(|ws| ws.geometry.width > 0 && ws.geometry.height > 0) {
            window_appeared = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        window_appeared,
        "BL70: Firefox must create a visible window within 30 seconds"
    );

    // Give Firefox extra time to render page content into its buffers.
    // Headless rendering can be slow; we pump for up to 15 more seconds.
    let render_deadline = Instant::now();
    let mut rendered = false;
    while render_deadline.elapsed() < Duration::from_secs(15) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );

        // Try to capture and check for target colour coverage.
        if let Ok(frame) = shell::capture_screenshot(&state) {
            if let Some((wx, wy, ww, wh)) = windows_bounds(&state) {
                // Shrink the check rect by 32px on each side to avoid
                // window decorations / title bar pixels.
                let margin = 32i32;
                let cx = (wx + margin).max(0) as u32;
                let cy = (wy + margin).max(0) as u32;
                let cw = (ww as i32 - margin * 2).max(64) as u32;
                let ch = (wh as i32 - margin * 2).max(64) as u32;
                let (matching, total) =
                    count_target_colour_pixels(&frame, 1920, cx, cy, cw, ch);
                if total > 0 {
                    let fraction = matching as f64 / total as f64;
                    eprintln!(
                        "BL70: target colour coverage {}/{} = {:.1}% in rect ({},{}) {}x{}",
                        matching, total, fraction * 100.0, cx, cy, cw, ch
                    );
                    if fraction >= MIN_COVERAGE_FRACTION {
                        rendered = true;
                        break;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    // BL70: when coverage stays below MIN_COVERAGE_FRACTION after the full
    // render-wait timeout, the test MUST fail — not skip. The coordinator
    // ruling (reopened 12:22 MST) states: "the test passes on >=100
    // non-background pixels, which the empty window frame satisfies; the test machine
    // shows Firefox as an empty window. Assert the page colour fills most
    // of the content area." A graceful skip here masks the exact regression
    // this test guards against. Only the binary-absent check above may skip.
    assert!(
        rendered,
        "BL70 FAIL: Firefox connected and created a window, but the page colour \
         (#ee3333) did not fill {:.0}% of the content rect within 15s. \
         The window is rendering but page content is missing or the compositor \
         cannot import Firefox's buffers. Check firefox.log in {:?}",
        MIN_COVERAGE_FRACTION * 100.0,
        tmp
    );
}