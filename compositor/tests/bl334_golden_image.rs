//! BL334: Headless golden-image tests for the top bar, each popover, and the
//! lock screen. Each test captures a compositor frame in a known state,
//! compares it pixel-by-pixel against a stored reference PNG (with per-channel
//! tolerance), and fails if too many pixels differ. Reference images are
//! updated ONLY by running with BL334_UPDATE_GOLDEN=1 — never automatically.
//!
//! Targets:
//!   - top_bar_default:      top bar rendered on an empty desktop
//!   - popover_wifi:         Wi-Fi popover open
//!   - popover_volume:       Volume popover open
//!   - popover_power:        Power popover open
//!   - popover_bell:         Notifications/bell popover open
//!   - popover_clock:        Clock/calendar popover open
//!   - lock_screen_default:  lock screen with default prompt
//!   - lock_screen_error:    lock screen with wrong-password error
//!
//! Tolerance: each channel may differ by up to TOLERANCE (default 8) to
//! account for font rendering and compositing rounding. A pixel is "bad"
//! only when any channel exceeds this. The test fails when bad pixels
//! exceed MAX_BAD_FRACTION of the compared region.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};

const W: u32 = 1920;
const H: u32 = 1080;

/// Per-channel tolerance for pixel comparison.
const TOLERANCE: u8 = 8;

/// Maximum fraction of pixels allowed to exceed tolerance before FAIL.
const MAX_BAD_FRACTION: f64 = 0.05;

/// Directory where golden reference PNGs live (relative to crate root).
fn golden_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

fn out() -> OutputConfig {
    OutputConfig {
        name: "BL334-GOLDEN".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

/// Whether we are updating golden images instead of comparing.
fn update_mode() -> bool {
    std::env::var("BL334_UPDATE_GOLDEN")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Save a frame as a golden reference PNG.
fn save_golden(name: &str, frame: &[u8]) {
    let dir = golden_dir();
    std::fs::create_dir_all(&dir).expect("create golden dir");
    let path = dir.join(format!("{}.png", name));
    image::save_buffer(&path, frame, W, H, image::ColorType::Rgba8)
        .expect(&format!("save golden {}", name));
    eprintln!("UPDATED golden: {:?}", path);
}

/// Load a golden reference PNG and return RGBA bytes.
fn load_golden(name: &str) -> Option<Vec<u8>> {
    let path = golden_dir().join(format!("{}.png", name));
    if !path.exists() {
        return None;
    }
    let img = image::open(&path).ok()?;
    let rgba = img.to_rgba8();
    Some(rgba.into_raw())
}

/// Compare two RGBA frames pixel-by-pixel with per-channel tolerance.
/// Returns (bad_pixel_count, total_pixels).
fn compare_frames(actual: &[u8], expected: &[u8]) -> (usize, usize) {
    let len = actual.len().min(expected.len());
    let pixels = len / 4;
    let mut bad = 0usize;
    for i in 0..pixels {
        let idx = i * 4;
        let dr = (actual[idx] as i16 - expected[idx] as i16).unsigned_abs();
        let dg = (actual[idx + 1] as i16 - expected[idx + 1] as i16).unsigned_abs();
        let db = (actual[idx + 2] as i16 - expected[idx + 2] as i16).unsigned_abs();
        let da = (actual[idx + 3] as i16 - expected[idx + 3] as i16).unsigned_abs();
        if dr > TOLERANCE as u16 || dg > TOLERANCE as u16 || db > TOLERANCE as u16 || da > TOLERANCE as u16 {
            bad += 1;
        }
    }
    (bad, pixels)
}

/// Assert that a frame matches its golden reference, or update if in update mode.
fn assert_golden(name: &str, frame: &[u8]) {
    if update_mode() {
        save_golden(name, frame);
        return;
    }

    match load_golden(name) {
        Some(expected) => {
            let (bad, total) = compare_frames(frame, &expected);
            let frac = if total > 0 { bad as f64 / total as f64 } else { 0.0 };
            assert!(
                frac <= MAX_BAD_FRACTION,
                "{}: {} / {} pixels ({:.2}%) exceed tolerance {} (max {:.2}%). \
                 Run with BL334_UPDATE_GOLDEN=1 to update the reference.",
                name, bad, total, frac * 100.0, TOLERANCE, MAX_BAD_FRACTION * 100.0
            );
        }
        None => {
            // No golden exists yet: save it and warn. In CI this should fail
            // so the developer explicitly creates the baseline.
            save_golden(name, frame);
            panic!(
                "{}: no golden reference found — created one at {:?}. \
                 Review it, then re-run without BL334_UPDATE_GOLDEN to verify.",
                name,
                golden_dir().join(format!("{}.png", name))
            );
        }
    }
}

// ─── Lock screen golden tests ─────────────────────────────────────

#[test]
fn bl334_lock_screen_default_golden() {
    let mut st = CompositorState::new(out());
    st.active_user = "robin".to_string();
    st.session_lock_state = SessionLockState::Locked;

    let frame = shell::lock_frame(&st, W, H, 1);
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
    assert_golden("lock_screen_default", &frame);
}

#[test]
fn bl334_lock_screen_error_golden() {
    let mut st = CompositorState::new(out());
    st.active_user = "robin".to_string();
    st.session_lock_state = SessionLockState::Locked;
    st.lock_prompt.set_message("Wrong password");

    let frame = shell::lock_frame(&st, W, H, 1);
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
    assert_golden("lock_screen_error", &frame);
}

// ─── Top bar golden test ──────────────────────────────────────────
// The top bar is drawn by the compositor's own draw_top_bars path.
// We capture a full screenshot of an empty desktop (no windows, no
// popups) which shows only the wallpaper + top bar.

#[test]
fn bl334_top_bar_default_golden() {
    let st = CompositorState::new(out());
    let frame = shell::capture_screenshot(&st).expect("capture_screenshot must succeed");
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
    assert_golden("top_bar_default", &frame);
}

// ─── Popover golden tests ─────────────────────────────────────────
// Popovers require spawning the real sankasi-top-bar binary and
// clicking bar elements. These tests reuse the tb_popup_render
// fixture pattern but capture full frames for golden comparison.
// They are gated on SANKASI_REAL_APPS=1 since they need the binary.

fn real_apps_required() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn native_top_bar_bin() -> Option<std::path::PathBuf> {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| repo.join("target"));
    let bin = target_dir.join("debug").join("sankasi-top-bar");
    if bin.exists() { Some(bin) } else { None }
}

/// Popover click targets on the top bar (logical pixels, 1920 wide).
/// Measured from the right cluster layout in check-tb7-*.sh scripts.
mod bar_positions {
    pub const WIFI_X: f64 = 1706.0;
    pub const VOLUME_X: f64 = 1740.0;
    pub const POWER_X: f64 = 1774.0;
    pub const BELL_X: f64 = 1810.0;
    pub const CLOCK_X: f64 = 960.0;
    pub const BAR_Y: f64 = 14.0;
}

struct PopoverFixture {
    sock: sankasi_compositor::wayland_socket::WaylandSocket,
    state: CompositorState,
    _bar: Option<std::process::Child>,
    tmp: std::path::PathBuf,
}

impl PopoverFixture {
    fn new(tag: &str) -> Self {
        let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("bl334-golden-{}", tag));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let rt = tmp.join("rt");
        std::fs::create_dir_all(&rt).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &rt);
        let sock_name = format!("wayland-bl334-{}", tag);
        std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

        let o = out();
        let state = CompositorState::new(o.clone());
        let mut sock = sankasi_compositor::wayland_socket::WaylandSocket::bind_with_output(&o).unwrap();
        sock.shell_filter_off_for_tests();

        Self { sock, state, _bar: None, tmp }
    }

    fn spawn_bar(&mut self, bin: &std::path::Path) {
        let display = self.sock.socket_path()
            .file_name().unwrap().to_string_lossy().to_string();
        let child = std::process::Command::new(bin)
            .env("WAYLAND_DISPLAY", &display)
            .env("XDG_RUNTIME_DIR", self.tmp.join("rt"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn sankasi-top-bar");
        self._bar = Some(child);
    }

    fn pump(&mut self, secs: u64, mut done: impl FnMut(&CompositorState) -> bool) -> bool {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            self.sock.send_frame_callbacks(
                Some(sankasi_compositor::backend::Presented::now(0)), &[],
            );
            if done(&self.state) { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn wait_for_bar(&mut self) -> bool {
        use sankasi_compositor::state::ShellKind;
        self.pump(5, |st| {
            st.shell_surfaces.values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_drawn && s.geometry.width > 0)
        })
    }

    fn click_bar(&mut self, x: f64, y: f64) {
        use sankasi_compositor::state::ShellKind;
        let id = self.state.shell_surfaces.iter()
            .find(|(_, s)| s.kind == ShellKind::TopBar && s.client_drawn)
            .map(|(id, _)| *id)
            .expect("top bar surface exists");
        let g = self.state.shell_surfaces[&id].geometry;
        let px = g.x as f64 + x;
        let py = g.y as f64 + y;
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, None);
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, true)));
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, false)));
    }

    fn wait_for_popup(&mut self, ns: &str) -> bool {
        use sankasi_compositor::state::ShellKind;
        self.pump(5, |st| {
            st.shell_surfaces.values()
                .any(|s| s.kind == ShellKind::ControlCentre && s.namespace == ns && s.geometry.height > 0)
        })
    }

    fn capture(&self) -> Vec<u8> {
        shell::capture_screenshot(&self.state).expect("capture_screenshot")
    }
}

