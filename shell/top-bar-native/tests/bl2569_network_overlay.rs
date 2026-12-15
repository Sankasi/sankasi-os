//! BL2569 and BL2558: the real top bar marks the Wi-Fi icon from `$XDG_RUNTIME_DIR/sankasi/network-state` (the file the connectivity
//! daemon publishes): an 8 px `danger` triangle for no internet, the 10 px warning triangle once the portal login window was closed
//! without logging in, nothing when online. Read from the real bar binary's committed frame (docs/design/network-flows.md 1.4, 4.1).
use sankasi_compositor::{
    backend::Presented,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct Environment(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>, Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, old) in &self.1 {
            match old {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}
struct Live {
    _child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    bar: ShellSurfaceId,
    _env: Environment,
}
impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("run");
        std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
        let env = Environment(
            ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner()),
            ["HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND"].into_iter().map(|k| (k, sankasi_env::var_os(k))).collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        std::fs::write(root.path().join(".config/sankasi/desktop.json"), r#"{"theme_mode":"dark","reduce_motion":true,"theme":{"reduce_motion":true},"pinned_apps":[]}"#).unwrap();
        let output = OutputConfig { name: "BL2569".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("XDG_CONFIG_HOME", root.path().join(".config"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        let mut live = Self { _child: Process(child), socket, state, root, bar: ShellSurfaceId(0), _env: env };
        let mut bar = None;
        live.wait(|l| {
            bar = l.state.shell_surfaces.values().find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some()).map(|s| s.id);
            bar.is_some() && l.target("wifi").is_some()
        });
        live.bar = bar.unwrap();
        live.settle(1500);
        live
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(3));
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.path().join("bar.log")).unwrap_or_default()
    }
    #[track_caller]
    fn wait(&mut self, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "not observed at {}: {}", std::panic::Location::caller(), self.log());
        }
    }
    fn settle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.pump();
        }
    }
    /// (x, width) of the bar element of this kind, from the layout the bar publishes.
    fn element(&self, kind: &str) -> Option<(f64, f64)> {
        let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.path().join("run/sankasi/top-bar-layout.json")).ok()?).ok()?;
        let e = layout.as_array()?.iter().find(|e| e["kind"] == kind)?;
        Some((e["x"].as_f64()?, e["w"].as_f64()?))
    }
    fn target(&self, kind: &str) -> Option<f64> {
        self.element(kind).map(|(x, w)| x + w / 2.0)
    }
    /// The committed bar pixels in the Wi-Fi button's columns (all rows): the (count, centroid x, centroid y, white count) of the pixels
    /// that are the theme's `danger`, in logical px from the button's left edge and the bar's top.
    fn danger(&self) -> (usize, f64, f64, usize) {
        let (x, w) = self.element("wifi").expect("the Wi-Fi button");
        let cb = self.state.shell_surfaces[&self.bar].client_pixels.as_ref().unwrap();
        let scale = cb.scale.max(1) as f64;
        let want = sankasi_ui::theme::Theme::dark().danger;
        let (x0, x1) = ((x * scale) as u32, (((x + w) * scale) as u32).min(cb.width));
        let (mut n, mut sx, mut sy, mut white) = (0usize, 0.0, 0.0, 0usize);
        for row in 0..cb.height {
            for col in x0..x1 {
                let i = ((row * cb.width + col) * 4) as usize;
                let p = &cb.pixels[i..i + 4];
                // the danger red (edges are anti-aliased: red-dominant and mostly opaque counts)
                let near = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 90;
                let red = p[0] as i32 > p[1] as i32 + 50 && p[0] as i32 > p[2] as i32 + 50;
                if p[3] > 200 && red && near(p[0], want[0]) {
                    n += 1;
                    sx += (col - x0) as f64 / scale;
                    sy += row as f64 / scale;
                } else if p[3] > 240 && p[0] > 235 && p[1] > 235 && p[2] > 235 {
                    // the exclamation mark is the only pure white next to the danger fill
                    white += 1;
                }
            }
        }
        if n == 0 {
            return (0, 0.0, 0.0, 0);
        }
        (n, sx / n as f64, sy / n as f64, white)
    }
    fn publish(&self, status: sankasi_network::presence::NetworkStatus) {
        sankasi_network::presence::write_state(&self.root.path().join("run"), status).unwrap();
    }
}

fn status(presence: sankasi_network::presence::Presence, warning: bool) -> sankasi_network::presence::NetworkStatus {
    sankasi_network::presence::NetworkStatus::new(presence, warning)
}

#[test]
fn bl2569_the_bar_frame_shows_an_8_px_danger_triangle_on_the_wifi_icon_when_offline_and_clears_when_reconnected() {
    use sankasi_network::presence::Presence;
    let mut live = Live::new();
    let (before, ..) = live.danger();
    assert_eq!(before, 0, "online: no danger pixels in the Wi-Fi button");
    live.publish(status(Presence::Offline, false));
    live.wait(|l| l.danger().0 > 0);
    live.settle(300);
    let (n, cx, cy, white) = live.danger();
    // an equilateral triangle of side 8 has area 27.7 px^2 (less the exclamation mark, plus its anti-aliased edge)
    assert!((12..=34).contains(&n), "an 8 px triangle: {n} danger pixels");
    assert!(white >= 3, "the exclamation mark: {white} white pixels");
    let (_, w) = live.element("wifi").unwrap();
    assert!(cx > w / 2.0, "bottom-right of the icon: centroid x {cx} of a {w} px button");
    assert!(cy > 14.0, "lower half of the bar: centroid y {cy}");
    // reconnected: cleared within a frame of the file changing (the bar polls every 200 ms)
    live.publish(status(Presence::Online, false));
    live.wait(|l| l.danger().0 == 0);
}

#[test]
fn bl2558_the_portal_warning_is_a_10_px_triangle_only_once_the_window_was_closed_and_a_dns_failure_is_the_8_px_one() {
    use sankasi_network::presence::Presence;
    let mut live = Live::new();
    live.publish(status(Presence::Portal, false));
    live.settle(600);
    assert_eq!(live.danger().0, 0, "the login window is open: no warning yet");
    live.publish(status(Presence::Portal, true));
    live.wait(|l| l.danger().0 > 0);
    live.settle(300);
    let (n10, ..) = live.danger();
    // side 10: area 43.3 px^2
    assert!((20..=60).contains(&n10), "a 10 px triangle: {n10} danger pixels");
    live.publish(status(Presence::DnsFailure, false));
    live.wait(|l| {
        let (n, ..) = l.danger();
        n > 0 && n < n10
    });
    live.settle(300);
    let (n8, ..) = live.danger();
    assert!(n8 >= 12 && n8 < n10, "the no-internet triangle ({n8}) is smaller than the portal warning ({n10})");
    live.publish(status(Presence::Online, false));
    live.wait(|l| l.danger().0 == 0);
}

/// BL9867 (owner, 15 Dec): PC5 was online and the bar said "no internet", from a state the daemon had written 14 hours before.
#[test]
fn bl9867_a_stale_dns_failure_is_not_believed() {
    use sankasi_network::presence::{write_state_at, Presence};
    let mut live = Live::new();
    let dns = status(Presence::DnsFailure, false);
    live.publish(dns);
    live.wait(|l| l.danger().0 > 0);
    write_state_at(&live.root.path().join("run"), dns, std::time::SystemTime::now() - Duration::from_secs(14 * 3600)).unwrap();
    live.wait(|l| l.danger().0 == 0);
    // the daemon speaks again
    live.publish(dns);
    live.wait(|l| l.danger().0 > 0);
}
