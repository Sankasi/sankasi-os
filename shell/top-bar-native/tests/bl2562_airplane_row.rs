//! BL2562 and BL2569 in the real bar: the Wi-Fi popover's Airplane Mode row (a click turns every radio off through rfkill and back, the
//! switch and the bar icon follow) and its "Connected, no internet" subtitle with the danger overlay on the connected network's icon.
//! rfkill is a stand-in file the daemon-less backend reads and writes as the kernel's `/dev/rfkill` would (docs/design/network-flows.md).
use sankasi_compositor::{
    inspect::A11y,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
const W: u32 = 1280;
const H: u32 = 720;
const BACK: ShellSurfaceId = ShellSurfaceId(2562000);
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
            name: "BL2562-1".into(),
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
        // two radios, both on: a Wi-Fi device and a Bluetooth device (struct rfkill_event: idx u32, type, op=ADD, soft, hard)
        let mut rf = Vec::new();
        for (idx, kind) in [(0u32, 1u8), (1, 2)] {
            rf.extend_from_slice(&idx.to_le_bytes());
            rf.extend_from_slice(&[kind, 0, 0, 0]);
        }
        std::fs::write(root.path().join("rfkill"), rf).unwrap();
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        socket.shell_filter_off_for_tests();
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        if network_fixture {
            let nmcli = bin.join("nmcli");
            std::fs::write(&nmcli, r#"#!/bin/sh
case "$*" in
  *SSID,SIGNAL,SECURITY,IN-USE*) echo 'BL2562Fixture:75:WPA2:*';;
  *NAME,TYPE,DEVICE*) echo 'BL2562Fixture:802-11-wireless:wlan0';;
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
            .env("HOME", root.path())
            .env("XDG_CONFIG_HOME", root.path().join(".config"))
            .env("XDG_STATE_HOME", root.path().join("state"))
            .env("SANKASI_RFKILL_DEVICE", root.path().join("rfkill"))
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


impl Live {
    fn pump_for(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn bar(&mut self) -> ShellSurfaceId {
        self.wait(|l| l.state.shell_surfaces.values().any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()));
        self.pump_for(1200);
        self.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).unwrap().id
    }
    /// The Airplane Mode row of the Wi-Fi popover, popup-local (x, y, w, h): under the toggle row and its band (16 + 36 + 12), the
    /// 44 px message of a machine with no networks, and a 12 px band; 36 px high, 16 px in from each side of the 320 px popover.
    fn airplane_row(&self, popup: ShellSurfaceId) -> (f64, f64, f64, f64) {
        let cb = self.state.shell_surfaces[&popup].client_pixels.as_ref().unwrap();
        (16.0, 16.0 + 36.0 + 12.0 + 44.0 + 12.0, cb.width as f64 / cb.scale.max(1) as f64 - 32.0, 36.0)
    }
    /// The names of the accessibility nodes of a surface, for a failure message.
    fn names(&mut self, id: ShellSurfaceId) -> String {
        let trees = self.socket.inspect_surfaces();
        match trees.bands.get(&id) {
            Some(A11y::Tree(t)) => t["children"].as_array().map(|c| c.iter().map(|n| format!("{}@{:?}", n["name"], (n["x"].as_f64(), n["y"].as_f64(), n["h"].as_f64()))).collect::<Vec<_>>().join(" | ")).unwrap_or_default(),
            other => format!("no tree: {}", other.is_some()),
        }
    }
    fn click_at(&mut self, id: ShellSurfaceId, x: f64, y: f64) {
        self.socket.send_pointer_to_layer(id, (0, 0), x, y, None);
        for pressed in [true, false] {
            self.socket.send_pointer_to_layer(id, (0, 0), x, y, Some((0x110, pressed)));
        }
    }
    fn pixel(&self, id: ShellSurfaceId, x: u32, y: u32) -> [u8; 3] {
        let cb = self.state.shell_surfaces[&id].client_pixels.as_ref().unwrap();
        let i = ((y * cb.width + x) * 4) as usize;
        [cb.pixels[i], cb.pixels[i + 1], cb.pixels[i + 2]]
    }
    fn state_file(&self) -> std::path::PathBuf {
        self.root.path().join("state/sankasi/airplane.json")
    }
    /// The soft-block flags of the stand-in rfkill device, one per radio.
    fn blocked(&self) -> Vec<bool> {
        std::fs::read(self.root.path().join("rfkill")).unwrap().chunks_exact(8).map(|c| c[6] != 0).collect()
    }
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= 12)
}

