//! BL4932: every bar menu's settings link opens Settings on the matching page and closes the menu.
//! A stand-in `sankasi-settings` on PATH records its arguments, so the test sees the real spawn the
//! shipped bar makes when the link is clicked: Network settings (Wi-Fi popover), Sound settings
//! (volume popover), Date & Time settings (calendar popover) and User & Accounts settings (user
//! popover). Every settings link is the last row of its popover, ending PAD above the bottom edge
//! (wifi_layout_with, volume_height, calendar height, user_height_with all end on the link), so the
//! click lands at (w/2, h - PAD - SETTINGS_LINK_H/2) and the dispatch that owns the row is the one
//! the painter drew.
use sankasi_compositor::{
    inspect::A11y,
    state::{ClientBufferPixels, CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
const W: u32 = 1280;
const H: u32 = 720;
const PAD: f32 = 16.0;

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
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            ["XDG_RUNTIME_DIR", "HOME", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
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
            r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true}}"#,
        )
        .unwrap();
        // The stand-in Settings: records its command line, one launch per line, and exits at once.
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let shim = bin.join("sankasi-settings");
        std::fs::write(&shim, "#!/bin/sh\necho \"$@\" >> \"$SANKASI_BL4932_LOG\"\n").unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let child_path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let cfg = OutputConfig {
            name: "BL4932".into(),
            physical_size: (W, H),
            scale: 1.0,
            ..Default::default()
        };
        let state = CompositorState::new(cfg.clone());
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("SANKASI_NOTIFICATIONS_SOCKET", runtime.join("sankasi-notifications.sock"))
            .env("PATH", child_path)
            .env("SANKASI_BL4932_LOG", root.path().join("settings-calls.log"))
            .env("SANKASI_TOPBAR_DEBUG", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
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
        self.socket.sync_window_list(&mut self.state);
        self.socket.send_configures(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(
            self.child.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            self.log()
        );
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(Instant::now() < until, "native result never arrived: {}\ndebug: {}", self.log(), self.debug_log());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn pump_for(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn bar(&mut self) -> ShellSurfaceId {
        self.wait(|l| {
            l.state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        });
        self.pump_for(1200);
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .unwrap()
            .id
    }
    fn surface(&self, namespace: &str) -> Option<ShellSurfaceId> {
        self.state
            .shell_surfaces
            .values()
            .find(|s| s.visible && s.namespace == namespace && s.client_pixels.is_some())
            .map(|s| s.id)
    }
    fn pixels(&self, id: ShellSurfaceId) -> ClientBufferPixels {
        self.state.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap()
            .clone()
    }
    /// The logical size of a popup surface (its buffer divided by its scale).
    fn popup_size(&self, id: ShellSurfaceId) -> (f64, f64) {
        let cb = self.pixels(id);
        let scale = cb.scale.max(1) as f64;
        (cb.width as f64 / scale, cb.height as f64 / scale)
    }
    /// Click a bar button matched by any of the candidate name prefixes (the
    /// network button is named by the live state: Wi-Fi, Wired, Not Connected…;
    /// the clock button by today's weekday).
    fn click_any(&mut self, bar: ShellSurfaceId, names: &[&str]) {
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
                    node["key"].as_str().is_some_and(|k| k.starts_with("bar-"))
                        && names
                            .iter()
                            .any(|n| node["name"].as_str().unwrap_or("".into()).starts_with(n))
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
        self.click_at(bar, x, y);
    }
    fn click_at(&mut self, id: ShellSurfaceId, x: f64, y: f64) {
        self.socket.send_pointer_to_layer(id, (0, 0), x, y, None);
        for pressed in [true, false] {
            self.socket
                .send_pointer_to_layer(id, (0, 0), x, y, Some((0x110, pressed)));
        }
    }
    fn settings_calls(&self) -> String {
        std::fs::read_to_string(self.root.path().join("settings-calls.log")).unwrap_or_default()
    }
    fn debug_log(&self) -> String {
        std::fs::read_to_string(self.root.path().join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default()
    }
    /// One settings link, end to end: open `menu` by its bar button, click the popover's bottom
    /// row (the settings link), then require the shim to have been spawned with `args` and the
    /// menu to have closed.
    fn link_opens_settings(&mut self, button: &[&str], namespace: &str, args: &str) {
        let bar = self.bar();
        self.click_any(bar, button);
        self.wait(|l| l.surface(namespace).is_some());
        self.pump_for(300);
        let popup = self.surface(namespace).unwrap();
        let (pw, ph) = self.popup_size(popup);
        // the settings link is the last row: its centre sits PAD + half a 36 px row above the bottom
        self.click_at(popup, pw / 2.0, ph - PAD as f64 - 18.0);
        let want = format!("{}\n", args);
        self.wait(|l| l.settings_calls().contains(&want));
        self.pump_for(300);
        assert!(
            self.surface(namespace).is_none(),
            "{namespace}: the menu must close after its settings link"
        );
    }
}

#[test]
fn bl4932_network_settings_link_opens_settings_network_and_closes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    live.link_opens_settings(&["Wi-Fi", "Wired", "Not Connected", "Ethernet", "No network"], "sankasi-wifi-menu", "--panel network");
}

#[test]
fn bl4932_sound_settings_link_opens_settings_sound_and_closes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    live.link_opens_settings(&["Volume"], "sankasi-volume-menu", "--panel sound");
}

#[test]
fn bl4932_date_time_settings_link_opens_settings_date_time_and_closes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    // the clock button's a11y name starts with "Clock " (bl1387), not the date text
    live.link_opens_settings(&["Clock"], "sankasi-calendar", "--panel date-time");
}

