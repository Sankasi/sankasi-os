//! BL1361: actual bar process, Wayland clicks, committed popup pixels and measured insets.
use sankasi_compositor::{
    inspect::A11y,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    collections::HashMap,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
const W: u32 = 1280;
const H: u32 = 720;
const BACK: ShellSurfaceId = ShellSurfaceId(1361000);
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
    fn new(dark: bool) -> Self { Self::scaled(dark, 1.0, false) }
    fn scaled(dark: bool, scale: f64, network_fixture: bool) -> Self {
        Self::configured(dark, scale, network_fixture, true)
    }
    fn configured(dark: bool, scale: f64, network_fixture: bool, reduced: bool) -> Self {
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
                "theme_mode": if dark { "dark" } else { "light" }, "reduce_motion": reduced, "theme": {"reduce_motion": reduced}
            })
            .to_string(),
        )
        .unwrap();
        let cfg = OutputConfig {
            name: "BL1361-1".into(),
            physical_size: ((W as f64 * scale).round() as u32, (H as f64 * scale).round() as u32),
            scale,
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
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        if network_fixture {
            let nmcli = bin.join("nmcli");
            std::fs::write(&nmcli, r#"#!/bin/sh
case "$*" in
  *SSID,SIGNAL,SECURITY,IN-USE*) echo 'BL1361Fixture:75:WPA2:*';;
  *NAME,TYPE,DEVICE*) echo 'BL1361Fixture:802-11-wireless:wlan0';;
  *'TYPE dev'*) echo wifi;;
  *WIFI*) echo enabled;;
  *STATE*) echo 'connected (global)';;
esac
"#).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&nmcli, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let child_path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("SANKASI_NOTIFICATIONS_SOCKET", runtime.join("sankasi-notifications.sock"))
            .env("PATH", child_path)
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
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

fn measure_popup(pixels: &ClientBufferPixels, label: &str) {
    // BL1243 (later, explicit): the volume popover is the compact 200 px container; every other status menu is 320 px
    let want = if label.contains("volume") { 232 } else { 320 }; // BL1709: 200 px track in a 232 px popover
    assert_eq!(
        pixels.width / pixels.scale as u32,
        want,
        "{label}: actual popup width"
    );
    let w = pixels.width as usize;
    let h = pixels.height as usize;
    let mut counts = HashMap::<[u8; 4], usize>::new();
    for p in pixels.pixels.chunks_exact(4) {
        *counts.entry(p.try_into().unwrap()).or_default() += 1;
    }
    let body = counts.into_iter().max_by_key(|(_, n)| *n).unwrap().0;
    let pixel = |x: usize, y: usize| -> [u8; 4] {
        pixels.pixels[(y * w + x) * 4..(y * w + x) * 4 + 4]
            .try_into()
            .unwrap()
    };
    let mut lines = 0;
    for y in 16..h - 16 {
        let color = pixel(w / 2, y);
        if color == body || pixel(w / 2, y - 1) == color || pixel(w / 2, y + 1) == color {
            continue;
        }
        let mut left = w / 2;
        let mut right = w / 2 + 1;
        while left > 0 && pixel(left - 1, y) == color {
            left -= 1;
        }
        while right < w && pixel(right, y) == color {
            right += 1;
        }
        if right - left < w - 40 || left <= 2 {
            continue;
        }
        assert_eq!(
            (left, w - right),
            (16, 16),
            "{label}: rendered separator insets at y={y}"
        );
        for dy in 1..=5 {
            assert_eq!(
                pixel(w / 2, y - dy),
                body,
                "{label}: upper section-gap band at y={y}"
            );
            assert_eq!(
                pixel(w / 2, y + dy),
                body,
                "{label}: lower section-gap band at y={y}"
            );
        }
        lines += 1;
    }
    // BL1243: the compact volume popover is one section (title, slider, readout) and paints no divider
    assert!(
        lines > 0 || label.contains("volume"),
        "{label}: actual menu must paint a section divider"
    );
}

