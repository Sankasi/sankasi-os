//! Mock PackageKit -> production refresh -> status file -> real bar Wayland pixels.
use sankasi_compositor::{
    state::{ClientBufferPixels, CompositorState, OutputConfig, ShellKind},
    wayland_socket::WaylandSocket,
};
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
#[path = "../../../apps/update-checker/tests/support/packagekit.rs"]
mod fixture;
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
        for (name, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(name, value);
            } else {
                std::env::remove_var(name);
            }
        }
    }
}
fn app_rect(runtime: &Path, app: &str) -> Option<(f64, f64)> {
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(runtime.join("sankasi/top-bar-layout.json")).ok()?)
            .ok()?;
    json.as_array()?
        .iter()
        .find(|v| v["app"].as_str() == Some(app))
        .and_then(|v| Some((v["x"].as_f64()?, v["w"].as_f64()?)))
}
fn cap(frame: &ClientBufferPixels, x: f64, w: f64, scale: u32) -> Vec<u8> {
    // The badge is centred at x+w-5, y=6. Stay inside the pill, above the app icon.
    let left = ((x + w - 9.0) * scale as f64).round() as u32;
    let right = ((x + w - 1.0) * scale as f64).round() as u32;
    let mut pixels = Vec::new();
    for y in 2 * scale..10 * scale {
        for px in left..right {
            let at = ((y * frame.width + px) * 4) as usize;
            pixels.extend_from_slice(&frame.pixels[at..at + 3]);
        }
    }
    pixels
}
fn wait(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    process: &mut Process,
    log: &Path,
    mut ready: impl FnMut(&CompositorState) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(28);
    loop {
        socket.poll_clients(state).unwrap();
        socket.sync_window_list(state);
        socket.send_configures(state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(
            process.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            std::fs::read_to_string(log).unwrap_or_default()
        );
        if ready(state) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "Store badge never reached the bar: {}",
            std::fs::read_to_string(log).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bl525_mocked_packagekit_updates_draw_and_clear_only_the_store_badge_on_a_live_bar() {
    let _environment = Environment(
        [
            "XDG_RUNTIME_DIR",
            "SANKASI_WAYLAND_SOCKET",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|key| (key, sankasi_env::var_os(key)))
        .collect(),
    );
    let bus = fixture::Fixture::start().await;
    for scale in [1, 2] {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        let config = root.path().join("config/sankasi/desktop.json");
        let data = root.path().join("data/applications");
        let bin = root.path().join("bin");
        for dir in [&runtime, config.parent().unwrap(), &data, &bin] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(
            &config,
            r#"{"pinned_apps":["sankasi-store","sankasi-files"],"clock_format_24h":true}"#,
        )
        .unwrap();
        for app in ["sankasi-store", "sankasi-files"] {
            std::fs::write(
                data.join(format!("{app}.desktop")),
                format!(
                    "[Desktop Entry]\nType=Application\nName={app}\nExec=/bin/true\nIcon=folder\n"
                ),
            )
            .unwrap();
        }
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("wayland-bl525-{scale}"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let output = OutputConfig {
            physical_size: (1280 * scale, 720 * scale),
            scale: scale as f64,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        // Scale 2 exercises an empty XDG_STATE_HOME: producer and consumer must agree on HOME's fallback.
        let state_home = if scale == 1 {
            root.path().join("state")
        } else {
            root.path().join(".local/state")
        };
        let status = state_home.join("sankasi/updates.json");
        *bus.scenario.packages.lock().unwrap() = vec![
            "firefox;2;amd64;repo".into(),
            "sankasi-shell;3;amd64;repo".into(),
        ];
        assert!(
            sankasi_update_checker::refresh::run(&bus.client, &status, 10000)
                .await
                .unwrap()
        );
        let log = root.path().join("bar.log");
        let mut process = Process(
            Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
                .env("WAYLAND_DISPLAY", socket.socket_path())
                .env("HOME", root.path())
                .env("XDG_CONFIG_HOME", root.path().join("config"))
                .env(
                    "XDG_STATE_HOME",
                    if scale == 1 {
                        state_home.as_os_str()
                    } else {
                        std::ffi::OsStr::new("")
                    },
                )
                .env("XDG_DATA_HOME", root.path().join("data"))
                .env("XDG_DATA_DIRS", root.path().join("data"))
                .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
                .env("DBUS_SYSTEM_BUS_ADDRESS", &bus.address)
                .env("PATH", &bin)
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap(),
        );
        let accent = sankasi_ui::theme::Theme::dark().accent;
        let has_badge = |state: &CompositorState| -> bool {
            let Some((x, w)) = app_rect(&runtime, "sankasi-store") else {
                return false;
            };
            state
                .shell_surfaces
                .values()
                .filter(|s| s.kind == ShellKind::TopBar)
                .filter_map(|s| s.client_pixels.as_ref())
                .any(|frame| {
                    cap(frame, x, w, scale)
                        .chunks_exact(3)
                        .filter(|p| *p == accent)
                        .count()
                        > (8 * scale * scale) as usize
                })
        };
        wait(&mut socket, &mut state, &mut process, &log, has_badge);
        let frame = state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap()
            .client_pixels
            .clone()
            .unwrap();
        let (fx, fw) =
            app_rect(&runtime, "sankasi-files").expect("Files must be present beside Store");
        let files_before = cap(&frame, fx, fw, scale);
        let (sx, sw) = app_rect(&runtime, "sankasi-store").unwrap();
        assert_ne!(
            cap(&frame, sx, sw, scale),
            files_before,
            "only Store has the update badge"
        );
        bus.scenario.packages.lock().unwrap().clear();
        assert!(
            sankasi_update_checker::refresh::run(&bus.client, &status, 13600)
                .await
                .unwrap()
        );
        wait(&mut socket, &mut state, &mut process, &log, |s| {
            !has_badge(s)
        });
        let frame = state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap()
            .client_pixels
            .as_ref()
            .unwrap();
        assert_eq!(
            cap(frame, fx, fw, scale),
            files_before,
            "clearing updates must not repaint a badge on Files"
        );
    }
}
