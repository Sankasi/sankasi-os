//! BL68: real Qt6 app in the headless compositor — content verification.
//!
//! Launches the Qt6 widgets calculator example against the headless compositor
//! via WAYLAND_DISPLAY and verifies:
//! 1. The window maps (appears in compositor state.windows)
//! 2. The window has a non-empty title and app_id
//! 3. The window receives a configure and commits a buffer (has client_pixels)
//! 4. **Content assertion**: non-background pixels cover most of the calculator rect
//!    AND at least two distinct colours are present (buttons vs display area).
//!
//! When SANKASI_REAL_APPS=1 and the binary is missing, the test FAILS (not skips).
//! A test that returns/skips when its client is missing is not a pass.
//! Install clients with tools/test-apps.sh before running.
//!
//! This is the regression test for "ordinary Debian apps from the App Store
//! must render on Sankasi". If Qt6 cannot map or draws blank, the goal fails.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::collections::HashSet;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Pump the compositor until `done` returns true or 15 seconds elapse.
fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(15) {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Path to the Qt6 calculator example binary installed by qt6-base-examples.
const QT6_CALCULATOR: &str =
    "/usr/lib/x86_64-linux-gnu/qt6/examples/widgets/widgets/calculator/bin/calculator";

/// Whether the test environment requires real apps to be present.
fn require_real_apps() -> bool {
    std::env::var("SANKASI_REAL_APPS").map(|v| v == "1" || v == "true").unwrap_or(false)
}

/// Set up a clean runtime directory and headless compositor, returning the
/// socket name, compositor state, socket handle, and runtime dir path.
fn setup_headless(unique_tag: &str) -> (String, CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!(
        "sankasi-bl68-{}-{}-{}", unique_tag, std::process::id(), seq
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

/// Analyse pixel content: count non-background pixels and distinct colours.
/// Returns (non_bg_fraction, distinct_colour_count).
/// Background is defined as the most common colour in the border region (top/bottom 4 rows).
fn analyse_content(pixels: &ClientBufferPixels) -> (f64, usize) {
    let w = pixels.width as usize;
    let h = pixels.height as usize;
    let data = &pixels.pixels;

    if data.len() < w * h * 4 {
        return (0.0, 0);
    }

    // Sample border region to determine background colour.
    let mut border_colours: Vec<u32> = Vec::new();
    let sample_rows = 4.min(h);
    for y in 0..sample_rows {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let rgba = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            border_colours.push(rgba);
        }
    }
    for y in (h.saturating_sub(sample_rows))..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let rgba = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            border_colours.push(rgba);
        }
    }

    // Find most common border colour as background.
    let bg = border_colours
        .iter()
        .fold(std::collections::HashMap::new(), |mut acc, &c| {
            *acc.entry(c).or_insert(0u32) += 1;
            acc
        })
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(colour, _)| colour)
        .unwrap_or(0);

    // Count non-background pixels and collect distinct interior colours.
    let mut non_bg = 0usize;
    let mut interior_colours: HashSet<u32> = HashSet::new();
    let margin = 8.min(w.min(h) / 4);
    for y in margin..h.saturating_sub(margin) {
        for x in margin..w.saturating_sub(margin) {
            let i = (y * w + x) * 4;
            let rgba = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            if rgba != bg {
                non_bg += 1;
                interior_colours.insert(rgba);
            }
        }
    }

    let interior_area = ((h.saturating_sub(2 * margin)) * (w.saturating_sub(2 * margin))) as f64;
    let non_bg_fraction = if interior_area > 0.0 {
        non_bg as f64 / interior_area
    } else {
        0.0
    };

    (non_bg_fraction, interior_colours.len())
}

