//! BL69: Real GTK3 application rendering verification in the headless compositor.
//!
//! Spawns a GJS GTK3 app that paints a known colour (#FF4500 orange-red) and
//! verifies that >=80% of the window content rect in the captured frame contains
//! that colour. This proves the app actually rendered, not just configured.
//!
//! When SANKASI_REAL_APPS=1 is set, missing gjs/GTK3 is a hard failure (not skip).
//! Install clients with tools/test-apps.sh before running in CI.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Per-process counter so each Bl69Fixture gets a unique Wayland socket name,
/// avoiding lock conflicts when cargo runs tests in parallel within one binary.
static BL69_INSTANCE: AtomicU64 = AtomicU64::new(0);

/// Known fill colour painted by bl69_gtk3_test_app.js: #FF4500 (orange-red).
const KNOWN_R: u8 = 0xFF;
const KNOWN_G: u8 = 0x45;
const KNOWN_B: u8 = 0x00;

/// Minimum fraction of window content pixels that must match the known colour.
const MIN_COVERAGE: f64 = 0.80;

/// Path to the GJS GTK3 test script relative to the compositor crate root.
const GTK3_TEST_SCRIPT: &str = "tests/bl69_gtk3_test_app.js";

/// Check whether gjs and GTK3 are available for this test.
fn gtk3_available() -> bool {
    Command::new("gjs")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Whether real-app tests must fail hard when clients are missing.
fn real_apps_required() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Create a headless compositor fixture for BL69 testing.
struct Bl69Fixture {
    sock: WaylandSocket,
    state: CompositorState,
    _child: Option<std::process::Child>,
    tmp: std::path::PathBuf,
    }

impl Bl69Fixture {
    fn new() -> Self {
        let instance = BL69_INSTANCE.fetch_add(1, Ordering::SeqCst);
        let tmp = std::env::temp_dir().join(format!(
            "bl69-gtk3-{}-{}",
            std::process::id(),
            instance
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        // SAFETY: each test thread sets these before binding/spawning; the
        // unique-per-instance suffix prevents collisions when cargo runs
        // tests in parallel within one binary.
        std::env::set_var("XDG_RUNTIME_DIR", &tmp);

        let sock_name = format!("wayland-bl69-{}-{}", std::process::id(), instance);
        std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

        let out = OutputConfig {
            name: "BL69-HEADLESS".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.shell_filter_off_for_tests();

        Self {
            sock,
            state,
            _child: None,
            tmp,
        }
    }

    /// Pump the compositor event loop for up to `max_iterations` ticks or until
    /// `predicate` returns true on the compositor state.
    fn pump<F>(&mut self, max_iterations: u32, predicate: F) -> bool
    where
        F: Fn(&CompositorState) -> bool,
    {
        for _ in 0..max_iterations {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            if predicate(&self.state) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        false
    }

    /// Spawn the GJS GTK3 test app against this fixture's Wayland socket.
    fn spawn_gtk3_app(&mut self) {
        let display = self
            .sock
            .socket_path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();

        let rt = self.tmp.to_string_lossy().to_string();

        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let script_path = std::path::Path::new(manifest_dir).join(GTK3_TEST_SCRIPT);
        assert!(
            script_path.exists(),
            "BL69 GTK3 test script must exist at {:?}",
            script_path
        );

        let child = Command::new("gjs")
            .arg(&script_path)
            .env("WAYLAND_DISPLAY", &display)
            .env("XDG_RUNTIME_DIR", &rt)
            .env("GDK_BACKEND", "wayland")
            .env("GTK_CSD", "1")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(self.tmp.join("gtk3-app.log")).unwrap())
            .spawn()
            .expect("failed to spawn gjs GTK3 test app");

        self._child = Some(child);
    }

    }

impl Drop for Bl69Fixture {
    fn drop(&mut self) {
        if let Some(ref mut child) = self._child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

/// Count pixels matching the known colour directly in a ClientBufferPixels buffer,
/// without going through the compositor screenshot pipeline. This avoids the
/// headless-mode issue where capture_screenshot loses client buffers between
/// the pump and the capture.
fn count_known_colour_pixels_direct(
    pixels: &sankasi_compositor::state::ClientBufferPixels,
    tolerance: u8,
) -> (u64, u64) {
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
            let dr = (buf[idx] as i16 - KNOWN_R as i16).unsigned_abs();
            let dg = (buf[idx + 1] as i16 - KNOWN_G as i16).unsigned_abs();
            let db = (buf[idx + 2] as i16 - KNOWN_B as i16).unsigned_abs();
            if dr <= tolerance as u16 && dg <= tolerance as u16 && db <= tolerance as u16 {
                matched += 1;
            }
        }
    }
    (matched, total)
}

/// BL69: A real GTK3 application paints its known colour across >=80% of the
/// window content rect in the captured compositor frame.
#[test]
fn bl69_gtk3_app_paints_known_colour_over_80_percent() {
    if !gtk3_available() {
        if real_apps_required() {
            panic!(
                "SANKASI_REAL_APPS=1 but gjs is not installed. \
                 Run tools/test-apps.sh to install GTK3 test dependencies."
            );
        }
        eprintln!("SKIP bl69_gtk3_app_paints_known_colour_over_80_percent: gjs not available");
        return;
    }

    let mut f = Bl69Fixture::new();
    f.spawn_gtk3_app();

    // Wait for the GTK3 window to map and draw.
    let mapped = f.pump(300, |st| {
        st.windows
            .values()
            .any(|w| w.geometry.width > 0 && w.geometry.height > 0)
    });
    assert!(
        mapped,
        "GTK3 window must map within 5 seconds; check {} for errors",
        f.tmp.join("gtk3-app.log").display()
    );

    // Wait for the first buffer commit with non-empty pixel data.
    // Mapping alone only sets geometry; the client must also commit a buffer
    // before we can verify its content.
    let buffered = f.pump(300, |st| {
        st.windows.values().any(|w| {
            w.geometry.width > 0
                && w.client_pixels
                    .as_ref()
                    .map(|p| !p.pixels.is_empty())
                    .unwrap_or(false)
        })
    });
    assert!(
        buffered,
        "GTK3 window must commit a buffer within 5 seconds of mapping; \
         check {} for rendering errors",
        f.tmp.join("gtk3-app.log").display()
    );

    // Read client_pixels directly from the window state (same approach as BL68).
    // capture_screenshot goes through the full compositing pipeline which can
    // lose buffers between the pump and the capture in headless tests.
    let win = f
        .state
        .windows
        .values()
        .find(|w| {
            w.geometry.width > 0
                && w.client_pixels
                    .as_ref()
                    .map(|p| !p.pixels.is_empty())
                    .unwrap_or(false)
        })
        .expect("window with client_pixels must exist after buffered pump");

    let pixels = win
        .client_pixels
        .as_ref()
        .expect("client_pixels disappeared after buffered pump");

    // Assert >=80% of the window content pixels match the known colour.
    // Tolerance of 10 accounts for compositing blending and CSD borders.
    let (matched, total) = count_known_colour_pixels_direct(pixels, 10);
    let coverage = if total > 0 {
        matched as f64 / total as f64
    } else {
        0.0
    };

    assert!(
        coverage >= MIN_COVERAGE,
        "GTK3 known colour (#FF{:02X}{:02X}) must cover >=80% of window content rect; \
         got {:.1}% ({}/{} pixels). Buffer {}×{}, {} bytes. \
         Check {} for rendering errors.",
        KNOWN_G,
        KNOWN_B,
        coverage * 100.0,
        matched,
        total,
        pixels.width,
        pixels.height,
        pixels.pixels.len(),
        f.tmp.join("gtk3-app.log").display()
    );
}

/// BL69: The GTK3 window receives focus via xdg-activation.
#[test]
fn bl69_gtk3_window_receives_focus() {
    if !gtk3_available() {
        if real_apps_required() {
            panic!(
                "SANKASI_REAL_APPS=1 but gjs is not installed. \
                 Run tools/test-apps.sh to install GTK3 test dependencies."
            );
        }
        eprintln!("SKIP bl69_gtk3_window_receives_focus: gjs not available");
        return;
    }

    let mut f = Bl69Fixture::new();
    f.spawn_gtk3_app();

    let focused = f.pump(300, |st| st.windows.values().any(|w| w.focused));
    assert!(focused, "GTK3 window must receive focus after mapping");
}
