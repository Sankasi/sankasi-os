//! Measure the first committed popover buffer and immediate dismissal over real Wayland requests.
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
        std::thread::sleep(Duration::from_millis(2));
    }
    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
    fn wait(&mut self, mut done: impl FnMut(&Self) -> bool) {
        // a loaded build host (other builders, a full suite) can stall the bar for many seconds: the run failed once at the old 20 s
        // limit and passed alone, so the limit is a generous ceiling and a pass never waits for it
        let end = Instant::now() + Duration::from_secs(120);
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
    fn first_popup(
        &mut self,
        trigger: &str,
        name: &str,
    ) -> (ShellSurfaceId, sankasi_compositor::state::ClientBufferPixels) {
        let x = self.target(trigger).unwrap();
        let bar = self
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap();
        let (id, g) = (bar.id, bar.geometry);
        self.socket
            .send_pointer_to_layer(id, (g.x, g.y), g.x as f64 + x, g.y as f64 + 14., None);
        for _ in 0..3 {
            self.tick();
        }
        self.socket.send_pointer_to_layer(
            id,
            (g.x, g.y),
            g.x as f64 + x,
            g.y as f64 + 14.,
            Some((0x110, true)),
        );
        self.wait(|f| {
            f.state
                .shell_surfaces
                .values()
                .any(|s| s.namespace == name && s.client_pixels.is_some())
        });
        let p = self
            .state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == name)
            .unwrap();
        let result = (p.id, p.client_pixels.clone().unwrap());
        self.socket.send_pointer_to_layer(
            id,
            (g.x, g.y),
            g.x as f64 + x,
            g.y as f64 + 14.,
            Some((0x110, false)),
        );
        result
    }
}
fn setup(root: &Path, reduce: bool, theme: &str, scale: u32) -> Fixture {
    let runtime = root.join("runtime");
    let config = root.join(".config");
    let bin = root.join("bin");
    for p in [&runtime, &config.join("sankasi"), &bin] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(
        config.join("sankasi/desktop.json"),
        format!(r#"{{"reduce_motion":{reduce},"theme_mode":"{theme}","pinned_apps":[]}}"#),
    )
    .unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", "wayland-bl1368");
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        physical_size: (1920 * scale, 1080 * scale),
        scale: scale as f64,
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
                "unix:path=/absent/bl1368-session-bus",
            )
            .env(
                "DBUS_SYSTEM_BUS_ADDRESS",
                "unix:path=/absent/bl1368-system-bus",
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

fn save(name: &str, pixels: &sankasi_compositor::state::ClientBufferPixels) {
    let Ok(root) = std::env::var("SANKASI_BL1368_EVIDENCE_DIR") else {
        return;
    };
    std::fs::create_dir_all(&root).unwrap();
    let mut encoder = png::Encoder::new(
        std::fs::File::create(std::path::Path::new(&root).join(name)).unwrap(),
        pixels.width,
        pixels.height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let rgba: Vec<u8> = pixels
        .pixels
        .chunks_exact(4)
        .flat_map(|p| {
            let a = u32::from(p[3]);
            let channel = |v: u8| {
                if a == 0 {
                    0
                } else {
                    (u32::from(v) * 255 / a).min(255) as u8
                }
            };
            [channel(p[0]), channel(p[1]), channel(p[2]), p[3]]
        })
        .collect();
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba)
        .unwrap();
}
#[test]
fn bl1368_native_popovers_first_committed_pixels_are_final_at_both_scales_and_themes() {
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
    for theme in ["dark", "light"] {
        for scale in [1, 2] {
            let root = tempfile::tempdir().unwrap();
            let mut f = setup(root.path(), true, theme, scale);
            f.wait(|f| {
                f.target("datetime").is_some()
                    && f.log().contains("pointer capability received")
                    && f.state
                        .shell_surfaces
                        .values()
                        .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            });
            for (trigger, name) in [
                ("appgrid", "sankasi-launcher"),
                ("wifi", "sankasi-wifi-menu"),
                ("volume", "sankasi-volume-menu"),
                ("notifications", "sankasi-notifications"),
                ("controlcenter", "sankasi-control-centre"),
                ("datetime", "sankasi-calendar"),
                ("power", "sankasi-battery-menu"),
                ("user", "sankasi-user-menu"),
            ] {
                eprintln!("BL1368 testing {theme}/{scale}x/{trigger}");
                let (id, first) = f.first_popup(trigger, name);
                assert!(
                    first.pixels.chunks_exact(4).any(|p| p[3] > 128),
                    "{name} must actually appear, not pass with a blank frame"
                );
                let until = Instant::now() + Duration::from_millis(240);
                while Instant::now() < until {
                    f.tick();
                }
                let final_frame = f.state.shell_surfaces[&id].client_pixels.as_ref().unwrap();
                assert_eq!(
                    (first.width, first.height),
                    (final_frame.width, final_frame.height)
                );
                assert_eq!(first.pixels.len(), final_frame.pixels.len());
                let changed_bytes = first
                    .pixels
                    .iter()
                    .zip(&final_frame.pixels)
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(changed_bytes,0,"{theme}/{scale}x/{name}: first committed output must be at full intended opacity and its final position");
                eprintln!(
                    "BL1368 measured {theme}/{scale}x/{trigger}: {}x{}, changed_bytes={changed_bytes}",
                    first.width, first.height
                );
                save(
                    &format!("popover-{theme}-{scale}x-{trigger}-first.png"),
                    &first,
                );
                // A second click must destroy the actual layer without a fading
                // ghost. Pump the server/client round trip, not a guessed duration.
                let x = f.target(trigger).unwrap();
                let bar = f
                    .state
                    .shell_surfaces
                    .values()
                    .find(|s| s.kind == ShellKind::TopBar)
                    .unwrap();
                let (bid, g) = (bar.id, bar.geometry);
                f.socket.send_pointer_to_layer(
                    bid,
                    (g.x, g.y),
                    g.x as f64 + x,
                    g.y as f64 + 14.,
                    Some((0x110, true)),
                );
                f.wait(|f| !f.state.shell_surfaces.contains_key(&id));
                f.socket.send_pointer_to_layer(
                    bid,
                    (g.x, g.y),
                    g.x as f64 + x,
                    g.y as f64 + 14.,
                    Some((0x110, false)),
                );
                for _ in 0..3 {
                    f.tick();
                }
            }
        }
    }
}
