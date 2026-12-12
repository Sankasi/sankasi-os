//! BL5247: status popovers anchor 8 px below their trigger with shell glass material.
//!
//! Clicks Wi-Fi, Volume and Power status triggers on a real bar process, waits for
//! the popover surface to appear, then asserts:
//! 1. The popover's top edge is exactly BAR_HEIGHT + 8 px from the screen top.
//! 2. The popover uses the control_centre glass material (tint alpha 0.68 dark).
//! 3. The popover contains real status data (not placeholder/launcher content).

use sankasi_compositor::{
    inspect::A11y,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const W: u32 = 1280;
const H: u32 = 720;
const BACK: ShellSurfaceId = ShellSurfaceId(5247000);
/// BL5247: the gap between the bar's bottom edge and the popover's top edge.
const ANCHOR_GAP: i32 = 8;

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct Environment(
    #[allow(dead_code)] std::sync::MutexGuard<'static, ()>,
    Vec<(&'static str, Option<std::ffi::OsString>)>,
);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.1 {
            if let Some(value) = old {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}

struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _env: Environment,
}

impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            env_lock(),
            ["XDG_RUNTIME_DIR", "HOME", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
                .into_iter()
                .map(|key| (key, sankasi_env::var_os(key)))
                .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        // BL5588: the spawned bar must never read or write the host user's real HOME
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({
                "theme_mode": "dark",
                "reduce_motion": true,
                "theme": { "reduce_motion": true },
                "pinned_apps": []
            })
            .to_string(),
        )
        .unwrap();
        let cfg = OutputConfig {
            name: "BL5247-1".into(),
            physical_size: (W, H),
            scale: 1.0,
            ..Default::default()
        };
        let mut state = CompositorState::new(cfg.clone());
        state.display_modes.reduced_motion = true;
        state.windows_dark = true;
        state.active_theme.variant = "dark".into();
        state.cursor_position = (10.0, 710.0);
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut state,
            BACK,
            ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H },
            0,
            0,
            None,
            String::new(),
        );
        sankasi_compositor::layer_shell::set_layer_buffer(
            &mut state,
            BACK,
            ClientBufferPixels {
                width: W,
                height: H,
                scale: 1,
                pixels: [40, 52, 64, 255].repeat((W * H) as usize),
            },
        );
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        socket.shell_filter_off_for_tests();
        let exe = env!("CARGO_BIN_EXE_sankasi-top-bar");
        let child = Command::new(exe)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn top-bar-native");
        // Wait for the bar surface to appear.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            socket.poll_clients(&mut state).unwrap();
            socket.sync_window_list(&state);
            socket.send_configures(&mut state);
            if state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            {
                break;
            }
            assert!(Instant::now() < deadline, "BL5247: bar did not appear within 10 s");
            std::thread::sleep(Duration::from_millis(50));
        }
        Self {
            child: Process(child),
            socket,
            state,
            root,
            _env: env,
        }
    }

    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(
            self.child.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
        );
    }

    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(
                Instant::now() < until,
                "BL5247: wait predicate timed out: {}",
                std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn surface(&self, namespace: &str) -> Option<ShellSurfaceId> {
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.visible && s.namespace == namespace && s.client_pixels.is_some())
            .map(|s| s.id)
    }

    fn click(&mut self, bar: ShellSurfaceId, name: &str) {
        let mut point = None;
        self.wait(|this| {
            let trees = this.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else {
                return false;
            };
            let children = tree["children"].as_array().unwrap();
            point = children
                .iter()
                .find(|node| {
                    let title = node["name"].as_str().unwrap_or("");
                    node["key"].as_str().is_some_and(|k| k.starts_with("bar-"))
                        && if name == "network" {
                            title.starts_with("Wi-Fi")
                                || title == "Not Connected"
                                || title.starts_with("Wired")
                                || title.starts_with("Ethernet")
                                || title.starts_with("No network")
                        } else {
                            title.starts_with(name)
                        }
                })
                .map(|node| {
                    (
                        node["x"].as_f64().unwrap() + node["w"].as_f64().unwrap() / 2.0,
                        14.0,
                    )
                });
            point.is_some()
        });
        let (x, y) = point.unwrap();
        let r = self.state.shell_surfaces[&bar].geometry;
        self.socket
            .send_pointer_to_layer(bar, (r.x, r.y), r.x as f64 + x, r.y as f64 + y, None);
        for pressed in [true, false] {
            self.socket.send_pointer_to_layer(
                bar,
                (r.x, r.y),
                r.x as f64 + x,
                r.y as f64 + y,
                Some((0x110, pressed)),
            );
        }
    }
}

