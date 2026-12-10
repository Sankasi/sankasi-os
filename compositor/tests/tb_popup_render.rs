//! TB popup render tests: real-binary tests that open each top-bar popup
//! type, capture a compositor screenshot, and assert the popup region
//! contains visible (non-background) content.
//!
//! Each test spawns the real sankasi-top-bar binary against a headless
//! 1920×1080 compositor, clicks the corresponding bar element to open
//! the popup, waits for the popup layer-shell surface to appear and draw,
//! then calls `capture_screenshot` to get the full output frame. The
//! popup's bounding box is computed from its geometry in the compositor
//! state, and the test asserts that at least some pixels within that
//! region differ from the background colour.
//!
//! These are regression tests for the popup rendering pipeline: if a
//! popup kind is added but its draw arm is missing or broken, the
//! screenshot will show only the background in that region and the
//! test will fail.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn native_top_bar_bin() -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args([
            "build", "-j", "8", "--quiet",
            "-p", "sankasi-top-bar-native",
            "--bin", "sankasi-top-bar",
        ])
        .current_dir(repo())
        .status()
        .expect("cargo build sankasi-top-bar-native");
    assert!(st.success(), "cargo build sankasi-top-bar-native");
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| repo().join("target"));
    target_dir.join("debug").join("sankasi-top-bar")
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Fixture {
    sock: WaylandSocket,
    state: CompositorState,
    _bar: Kill,
    tmp: PathBuf,
}

impl Fixture {
    fn pump(&mut self, secs: u64, mut done: impl FnMut(&CompositorState) -> bool) -> bool {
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

    fn top_bar_id(&self) -> Option<ShellSurfaceId> {
        self.state.shell_surfaces.iter()
            .find(|(_, s)| s.kind == ShellKind::TopBar && s.client_drawn)
            .map(|(id, _)| *id)
    }

    /// Click at logical (x, y) on the top bar surface.
    fn click_bar(&mut self, x: f64, y: f64) {
        let id = self.top_bar_id().expect("top bar surface exists");
        let g = self.state.shell_surfaces[&id].geometry;
        let px = g.x as f64 + x;
        let py = g.y as f64 + y;
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, None);
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, true)));
        self.sock.send_pointer_to_layer(id, (g.x, g.y), px, py, Some((0x110, false)));
    }

    /// Find the first ControlCentre surface with the given namespace.
    fn find_popup(&self, ns: &str) -> Option<&sankasi_compositor::state::ShellSurfaceState> {
        self.state.shell_surfaces.values().find(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == ns
        })
    }

    /// Capture a screenshot and check that the popup region has visible content.
    /// Returns true if at least `min_non_bg` pixels in the popup bbox differ
    /// from the background colour.
    fn popup_has_visible_content(&self, ns: &str, min_non_bg: usize) -> bool {
        let popup = match self.find_popup(ns) {
            Some(p) => p,
            None => return false,
        };
        let geo = popup.geometry;
        let frame = match shell::capture_screenshot(&self.state) {
            Ok(f) => f,
            Err(_) => return false,
        };
        let (fw, fh) = self.state.output.physical_size;
        let scale = fw as f32 / self.state.output.logical_size().0.max(1) as f32;

        // Popup bounding box in physical pixels
        let x0 = (geo.x as f32 * scale) as usize;
        let y0 = (geo.y as f32 * scale) as usize;
        let pw = (geo.width as f32 * scale) as usize;
        let ph = (geo.height as f32 * scale) as usize;

        // Sample the background colour from a corner pixel outside the popup
        let bg = if frame.len() >= 4 {
            [frame[0], frame[1], frame[2]]
        } else {
            [0, 0, 0]
        };

        let mut non_bg = 0usize;
        for row in y0..(y0 + ph).min(fh as usize) {
            for col in x0..(x0 + pw).min(fw as usize) {
                let idx = (row * fw as usize + col) * 4;
                if idx + 2 < frame.len() {
                    let px = [frame[idx], frame[idx + 1], frame[idx + 2]];
                    if px != bg {
                        non_bg += 1;
                    }
                }
            }
        }
        non_bg >= min_non_bg
    }
}

