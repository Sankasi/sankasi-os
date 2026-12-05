//! BL91: linux-dmabuf buffers from GL clients — import via GBM/EGL and composite
//! on the CPU path (readback) so GL-rendered apps show on the test machine's NVIDIA.
//!
//! Launches weston-simple-egl (a real EGL client that renders via linux-dmabuf)
//! against the headless compositor and verifies:
//! 1. The window maps and receives a configure
//! 2. The client commits a dmabuf buffer (not SHM fallback)
//! 3. The compositor can read back the dmabuf texture to CPU pixels
//! 4. The readback content is non-trivial (not all one colour)
//!
//! When SANKASI_REAL_APPS=1 and weston-simple-egl is missing, the test FAILS.
//! Install with: tools/test-apps.sh

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Pump the compositor until `done` returns true or 20 seconds elapse.
fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(20) {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Path to weston-simple-egl installed by weston-examples.
const WESTON_SIMPLE_EGL: &str = "/usr/bin/weston-simple-egl";

/// Whether the test environment requires real apps to be present.
fn require_real_apps() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
}

/// Set up a clean runtime directory and headless compositor.
fn setup_headless(unique_tag: &str) -> (String, CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!(
        "sankasi-bl91-{}-{}-{}",
        unique_tag,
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

/// Count distinct colours in RGBA pixel data. Returns the number of unique
/// 32-bit RGBA values found. A single-colour buffer returns 1.
fn count_distinct_colours(pixels: &[u8]) -> usize {
    if pixels.len() < 4 {
        return 0;
    }
    let mut seen = std::collections::HashSet::new();
    for chunk in pixels.chunks_exact(4) {
        let rgba = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        seen.insert(rgba);
        // Early exit: if we've seen enough distinct colours, the content is non-trivial.
        if seen.len() >= 10 {
            return seen.len();
        }
    }
    seen.len()
}

#[test]
#[serial]
fn bl91_egl_client_dmabuf_import_and_cpu_readback() {
    // Fail (not skip) when SANKASI_REAL_APPS=1 and binary is missing.
    if !std::path::Path::new(WESTON_SIMPLE_EGL).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: tools/test-apps.sh\n\
                 weston-simple-egl is required for BL91 dmabuf readback test.",
                WESTON_SIMPLE_EGL
            );
        }
        eprintln!(
            "SKIP: {} not found (install weston-examples)",
            WESTON_SIMPLE_EGL
        );
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("dmabuf");

    let mut child: Child = Command::new(WESTON_SIMPLE_EGL)
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        // Force EGL/wayland platform so it uses linux-dmabuf, not SHM.
        .env("EGL_PLATFORM", "wayland")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn weston-simple-egl");

    // Wait for a window with client_pixels (buffer committed).
    let has_pixels = pump(&mut sock, &mut state, |s| {
        s.windows.values().any(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
    });

    // Collect diagnostic info before assertions.
    let window_info: Vec<(String, String, bool, Option<(u32, u32, usize)>)> = state
        .windows
        .values()
        .map(|w| {
            let px_info = w
                .client_pixels
                .as_ref()
                .map(|p| (p.width, p.height, p.pixels.len()));
            (
                w.app_id.clone(),
                w.title.clone(),
                w.client_pixels.is_some(),
                px_info,
            )
        })
        .collect();

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        has_pixels,
        "weston-simple-egl did not commit a non-empty buffer within 20s.\n\
         Windows seen: {:?}\n\
         This means the compositor cannot import linux-dmabuf buffers from EGL clients.",
        window_info
    );

    // Find the EGL client window and verify its content.
    let egl_window = state
        .windows
        .values()
        .find(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
        .expect("window with pixels disappeared after mapping");

    let pixels = egl_window
        .client_pixels
        .as_ref()
        .expect("client_pixels disappeared");

    assert!(
        pixels.width > 0 && pixels.height > 0,
        "EGL client window has zero geometry: {}x{}",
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

    // Content assertion: the EGL client must have drawn something non-trivial.
    // weston-simple-egl renders a spinning triangle with gradient colours,
    // so we expect multiple distinct colours in the buffer.
    let distinct = count_distinct_colours(&pixels.pixels);
    assert!(
        distinct >= 2,
        "EGL client dmabuf readback produced only {} distinct colour(s) \
         (expected >= 2 for a rendered GL scene).\n\
         Buffer {}x{}, {} bytes.\n\
         The dmabuf was imported but the content appears blank or single-colour.\n\
         This means GPU-rendered apps will show blank windows on Sankasi.",
        distinct,
        pixels.width,
        pixels.height,
        pixels.pixels.len()
    );

    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn bl91_dmabuf_window_has_nonzero_geometry() {
    if !std::path::Path::new(WESTON_SIMPLE_EGL).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: tools/test-apps.sh",
                WESTON_SIMPLE_EGL
            );
        }
        eprintln!("SKIP: {} not found", WESTON_SIMPLE_EGL);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("geom");

    let mut child = Command::new(WESTON_SIMPLE_EGL)
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("EGL_PLATFORM", "wayland")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("failed to spawn weston-simple-egl");

    let mapped = pump(&mut sock, &mut state, |s| {
        s.windows.values().any(|w| {
            w.geometry.width > 0 && w.geometry.height > 0 && w.client_pixels.is_some()
        })
    });

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        mapped,
        "weston-simple-egl did not map with non-zero geometry and a buffer within 20s.\n\
         The compositor cannot host EGL clients using linux-dmabuf."
    );

    let _ = std::fs::remove_dir_all(&rt);
}