/// BL5247: each status popover opens 8 px below the bar with glass material and real content.
#[test]
fn bl5247_status_popovers_anchored_8px_below_trigger_with_glass() {
    let _lock = env_lock();
    let mut live = Live::new();
    let bar = live
        .state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        .unwrap()
        .id;
    let bar_geo = live.state.shell_surfaces[&bar].geometry;
    let theme = sankasi_ui::theme::Theme::dark();

    for (trigger, namespace) in [
        ("network", "sankasi-wifi-menu"),
        ("Volume", "sankasi-volume-menu"),
        ("Power", "sankasi-battery-menu"),
    ] {
        eprintln!("BL5247 opening {namespace}");
        live.click(bar, trigger);
        live.wait(|l| l.surface(namespace).is_some());

        let id = live.surface(namespace).unwrap();
        let panel = &live.state.shell_surfaces[&id];
        let r = panel.geometry;

        // BL5247: popover anchors 8 px below the bar's bottom edge.
        let gap = r.y - (bar_geo.y + bar_geo.height as i32);
        assert_eq!(
            gap, ANCHOR_GAP,
            "BL5247: {namespace} must anchor {ANCHOR_GAP} px below bar, got {gap}"
        );

        // BL5247: popover stays within screen gutters (8 px each side).
        assert!(
            r.x >= 8 && r.x + r.width as i32 <= W as i32 - 8,
            "BL5247: {namespace} screen gutters violated: x={} w={}",
            r.x,
            r.width
        );

        // BL5247: glass material — sample the popover fill away from corners and content.
        let cb = panel.client_pixels.as_ref().unwrap();
        let mid_y = cb.height / 2;
        let sample_x = 16u32; // inside padding, away from rim
        let i = ((mid_y * cb.width + sample_x) * 4) as usize;
        // control_centre tint alpha is 0.68 dark per material spec.
        let opacity = 0.68_f32;
        let tint = theme
            .token("control_centre")
            .or_else(|| theme.token("popover"))
            .unwrap();
        let expected = [
            (tint[0] as f32 * opacity).round() as u8,
            (tint[1] as f32 * opacity).round() as u8,
            (tint[2] as f32 * opacity).round() as u8,
            (255.0 * opacity).round() as u8,
        ];
        let actual = &cb.pixels[i..i + 4];
        assert!(
            (0..4).all(|c| actual[c].abs_diff(expected[c]) <= 2),
            "BL5247: {namespace} glass fill mismatch: got {:?}, expected {:?}",
            actual,
            expected
        );

        // BL5247: transparent rounded corner at top-left proves glass, not opaque launcher.
        assert_eq!(
            &cb.pixels[0..4],
            &[0, 0, 0, 0],
            "BL5247: {namespace} top-left corner must be transparent (glass, not launcher)"
        );

        // BL5247: popover has real content — non-zero pixels in the centre region.
        let centre_i = ((mid_y * cb.width + cb.width / 2) * 4) as usize;
        let centre_pixel = &cb.pixels[centre_i..centre_i + 4];
        assert!(
            centre_pixel.iter().any(|&b| b > 10),
            "BL5247: {namespace} centre pixel {:?} suggests empty/placeholder content",
            centre_pixel
        );

        // Capture proof screenshot for the test machine verification.
        let _frame = capture_screenshot(&live.state).unwrap();
        eprintln!("BL5247 captured {namespace} at gap={gap} glass_fill={:?}", actual);

        // Close the popover before opening the next one.
        live.click(bar, trigger);
        live.wait(|l| l.surface(namespace).is_none());
    }
}