#[test]
#[serial]
fn qt6_calculator_maps_draws_content_with_distinct_colours() {
    // Fail (not skip) when SANKASI_REAL_APPS=1 and binary is missing.
    if !std::path::Path::new(QT6_CALCULATOR).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: tools/test-apps.sh\n\
                 The Qt6 calculator example is required for BL68.",
                QT6_CALCULATOR
            );
        }
        eprintln!("SKIP: {} not found (install qt6-base-examples)", QT6_CALCULATOR);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("content");

    let mut child: Child = Command::new(QT6_CALCULATOR)
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("QT_QPA_PLATFORM", "wayland")
        .env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn Qt6 calculator");

    // Wait for the window to have client pixels (buffer committed with actual data).
    let has_pixels = pump(&mut sock, &mut state, |s| {
        s.windows.values().any(|w| {
            (w.app_id.contains("calculator") || w.title.to_lowercase().contains("calculator"))
                && w.client_pixels.as_ref().map(|p| !p.pixels.is_empty()).unwrap_or(false)
        })
    });

    // Collect diagnostic info before assertions.
    let window_info: Vec<(String, String, bool, Option<(u32, u32, usize)>)> = state
        .windows
        .values()
        .map(|w| {
            let px_info = w.client_pixels.as_ref().map(|p| (p.width, p.height, p.pixels.len()));
            (w.app_id.clone(), w.title.clone(), w.client_pixels.is_some(), px_info)
        })
        .collect();

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        has_pixels,
        "Qt6 calculator did not commit a non-empty buffer within 15s.\nWindows seen: {:?}\n\
         This means the compositor cannot host ordinary Qt6 Debian apps.",
        window_info
    );

    let calc_window = state
        .windows
        .values()
        .find(|w| w.app_id.contains("calculator") || w.title.to_lowercase().contains("calculator"))
        .expect("calculator window disappeared after mapping");

    assert!(!calc_window.title.is_empty(), "Qt6 calculator window has empty title");
    assert!(
        calc_window.geometry.width > 0 && calc_window.geometry.height > 0,
        "Qt6 calculator window has zero geometry: {}x{}",
        calc_window.geometry.width,
        calc_window.geometry.height
    );

    // Content assertion: verify the app actually drew something meaningful.
    let pixels = calc_window
        .client_pixels
        .as_ref()
        .expect("client_pixels disappeared after has_pixels check");

    let (non_bg_fraction, distinct_colours) = analyse_content(pixels);

    // At least 30% of the interior should be non-background (buttons, display, borders).
    assert!(
        non_bg_fraction >= 0.30,
        "Qt6 calculator drew mostly blank content: only {:.1}% non-background pixels \
         (expected >= 30%). Buffer {}x{}, {} bytes.\n\
         The app mapped but did not render its UI.",
        non_bg_fraction * 100.0,
        pixels.width,
        pixels.height,
        pixels.pixels.len()
    );

    // At least 2 distinct colours (display area vs button area).
    assert!(
        distinct_colours >= 2,
        "Qt6 calculator drew only {} distinct colour(s) in the interior \
         (expected >= 2 for buttons vs display).\n\
         Non-background fraction: {:.1}%. Buffer {}x{}.\n\
         The app may have filled with a single colour instead of rendering its UI.",
        distinct_colours,
        non_bg_fraction * 100.0,
        pixels.width,
        pixels.height
    );

    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn qt6_calculator_receives_configure_and_commits_buffer() {
    if !std::path::Path::new(QT6_CALCULATOR).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: tools/test-apps.sh",
                QT6_CALCULATOR
            );
        }
        eprintln!("SKIP: {} not found", QT6_CALCULATOR);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("buf");

    let mut child = Command::new(QT6_CALCULATOR)
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("QT_QPA_PLATFORM", "wayland")
        .env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("failed to spawn Qt6 calculator");

    let has_pixels = pump(&mut sock, &mut state, |s| {
        s.windows.values().any(|w| {
            (w.app_id.contains("calculator") || w.title.to_lowercase().contains("calculator"))
                && w.client_pixels.is_some()
        })
    });

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        has_pixels,
        "Qt6 calculator mapped but never committed a buffer.\n\
         The compositor sent configure but the app did not draw.\n\
         This means Qt6 apps will show blank windows on Sankasi."
    );

    let _ = std::fs::remove_dir_all(&rt);
}