//! Exercise replacement in the actual native bar, over real Wayland requests.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    path::Path,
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
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.0 {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }
}
struct Fixture {
    socket: WaylandSocket,
    state: CompositorState,
    child: Process,
    runtime: std::path::PathBuf,
    log: std::path::PathBuf,
}
impl Fixture {
    fn tick(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        let popovers: Vec<_> = self
            .state
            .shell_surfaces
            .values()
            .filter(|s| s.kind != ShellKind::TopBar && s.namespace.starts_with("sankasi-"))
            .collect();
        assert!(
            popovers.len() <= 1,
            "popover layer roles overlap: {:?}",
            popovers
                .iter()
                .map(|s| (&s.id, &s.namespace, s.visible))
                .collect::<Vec<_>>()
        );
        assert!(
            self.child.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            self.log()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
    fn wait(&mut self, mut done: impl FnMut(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.tick();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "timed out: {}", self.log());
        }
    }
    fn target(&self, kind: &str) -> Option<f64> {
        let layout: serde_json::Value = serde_json::from_slice(
            &std::fs::read(self.runtime.join("sankasi/top-bar-layout.json")).ok()?,
        )
        .ok()?;
        let element = layout.as_array()?.iter().find(|e| e["kind"] == kind)?;
        Some(element["x"].as_f64()? + element["w"].as_f64()? / 2.)
    }
    fn click(&mut self, kind: &str) {
        let x = self
            .target(kind)
            .unwrap_or_else(|| panic!("missing {kind} trigger"));
        let bar = self
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap();
        let (id, g) = (bar.id, bar.geometry);
        for button in [None, Some((0x110, true)), Some((0x110, false))] {
            self.socket.send_pointer_to_layer(
                id,
                (g.x, g.y),
                g.x as f64 + x,
                g.y as f64 + 14.,
                button,
            );
            // Let the actual client consume enter/motion before the button event.
            for _ in 0..3 {
                self.tick();
            }
        }
    }
    fn open(&self, name: &str) -> Option<ShellSurfaceId> {
        self.state
            .shell_surfaces
            .values()
            .find(|s| {
                s.namespace == name
                    && s.visible
                    && s.client_pixels
                        .as_ref()
                        .is_some_and(|p| p.pixels.chunks_exact(4).any(|p| p[3] > 0))
            })
            .map(|s| s.id)
    }
}
fn setup(root: &Path, reduce: bool) -> Fixture {
    let runtime = root.join("runtime");
    let config = root.join("config");
    let bin = root.join("bin");
    for p in [&runtime, &config.join("sankasi"), &bin] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(
        config.join("sankasi/desktop.json"),
        format!(r#"{{"reduce_motion":{reduce},"pinned_apps":[]}}"#),
    )
    .unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", "wayland-bl1309");
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        physical_size: (1920, 1080),
        ..Default::default()
    };
    let state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.join("bar.log");
    let child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", config)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_DATA_DIRS", root.join("data"))
            .env("PATH", bin)
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/absent/bl1309-session-bus",
            )
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                "unix:path=/absent/bl1309-system-bus",
            )
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    Fixture {
        socket,
        state,
        child,
        runtime,
        log,
    }
}
#[test]
fn bl1309_actual_bar_replaces_the_previous_popover_without_overlapping_roles() {
    let _env = Environment(
        [
            "XDG_RUNTIME_DIR",
            "SANKASI_WAYLAND_SOCKET",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|k| (k, sankasi_env::var_os(k)))
        .collect(),
    );
    for reduce in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut f = setup(root.path(), reduce);
        f.wait(|f| {
            f.target("datetime").is_some()
                && f.state
                    .shell_surfaces
                    .values()
                    .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        });
        let mut previous = None;
        // Use the published layout rather than stale hard-coded coordinates.
        // Repeat launcher at the end to prove the earlier role was not just hidden.
        for (trigger, name) in [
            ("appgrid", "sankasi-launcher"),
            ("wifi", "sankasi-wifi-menu"),
            ("volume", "sankasi-volume-menu"),
            ("notifications", "sankasi-notifications"),
            ("controlcenter", "sankasi-control-centre"),
            ("datetime", "sankasi-calendar"),
            ("power", "sankasi-battery-menu"),
            ("user", "sankasi-user-menu"),
            ("appgrid", "sankasi-launcher"),
        ] {
            f.click(trigger);
            f.wait(|f| f.open(name).is_some());
            let current = f.open(name).unwrap();
            if let Some(old) = previous {
                assert_ne!(
                    current, old,
                    "the requested menu must replace the previous role"
                );
                assert!(
                    !f.state.shell_surfaces.contains_key(&old),
                    "old role must be destroyed, not merely hidden"
                );
            }
            previous = Some(current);
        }
        // Same-trigger activation closes instead of creating a second launcher.
        f.click("appgrid");
        f.wait(|f| !f.state.shell_surfaces.contains_key(&previous.unwrap()));
        assert!(f.open("sankasi-launcher").is_none());
    }
}