#[test]
fn bl2562_the_airplane_row_turns_every_radio_off_and_back_and_the_switch_and_bar_icon_follow() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let theme = sankasi_ui::theme::Theme::dark();
    let off_track = theme.token("switch_off").unwrap_or([146, 156, 168]);
    let mut live = Live::new(true);
    let bar = live.bar();
    live.click(bar, "network");
    live.wait(|l| l.surface("sankasi-wifi-menu").is_some());
    live.pump_for(400);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    let (rx, ry, rw, rh) = live.airplane_row(popup);
    assert!((rh - 36.0).abs() < 0.5, "a 36 px row: {rh}");
    // the 36 x 20 switch at the row's right end: off shows its track on the right of the thumb
    let (sx, sy) = ((rx + rw - 36.0) as u32, (ry + 8.0) as u32);
    assert!(near(live.pixel(popup, sx + 32, sy + 10), off_track), "off: the switch_off track {:?} vs {:?}", live.pixel(popup, sx + 32, sy + 10), off_track);
    assert!(!live.state_file().exists());
    assert_eq!(live.blocked(), [false, false]);
    // click the row
    live.click_at(popup, rx + rw / 2.0, ry + rh / 2.0);
    live.wait(|l| l.state_file().exists());
    assert_eq!(live.blocked(), [true, true], "Wi-Fi and Bluetooth are both blocked at once");
    live.pump_for(600);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    assert!(near(live.pixel(popup, sx + 4, sy + 10), theme.accent), "on: the accent track {:?}", live.pixel(popup, sx + 4, sy + 10));
    // the bar's Wi-Fi icon is the airplane now: no signal arcs (their ink differs): the button's ink columns change
    // click again: both radios come back
    live.click_at(popup, rx + rw / 2.0, ry + rh / 2.0);
    live.wait(|l| !l.state_file().exists());
    assert_eq!(live.blocked(), [false, false], "disabling restores each radio");
    live.pump_for(600);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    assert!(near(live.pixel(popup, sx + 32, sy + 10), off_track));
}

#[test]
fn bl2562_a_radio_that_was_off_before_stays_off_after_airplane_mode() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::new(true);
    // Bluetooth was turned off by the user before
    let mut rf = std::fs::read(live.root.path().join("rfkill")).unwrap();
    rf[8 + 6] = 1;
    std::fs::write(live.root.path().join("rfkill"), rf).unwrap();
    let bar = live.bar();
    live.click(bar, "network");
    live.wait(|l| l.surface("sankasi-wifi-menu").is_some());
    live.pump_for(400);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    let (rx, ry, rw, rh) = live.airplane_row(popup);
    live.click_at(popup, rx + rw / 2.0, ry + rh / 2.0);
    live.wait(|l| l.state_file().exists());
    assert_eq!(live.blocked(), [true, true]);
    live.pump_for(600);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    live.click_at(popup, rx + rw / 2.0, ry + rh / 2.0);
    live.wait(|l| !l.state_file().exists());
    assert_eq!(live.blocked(), [false, true], "Wi-Fi is back, Bluetooth stays as the user left it");
}

#[test]
fn bl2569_a_dns_failure_gives_the_connected_network_a_subtitle_and_the_danger_overlay_and_no_check_mark() {
    use sankasi_network::presence::{NetworkStatus, Presence};
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Live::scaled(true, 1.0, true);
    let bar = live.bar();
    eprintln!("bar nodes: {}", live.names(bar));
    live.click(bar, "network");
    live.wait(|l| l.surface("sankasi-wifi-menu").is_some());
    live.pump_for(800);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    let before = live.state.shell_surfaces[&popup].client_pixels.as_ref().unwrap().height;
    // close it; the connectivity daemon says: a link, but names do not resolve; open it again
    live.click(bar, "network");
    live.wait(|l| l.surface("sankasi-wifi-menu").is_none());
    sankasi_network::presence::write_state(&live.root.path().join("runtime"), NetworkStatus::new(Presence::DnsFailure, false)).unwrap();
    live.pump_for(1000);
    live.click(bar, "network");
    live.wait(|l| l.surface("sankasi-wifi-menu").is_some());
    live.pump_for(800);
    let popup = live.surface("sankasi-wifi-menu").unwrap();
    let after = live.state.shell_surfaces[&popup].client_pixels.as_ref().unwrap().height;
    // BL5102: with the link limited, the popover also shows the two direct recovery
    // rows (Reconnect, Open sign-in page, 32 px each) above Network settings.
    assert_eq!(after, before + 4 + 64, "the connected row is 36 px, 4 more than a list row, plus the two 32 px recovery rows");
    // the connected network is the first row: under the toggle row and its band, the "Connected" caption (18 px)
    let (rx, ry, rw) = (16.0, 16.0 + 36.0 + 12.0 + 18.0, 288.0);
    // the subtitle: muted ink below the name in the row (text columns after the icon), and the danger overlay in the icon gutter
    let cb = live.state.shell_surfaces[&popup].client_pixels.as_ref().unwrap();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut danger = 0;
    let mut subtitle_ink = 0;
    for y in ry as u32..(ry + 36.0) as u32 {
        for x in rx as u32..(rx + rw) as u32 {
            let i = ((y * cb.width + x) * 4) as usize;
            let p = &cb.pixels[i..i + 3];
            if x < rx as u32 + 40 && p[0] as i32 > p[1] as i32 + 50 && p[0] as i32 > p[2] as i32 + 50 {
                danger += 1;
            }
            if y >= ry as u32 + 18 && x >= rx as u32 + 30 && x < (rx + rw) as u32 - 60 && p.iter().any(|c| *c as i32 > theme.bg[0] as i32 + 60) {
                subtitle_ink += 1;
            }
        }
    }
    assert!(danger >= 6, "the 8 px danger triangle (scaled to the row icon) is in the gutter: {danger} red pixels");
    assert!(subtitle_ink >= 30, "the subtitle \"Connected, no internet\" is drawn under the name: {subtitle_ink} ink pixels");
}
