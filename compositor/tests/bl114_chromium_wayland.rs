//! BL114: Chromium/Electron apps map and draw page content in the headless compositor.
//!
//! Launches chromium --ozone-platform=wayland with a coloured data: URL and verifies:
//! 1. The window maps with non-zero geometry
//! 2. The client commits buffers with actual pixel data
//! 3. The drawn content contains multiple distinct colours (proving the page rendered,
//!    not just a blank white or black window)
//!
//! When SANKASI_REAL_APPS=1 and chromium is missing, the test FAILS (not skips).
//! Install with: sudo apt-get install chromium

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::collections::HashSet;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Pump the compositor until `done` returns true or timeout elapses.
fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    timeout: Duration,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

const CHROMIUM_BIN: &str = "/usr/bin/chromium";

/// A data: URL that renders a page with multiple distinct coloured regions.
/// Red top-left quadrant, green top-right, blue bottom-left, yellow bottom-right.
/// This ensures we can distinguish a rendered page from a blank window.
const TEST_PAGE_URL: &str = "data:text/html,<html><body style='margin:0;padding:0;overflow:hidden'>\
<div style='position:absolute;top:0;left:0;width:50%;height:50%;background:red'></div>\
<div style='position:absolute;top:0;right:0;width:50%;height:50%;background:green'></div>\
<div style='position:absolute;bottom:0;left:0;width:50%;height:50%;background:blue'></div>\
<div style='position:absolute;bottom:0;right:0;width:50%;height:50%;background:yellow'></div>\
</body></html>";

fn require_real_apps() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
}

fn setup_headless(tag: &str) -> (String, CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!(
        "sankasi-bl114-{}-{}-{}",
        tag,
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_dir_all(&rt);
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    let socket_name = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    (socket_name, state, sock, rt)
}

/// Count distinct colours in RGBA pixel data, sampling every Nth pixel for speed.
/// Returns the number of unique 32-bit RGBA values found.
fn count_distinct_colours_sampled(pixels: &[u8], sample_step: usize) -> usize {
    if pixels.len() < 4 {
        return 0;
    }
    let mut seen = HashSet::new();
    for i in (0..pixels.len()).step_by(4 * sample_step) {
        if i + 3 >= pixels.len() {
            break;
        }
        let rgba = u32::from_le_bytes([pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]);
        seen.insert(rgba);
        // Early exit: enough distinct colours to prove non-trivial content.
        if seen.len() >= 20 {
            return seen.len();
        }
    }
    seen.len()
}

#[test]
#[serial]
fn bl114_chromium_maps_and_draws_coloured_page() {
    // Fail (not skip) when SANKASI_REAL_APPS=1 and chromium is missing.
    if !std::path::Path::new(CHROMIUM_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install chromium",
                CHROMIUM_BIN
            );
        }
        eprintln!("SKIP: {} not found", CHROMIUM_BIN);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("chromium");

    let mut child: Child = Command::new(CHROMIUM_BIN)
        .args([
            "--ozone-platform=wayland",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-software-rasterizer",
            "--disable-dev-shm-usage",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-sync",
            "--disable-translate",
            "--disable-extensions",
            "--window-size=640,480",
            "--force-color-profile=srgb",
            TEST_PAGE_URL,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn chromium");

    // Wait for a window with pixel data. Chromium takes longer to start than mpv.
    let has_pixels = pump(&mut sock, &mut state, Duration::from_secs(30), |s| {
        s.windows.values().any(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
    });

    let window_info: Vec<(String, String, bool, Option<(u32, u32, usize)>)> = state
        .windows
        .values()
        .map(|w| {
            let px = w
                .client_pixels
                .as_ref()
                .map(|p| (p.width, p.height, p.pixels.len()));
            (w.app_id.clone(), w.title.clone(), w.client_pixels.is_some(), px)
        })
        .collect();

    if !has_pixels {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "Chromium did not commit a non-empty buffer within 30s.\nWindows seen: {:?}\n\
             Chromium/Electron apps cannot render on Sankasi.",
            window_info
        );
    }

    // Give Chromium extra time to finish rendering the page content.
    std::thread::sleep(Duration::from_secs(2));
    pump(&mut sock, &mut state, Duration::from_secs(5), |_s| false);

    let chrome_window = state
        .windows
        .values()
        .find(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
        .expect("chromium window disappeared after mapping");

    let pixels = chrome_window
        .client_pixels
        .as_ref()
        .expect("pixels disappeared");

    assert!(
        pixels.width > 0 && pixels.height > 0,
        "Chromium window has zero geometry: {}x{}",
        pixels.width,
        pixels.height
    );

    assert_eq!(
        pixels.pixels.len(),
        (pixels.width as usize) * (pixels.height as usize) * 4,
        "pixel buffer size mismatch: expected {} bytes for {}x{}, got {}",
        (pixels.width as usize) * (pixels.height as usize) * 4,
        pixels.width,
        pixels.height,
        pixels.pixels.len()
    );

    // Content assertion: the coloured data: page must produce multiple distinct colours.
    // We expect at least 4 (red, green, blue, yellow quadrants) plus UI chrome colours.
    // Sample every 4th pixel for speed on large buffers.
    let distinct = count_distinct_colours_sampled(&pixels.pixels, 4);

    assert!(
        distinct >= 3,
        "Chromium drew only {} distinct colour(s) in the page content \
         (expected >= 3 for a multi-coloured data: page).\n\
         Buffer {}x{}, {} bytes.\n\
         The window mapped but the page content appears blank or single-colour.\n\
         This means Chromium/Electron apps show blank windows on Sankasi.",
        distinct,
        pixels.width,
        pixels.height,
        pixels.pixels.len()
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn bl114_chromium_maps_with_nonzero_geometry() {
    if !std::path::Path::new(CHROMIUM_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install chromium",
                CHROMIUM_BIN
            );
        }
        eprintln!("SKIP: {} not found", CHROMIUM_BIN);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("geom");

    let mut child = Command::new(CHROMIUM_BIN)
        .args([
            "--ozone-platform=wayland",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-software-rasterizer",
            "--disable-dev-shm-usage",
            "--no-first-run",
            "--no-default-browser-check",
            "--window-size=640,480",
            TEST_PAGE_URL,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("failed to spawn chromium");

    let mapped = pump(&mut sock, &mut state, Duration::from_secs(30), |s| {
        s.windows.values().any(|w| {
            w.geometry.width > 0 && w.geometry.height > 0 && w.client_pixels.is_some()
        })
    });

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        mapped,
        "Chromium did not map with non-zero geometry and a buffer within 30s.\n\
         Chromium/Electron apps cannot create windows on Sankasi."
    );

    let _ = std::fs::remove_dir_all(&rt);
}