impl Drop for PopoverFixture {
    fn drop(&mut self) {
        if let Some(ref mut child) = self._bar {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

macro_rules! popover_golden_test {
    ($name:ident, $golden:expr, $ns:expr, $click_x:expr) => {
        #[test]
        fn $name() {
            if !real_apps_required() {
                eprintln!("SKIP {}: SANKASI_REAL_APPS not set", stringify!($name));
                return;
            }
            let bin = match native_top_bar_bin() {
                Some(b) => b,
                None => {
                    eprintln!("SKIP {}: sankasi-top-bar binary not built", stringify!($name));
                    return;
                }
            };

            let mut f = PopoverFixture::new(stringify!($name));
            f.spawn_bar(&bin);
            assert!(f.wait_for_bar(), "{}: top bar must appear", stringify!($name));

            f.click_bar($click_x, bar_positions::BAR_Y);
            assert!(f.wait_for_popup($ns), "{}: popup '{}' must appear", stringify!($name), $ns);

            let frame = f.capture();
            assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);
            assert_golden($golden, &frame);
        }
    };
}

popover_golden_test!(bl334_popover_wifi_golden, "popover_wifi", "wifi", bar_positions::WIFI_X);
popover_golden_test!(bl334_popover_volume_golden, "popover_volume", "volume", bar_positions::VOLUME_X);
popover_golden_test!(bl334_popover_power_golden, "popover_power", "power", bar_positions::POWER_X);
popover_golden_test!(bl334_popover_bell_golden, "popover_bell", "bell", bar_positions::BELL_X);
popover_golden_test!(bl334_popover_clock_golden, "popover_clock", "clock", bar_positions::CLOCK_X);
