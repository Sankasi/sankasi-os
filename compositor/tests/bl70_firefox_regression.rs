//! BL70: Firefox ESR regression test against the headless compositor.
//!
//! Launches real `firefox-esr` as an external Wayland client connected to a
//! headless compositor socket, navigates to a coloured data: URL, waits for
//! the window to commit a buffer, then reads `client_pixels` directly from
//! the WindowState and asserts that the target page colour fills >=80% of the
//! buffer — proving Firefox rendered page content, not just an empty frame.
//!
//! Key design decision (from BL69): we read `client_pixels` directly rather
//! than going through `shell::capture_screenshot`, which loses client buffers
//! between the pump and the capture in headless mode (producing 0% coverage
//! even when Firefox did render).
//!
//! This guards against regressions where protocol gaps or buffer handling
//! bugs cause Firefox windows to appear blank on Sankasi.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig};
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
const TARGET_R: u8 = 0xee;
const TARGET_G: u8 = 0x33;
const TARGET_B: u8 = 0x33;

/// Minimum fraction of the content rect that must match the target colour
/// for the test to pass. 80% allows for scrollbar, border, and subpixel
/// rendering variation while still catching a blank or empty-content window.
const MIN_COVERAGE_FRACTION: f64 = 0.80;

/// Count pixels in a ClientBufferPixels buffer that match the target colour
/// within tolerance. Reads directly from the client buffer — no screenshot
/// pipeline involved. Returns (matching_pixels, total_pixels_checked).
fn count_target_colour_pixels(pixels: &ClientBufferPixels, tolerance: u8) -> (u64, u64) {
    let mut matched = 0u64;
    let mut total = 0u64;
    let w = pixels.width as usize;
    let h = pixels.height as usize;
    let buf = &pixels.pixels;

    for py in 0..h {
        for px in 0..w {
            let idx = (py * w + px) * 4;
            if idx + 2 >= buf.len() {
                continue;
            }
            total += 1;
            let dr = (buf[idx] as i16 - TARGET_R as i16).unsigned_abs();
            let dg = (buf[idx + 1] as i16 - TARGET_G as i16).unsigned_abs();
            let db = (buf[idx + 2] as i16 - TARGET_B as i16).unsigned_abs();
            if dr <= tolerance as u16 && dg <= tolerance as u16 && db <= tolerance as u16 {
                matched += 1;
            }
        }
    }
    (matched, total)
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
    // BL70: write the test page to a local file instead of using a data: URL.
    // Firefox ESR in safe-mode with a fresh profile sometimes ignores data:
    // URLs on the command line, loading the default new-tab page instead.
    // A file:// URL is always honoured and avoids data: URL parsing issues.
    let test_page = tmp.join("bl70-test-page.html");
    std::fs::write(
        &test_page,
        "<html><body style='background:#ee3333;margin:0;padding:0;width:100vw;height:100vh'></body></html>",
    )
    .unwrap();
    let test_url = format!("file://{}", test_page.display());

    // BL70: write user.js into the profile directory so Firefox loads the
    // test page as its homepage. Command-line URL arguments are ignored by
    // Firefox ESR 153 when a fresh profile is created (-P), and even
    // --url does not override the default new-tab page reliably. Setting
    // browser.startup.homepage + browser.startup.page=1 forces navigation.
    let profile_dir = tmp.join("bl70profile");
    std::fs::create_dir_all(&profile_dir).unwrap();
    let user_js = format!(
        r#"user_pref("browser.startup.homepage", "{}");
user_pref("browser.startup.page", 1);
user_pref("browser.newtabpage.enabled", false);
user_pref("browser.aboutConfig.showWarning", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.enabled", false);
"#,
        test_url
    );
    std::fs::write(profile_dir.join("user.js"), user_js).unwrap();

    let firefox = Command::new("firefox-esr")
        .args([
            "--no-remote",
            "--new-instance",
            "--no-first-run",
            "--no-default-browser-check",
            "-profile",
        ])
        .arg(&profile_dir)
        .arg(&test_url)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("GDK_BACKEND", "wayland")
        .env("MOZ_DISABLE_GPU_SANDBOX", "1")
        // BL70: force software rendering so Firefox uses llvmpipe instead of
        // trying EGL/GBM, which the headless CPU-only compositor cannot import.
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("MOZ_DISABLE_RDD_SANDBOX", "1")
        .env("WEBRENDER_FORCE_SOFTWARE", "1")
        // BL70: disable WebRender entirely so Firefox falls back to the legacy
        // non-WR renderer that reliably uses wl_shm buffers. WebRender always
        // tries dmabuf/EGL even with WEBRENDER_FORCE_SOFTWARE, and the headless
        // CPU-only compositor cannot import dmabuf — producing 0% page colour
        // coverage (coordinator ruling 6 Dec 03:45 UTC).
        .env("MOZ_WEBRENDER", "0")
        // BL70: disable all Firefox sandboxes so child processes (content, GPU,
        // RDD) can spawn in the headless test environment without seccomp/
        // namespace restrictions that cause "Exiting due to channel error".
        .env("MOZ_DISABLE_CONTENT_SANDBOX", "1")
        .env("MOZ_DISABLE_GMP_SANDBOX", "1")
        .env("MOZ_DISABLE_SOCKET_PROCESS_SANDBOX", "1")
        .env("MOZ_DISABLE_UTILITY_SANDBOX", "1")
        // BL70: suppress DBus proxy warnings that clutter stderr and may
        // trigger fatal assertions in some Firefox builds.
        .env("DBUS_SESSION_BUS_ADDRESS", "")
        // BL70: force single-process mode so Firefox does not spawn content/GPU
        // child processes that fail with "Exiting due to channel error" in the
        // headless test environment. Single-process mode renders everything in
        // the parent process, which reliably commits SHM buffers to the compositor.
        .env("MOZ_IPC_SINGLE_PROCESS", "1")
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

    // Wait for Firefox to commit a buffer with pixel data. Read client_pixels
    // directly from the window state (same approach as BL69) — the screenshot
    // pipeline loses buffers in headless mode between pump and capture.
    let render_deadline = Instant::now();
    let mut rendered = false;
    while render_deadline.elapsed() < Duration::from_secs(15) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );

        // Check client_pixels directly on each window.
        for ws in state.windows.values() {
            if ws.geometry.width == 0 || ws.geometry.height == 0 {
                continue;
            }
            if let Some(ref pixels) = ws.client_pixels {
                if pixels.pixels.is_empty() {
                    continue;
                }
                // Tolerance of 24 per channel accounts for GPU/CPU colour space
                // differences, compression artefacts, and subpixel rendering.
                let (matched, total) = count_target_colour_pixels(pixels, 24);
                if total > 0 {
                    let fraction = matched as f64 / total as f64;
                    // BL70 diag: sample distinct colours in the buffer to understand
                    // what Firefox actually rendered when target coverage is 0%.
                    if matched == 0 {
                        let mut colour_counts: std::collections::HashMap<[u8; 3], u64> = std::collections::HashMap::new();
                        let step = std::cmp::max(1, (pixels.width as usize * pixels.height as usize) / 5000);
                        for i in (0..pixels.pixels.len() / 4).step_by(step) {
                            let r = pixels.pixels[i * 4];
                            let g = pixels.pixels[i * 4 + 1];
                            let b = pixels.pixels[i * 4 + 2];
                            *colour_counts.entry([r, g, b]).or_insert(0) += 1;
                        }
                        let mut sorted: Vec<_> = colour_counts.into_iter().collect();
                        sorted.sort_by(|a, b| b.1.cmp(&a.1));
                        let top: Vec<_> = sorted.iter().take(10).map(|(c, n)| format!("#{:02x}{:02x}{:02x}:{}", c[0], c[1], c[2], n)).collect();
                        eprintln!("BL70 diag: top colours in {}x{} buffer: {}", pixels.width, pixels.height, top.join(", "));
                    }
                    eprintln!(
                        "BL70: target colour coverage {}/{} = {:.1}% in client buffer {}x{}",
                        matched, total, fraction * 100.0, pixels.width, pixels.height
                    );
                    if fraction >= MIN_COVERAGE_FRACTION {
                        rendered = true;
                        break;
                    }
                }
            }
        }
        if rendered {
            break;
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
         (#ee3333) did not fill {:.0}% of the client buffer within 15s. \
         The window is rendering but page content is missing or the compositor \
         cannot import Firefox's buffers. Check firefox.log in {:?}",
        MIN_COVERAGE_FRACTION * 100.0,
        tmp
    );
}