fn setup(tag: &str) -> Fixture {
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tb-render-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let sock_name = format!("wayland-tb-render-{}", tag);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let display = sock.socket_path().file_name().unwrap().to_string_lossy().to_string();

    let sock_path = sock.socket_path().to_path_buf();
    assert!(sock_path.exists(), "compositor socket must exist before spawning bar");

    let bin = native_top_bar_bin();
    let bar = Command::new(&bin)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("RUST_LOG", "sankasi_top_bar_native=debug")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("top-bar.log")).unwrap())
        .spawn().expect("spawn sankasi-top-bar");

    let mut f = Fixture { sock, state, _bar: Kill(bar), tmp };

    assert!(
        f.pump(30, |st| st.shell_surfaces.values()
            .any(|s| s.kind == ShellKind::TopBar && s.client_drawn && s.geometry.width > 0)),
        "native top bar appeared on the desktop"
    );
    f.pump(2, |_| false);
    f
}

// ── Per-popup render tests ──────────────────────────────────────────────

/// Bar layout constants matching bar.rs compute():
/// edge_pad=8, gap=4, btn_w=28, BAR_HEIGHT=28.
/// Right cluster from right edge: ShowDesktop(28), gap(4), DateTime(~100), gap(4),
/// User(28), gap(4), Power(28), gap(4), Volume(28), gap(4), Wifi(28), gap(4), Notifications(28).
/// Left cluster: AppGrid(28), gap(4), AppMenu(28) (the C hub button was removed from the bar, 26 Nov).

#[test]
fn launcher_renders_visible_content() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("launcher");

    // AppGrid is the leftmost element now (x=8), centred at (22, 14)
    f.click_bar(22.0, 14.0);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == "sankasi-launcher"
        })),
        "launcher popup must appear"
    );
    f.pump(2, |_| false);

    assert!(
        f.popup_has_visible_content("sankasi-launcher", 100),
        "launcher must render visible content (≥100 non-background pixels)"
    );
}

#[test]
fn wifi_menu_renders_visible_content() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("wifi");

    // Wi-Fi is in right cluster. From right: SD(28)+gap(4)+DT(~100)+gap(4)+User(28)+gap(4)+Power(28)+gap(4)+Vol(28)+gap(4)+Wifi(28).
    // Wifi x ≈ 1920 - 8 - 28 - 4 - 100 - 4 - 28 - 4 - 28 - 4 - 28 = ~1684. Centre ≈ 1698.
    f.click_bar(1698.0, 14.0);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == "sankasi-wifi-menu"
        })),
        "wifi menu popup must appear"
    );
    f.pump(2, |_| false);

    assert!(
        f.popup_has_visible_content("sankasi-wifi-menu", 100),
        "wifi menu must render visible content (≥100 non-background pixels)"
    );
}

#[test]
fn volume_menu_renders_visible_content() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("volume");

    // Volume is left of Wi-Fi. Centre ≈ 1698 - 28 - 4 = 1666.
    f.click_bar(1666.0, 14.0);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == "sankasi-volume-menu"
        })),
        "volume menu popup must appear"
    );
    f.pump(2, |_| false);

    assert!(
        f.popup_has_visible_content("sankasi-volume-menu", 50),
        "volume menu must render visible content (≥50 non-background pixels)"
    );
}

#[test]
fn notifications_renders_visible_content() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("notif");

    // Notifications is leftmost in right cluster. From right: SD+gap+DT+gap+User+gap+Power+gap+Vol+gap+Wifi+gap+Notif(28).
    // Notif centre ≈ 1666 - 28 - 4 - 28 - 4 = 1602.
    f.click_bar(1602.0, 14.0);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == "sankasi-notifications"
        })),
        "notifications popup must appear"
    );
    f.pump(2, |_| false);

    assert!(
        f.popup_has_visible_content("sankasi-notifications", 50),
        "notifications must render visible content (≥50 non-background pixels)"
    );
}

#[test]
fn control_centre_renders_visible_content() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("cc");

    // User/Power buttons trigger ControlCentre. User centre ≈ 1602 - 28 - 4 - 28 = 1542.
    f.click_bar(1542.0, 14.0);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == "sankasi-control-centre"
        })),
        "control centre popup must appear"
    );
    f.pump(2, |_| false);

    assert!(
        f.popup_has_visible_content("sankasi-control-centre", 100),
        "control centre must render visible content (≥100 non-background pixels)"
    );
}

#[test]
fn calendar_renders_visible_content() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = setup("cal");

    // DateTime is between ShowDesktop and User. Approximate centre ≈ 1830.
    f.click_bar(1830.0, 14.0);
    assert!(
        f.pump(5, |st| st.shell_surfaces.values().any(|s| {
            s.kind == ShellKind::ControlCentre && s.namespace == "sankasi-calendar"
        })),
        "calendar popup must appear"
    );
    f.pump(2, |_| false);

    assert!(
        f.popup_has_visible_content("sankasi-calendar", 100),
        "calendar must render visible content (≥100 non-background pixels)"
    );
}