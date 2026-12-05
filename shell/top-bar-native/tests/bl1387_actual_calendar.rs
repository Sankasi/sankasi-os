//! BL1387: real calendar day selection and month-navigation input.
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
const BACK: ShellSurfaceId = ShellSurfaceId(1387000);
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.0 {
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
    fn new(dark: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            [
                "XDG_RUNTIME_DIR",
                "HOME",
                "XDG_CONFIG_HOME",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(
            root.path().join(".config/sankasi/desktop.json"),
            serde_json::json!({
                "theme_mode": if dark { "dark" } else { "light" }, "theme": {"reduce_motion": true}
            })
            .to_string(),
        )
        .unwrap();
        let cfg = OutputConfig {
            name: "BL1361-1".into(),
            physical_size: (W, H),
            scale: 1.0,
            ..Default::default()
        };
        let mut state = CompositorState::new(cfg.clone());
        state.display_modes.reduced_motion = true;
        state.windows_dark = dark;
        state.active_theme.variant = if dark { "dark" } else { "light" }.into();
        state.cursor_position = (10.0, 710.0);
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut state,
            BACK,
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: W,
                height: H,
            },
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
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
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
            std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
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
                "native surface/tree never arrived: {}",
                std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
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
                                // BL2141: the item is named by what the host says now (Ethernet, no adapter), not by a stand-in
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
        self.socket.send_pointer_to_layer(bar, (0, 0), x, y, None);
        for pressed in [true, false] {
            self.socket
                .send_pointer_to_layer(bar, (0, 0), x, y, Some((0x110, pressed)));
        }
    }
}

fn snapshot(live: &Live, id: ShellSurfaceId) -> ClientBufferPixels {
    live.state.shell_surfaces[&id]
        .client_pixels
        .as_ref()
        .unwrap()
        .clone()
}
fn popup_click(live: &mut Live, id: ShellSurfaceId, x: f64, y: f64) {
    let rect = live.state.shell_surfaces[&id].geometry;
    for button in [None, Some((0x110, true)), Some((0x110, false))] {
        live.socket.send_pointer_to_layer(
            id,
            (rect.x, rect.y),
            rect.x as f64 + x,
            rect.y as f64 + y,
            button,
        );
    }
    let end = Instant::now() + Duration::from_millis(400);
    while Instant::now() < end {
        live.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn bl1387_real_day_click_paints_a_28px_cell_and_navigation_restores_selection() {
    use chrono::Datelike;
    for dark in [true, false] {
        let mut live = Live::new(dark);
        live.wait(|l| {
            l.state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        });
        let bar = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap()
            .id;
        live.click(bar, "Clock ");
        live.wait(|l| l.surface("sankasi-calendar").is_some());
        let end = Instant::now() + Duration::from_millis(400);
        while Instant::now() < end {
            live.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        let id = live.surface("sankasi-calendar").unwrap();
        let today = chrono::Local::now().date_naive();
        let first = chrono::NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
        let day = if today.day() == 1 { 2 } else { 1 };
        let index = first.weekday().num_days_from_sunday() + day - 1;
        // Input coordinates intentionally independent of production layout helpers.
        let x = 62.0 + (index % 7) as f64 * 28.0;
        let y = 74.0 + (index / 7) as f64 * 28.0;
        let before = snapshot(&live, id);
        popup_click(&mut live, id, x + 14.0, y + 14.0);
        let selected = snapshot(&live, id);
        let frame = capture_screenshot(&live.state).unwrap();
        let rect = live.state.shell_surfaces[&id].geometry;
        let mut crop = Vec::new();
        for row in rect.y as u32..rect.y as u32 + rect.height {
            let at = ((row * W + rect.x as u32) * 4) as usize;
            crop.extend_from_slice(&frame[at..at + rect.width as usize * 4]);
        }
        let dir = std::env::temp_dir().join("sankasi-bl1387");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join(format!("calendar-dark-{dark}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, rect.width, rect.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&crop)
            .unwrap();
        let mut changed = Vec::new();
        for py in 74..242 {
            for px in 0..320 {
                let at = (py * 320 + px) * 4;
                if before.pixels[at..at + 4] != selected.pixels[at..at + 4] {
                    changed.push((px, py));
                }
            }
        }
        assert!(!changed.is_empty(), "real pointer click must select a day");
        assert_eq!(
            (
                *changed.iter().map(|p| &p.0).min().unwrap(),
                *changed.iter().map(|p| &p.1).min().unwrap()
            ),
            (x as usize, y as usize)
        );
        assert_eq!(
            (
                changed.iter().map(|p| p.0).max().unwrap() + 1 - x as usize,
                changed.iter().map(|p| p.1).max().unwrap() + 1 - y as usize
            ),
            (28, 28),
            "actual changed pixel bounds"
        );
        popup_click(&mut live, id, 290.0, 30.0); // next-month arrow
        let next = snapshot(&live, id);
        assert_ne!(
            &next.pixels[20 * 320 * 4..44 * 320 * 4],
            &selected.pixels[20 * 320 * 4..44 * 320 * 4],
            "month/year header changes on navigation"
        );
        popup_click(&mut live, id, 30.0, 30.0); // previous-month arrow
        let restored = snapshot(&live, id);
        for py in y as usize..y as usize + 28 {
            let at = (py * 320 + x as usize) * 4;
            assert_eq!(
                &restored.pixels[at..at + 28 * 4],
                &selected.pixels[at..at + 28 * 4],
                "selection survives month navigation"
            );
        }
    }
}