#[test]
fn bl1361_all_six_actual_status_popovers_share_rendered_width_and_insets() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    for dark in [true, false] {
        let mut live = Live::new(dark);
        live.wait(|l| {
            l.state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        });
        let until = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < until {
            live.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        let bar = live
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .unwrap()
            .id;
        for (trigger, namespace) in [
            ("network", "sankasi-wifi-menu"),
            ("Volume", "sankasi-volume-menu"),
            ("Power", "sankasi-battery-menu"),
            ("User", "sankasi-user-menu"),
            ("Notifications", "sankasi-notifications"),
            ("Clock ", "sankasi-calendar"),
        ] {
            live.click(bar, trigger);
            live.wait(|l| l.surface(namespace).is_some());
            let until = Instant::now() + Duration::from_millis(400);
            while Instant::now() < until {
                live.pump();
                std::thread::sleep(Duration::from_millis(5));
            }
            let id = live.surface(namespace).unwrap();
            let cb = live.state.shell_surfaces[&id]
                .client_pixels
                .as_ref()
                .unwrap();
            measure_popup(cb, namespace);
            let frame = capture_screenshot(&live.state).unwrap();
            let rect = live.state.shell_surfaces[&id].geometry;
            let mut crop = Vec::new();
            for row in rect.y as u32..rect.y as u32 + rect.height {
                let at = ((row * W + rect.x as u32) * 4) as usize;
                crop.extend_from_slice(&frame[at..at + rect.width as usize * 4]);
            }
            let dir = std::env::temp_dir().join("sankasi-bl1361");
            std::fs::create_dir_all(&dir).unwrap();
            let file =
                std::fs::File::create(dir.join(format!("{namespace}-dark-{dark}.png"))).unwrap();
            let mut encoder = png::Encoder::new(file, rect.width, rect.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&crop)
                .unwrap();
            if trigger == "Notifications" {
                // Exercise the real Today tab too: measure the empty band between
                // actual card backplates, independently of layout constants.
                for button in [None, Some((0x110, true)), Some((0x110, false))] {
                    live.socket.send_pointer_to_layer(
                        id,
                        (rect.x, rect.y),
                        rect.x as f64 + 232.0,
                        rect.y as f64 + 70.0,
                        button,
                    );
                }
                // Menus defer resizing while hovered. Leave the popup so its
                // normal content-resize path can commit the complete Today page.
                live.socket
                    .send_pointer_to_layer(bar, (0, 0), 10.0, 14.0, None);
                let until = Instant::now() + Duration::from_millis(600);
                while Instant::now() < until {
                    live.pump();
                    std::thread::sleep(Duration::from_millis(5));
                }
                let pixels = live.state.shell_surfaces[&id]
                    .client_pixels
                    .as_ref()
                    .unwrap();
                let w = pixels.width as usize;
                // Sample the real container outside the inset cards. Card fill can
                // be the most frequent colour when populated, so a modal colour
                // would mistake the card interiors for the container background.
                let at = ((pixels.height as usize / 2 * w + 8) * 4) as usize;
                let body: [u8; 4] = pixels.pixels[at..at + 4].try_into().unwrap();
                let mut runs = Vec::new();
                let mut start = None;
                for y in 90..pixels.height as usize {
                    let painted = (32..w - 32)
                        .filter(|x| pixels.pixels[(y * w + x) * 4..(y * w + x) * 4 + 4] != body)
                        .count()
                        > 200;
                    if painted {
                        start.get_or_insert(y);
                    } else if let Some(top) = start.take() {
                        if y - top > 40 {
                            runs.push((top, y));
                        }
                    }
                }
                assert!(
                    runs.len() >= 2,
                    "Today tab must render Date and Monitor cards: {runs:?}"
                );
                for pair in runs.windows(2) {
                    assert_eq!(
                        pair[1].0 - pair[0].1,
                        12,
                        "actual Today card gap in dark={dark}: {runs:?}"
                    );
                }
            }
        }
    }
}

#[path = "bl1361/section_pixels.rs"]
mod section_pixels;

#[path = "bl1258/arrivals.rs"]
mod bl1258_arrivals;

#[path = "bl1242/live.rs"]
mod bl1242_live;

#[path = "bl1283/native.rs"]
mod bl1283;