#[test]
fn bl4932_user_accounts_settings_link_opens_settings_users_and_closes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    live.link_opens_settings(&["User"], "sankasi-user-menu", "--panel users");
}

/// BL4932 (part 2): the LEFT side of the top bar is never empty. With no
/// windows, no pins and no tray items the left cluster must still expose the
/// launcher (Apps) and the app-menu button in the real bar's a11y tree, and
/// both must paint non-background ink on the real bar surface.
#[test]
fn bl4932_the_left_cluster_always_renders_the_launcher_and_menu_buttons() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new();
    let bar = live.bar();
    // both buttons are in the bar's a11y tree even with an empty desktop
    let mut names = None;
    live.wait(|l| {
        let trees = l.socket.inspect_surfaces();
        let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else {
            return false;
        };
        let children = tree["children"].as_array().unwrap();
        names = Some(children.iter().filter_map(|n| {
            n["key"].as_str().is_some_and(|k| k.starts_with("bar-"))
                .then(|| n["name"].as_str().unwrap_or("").to_string())
        }).collect::<Vec<String>>());
        names.as_ref().is_some_and(|ns| {
            ns.iter().any(|n| n.starts_with("Apps"))
                && ns.iter().any(|n| n.starts_with("App menu"))
        })
    });
    // and both paint ink: ink pixels inside each button's slot on the real bar buffer
    let cb = live.pixels(bar);
    let scale = cb.scale.max(1) as f64;
    let px = |x: u32, y: u32| {
        let at = ((y * cb.width + x) * 4) as usize;
        [cb.pixels[at], cb.pixels[at + 1], cb.pixels[at + 2]]
    };
    let ink_in = |x0: f64, x1: f64| {
        let mut ink = 0;
        for x in (x0 as u32)..(x1 as u32) {
            for y in 4..((36.0 * scale) as u32 - 4) {
                let c = px(x, y);
                if c.iter().any(|&v| v > 90 && v < 250) { ink += 1; }
            }
        }
        ink
    };
    // 13 px edge pad + two 32 px buttons, minus their shared gap: probe both slots
    assert!(ink_in(15.0 * scale, 44.0 * scale) > 10, "the launcher (Apps) slot paints ink");
    assert!(ink_in(55.0 * scale, 84.0 * scale) > 10, "the app-menu slot paints ink");
}
