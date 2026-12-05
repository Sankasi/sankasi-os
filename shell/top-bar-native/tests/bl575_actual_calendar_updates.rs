//! Keep the actual clock popover open while private configuration and EDS data
//! change. Its real layer-shell buffers must grow and shrink without reopening.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
#[path = "fixtures/eds.rs"]
mod eds;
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
        for (key, value) in &self.0 {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}
fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.sync_window_list(state);
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
}
#[track_caller]
fn wait(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    process: &mut Process,
    log: &Path,
    mut ready: impl FnMut(&CompositorState) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        pump(socket, state);
        assert!(
            process.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            std::fs::read_to_string(log).unwrap_or_default()
        );
        if ready(state) {
            return;
        }
        assert!(
            Instant::now() < end,
            "calendar update timed out at {}: {}",
            std::panic::Location::caller(),
            std::fs::read_to_string(log).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn calendar(state: &CompositorState) -> Option<ShellSurfaceId> {
    state
        .shell_surfaces
        .values()
        .find(|s| s.namespace == "sankasi-calendar" && s.visible && s.client_pixels.is_some())
        .map(|s| s.id)
}
fn clock_center(runtime: &Path) -> Option<f64> {
    let data: serde_json::Value =
        serde_json::from_slice(&std::fs::read(runtime.join("sankasi/top-bar-layout.json")).ok()?)
            .ok()?;
    let element = data.as_array()?.iter().find(|e| e["kind"] == "datetime")?;
    Some(element["x"].as_f64()? + element["w"].as_f64()? / 2.0)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bl575_actual_open_calendar_tracks_world_clocks_and_mock_eds_updates() {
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
    for scale in [1, 2] {
        let fixture = eds::Eds::start(Vec::new()).await;
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir_all(&runtime).unwrap();
        let config_home = root.path().join("config");
        let config = config_home.join("sankasi/desktop.json");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, r#"{"world_clocks":[],"clock_format_24h":true}"#).unwrap();
        let empty_bin = root.path().join("bin");
        std::fs::create_dir_all(&empty_bin).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("wayland-bl575-{scale}"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let output = OutputConfig {
            physical_size: (1280 * scale, 900 * scale),
            scale: scale as f64,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let log = root.path().join("bar.log");
        let mut process = Process(
            Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
                .env("WAYLAND_DISPLAY", socket.socket_path())
                .env("HOME", root.path())
                .env("XDG_CONFIG_HOME", &config_home)
                .env("XDG_DATA_HOME", root.path().join("data"))
                .env("XDG_DATA_DIRS", root.path().join("data"))
                .env("TZ", "UTC")
                .env("DBUS_SESSION_BUS_ADDRESS", &fixture.address)
                .env(
                    "DBUS_SYSTEM_BUS_ADDRESS",
                    "unix:path=/absent/bl575-system-bus",
                )
                .env("PATH", &empty_bin)
                .env("RUST_LOG", "info")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap(),
        );
        wait(&mut socket, &mut state, &mut process, &log, |s| {
            clock_center(&runtime).is_some()
                && s.shell_surfaces
                    .values()
                    .any(|b| b.kind == ShellKind::TopBar && b.client_pixels.is_some())
                && !fixture.seen.queries.lock().unwrap().is_empty()
        });
        let bar = state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar)
            .unwrap()
            .id;
        let geometry = state.shell_surfaces[&bar].geometry;
        let x = clock_center(&runtime).unwrap() + geometry.x as f64;
        let y = geometry.y as f64 + 14.0;
        socket.send_pointer_to_layer(bar, (geometry.x, geometry.y), x, y, None);
        let end = Instant::now() + Duration::from_millis(150);
        while Instant::now() < end {
            pump(&mut socket, &mut state);
            std::thread::sleep(Duration::from_millis(5));
        }
        socket.send_pointer_to_layer(bar, (geometry.x, geometry.y), x, y, Some((0x110, true)));
        pump(&mut socket, &mut state);
        socket.send_pointer_to_layer(bar, (geometry.x, geometry.y), x, y, Some((0x110, false)));
        wait(&mut socket, &mut state, &mut process, &log, |s| {
            calendar(s).is_some()
        });
        let popup = calendar(&state).unwrap();
        let baseline = state.shell_surfaces[&popup].client_pixels.clone().unwrap();
        let sequence = state.shell_surfaces[&popup].buffer_seq;
        let now = chrono::Utc::now();
        *fixture.objects.lock().unwrap() = vec![format!("BEGIN:VEVENT\r\nUID:live-unicode\r\nDTSTART:{}\r\nDTEND:{}\r\nSUMMARY:1234567890123456789é planning 東京 and long title\r\nEND:VEVENT\r\n", (now+chrono::Duration::hours(1)).format("%Y%m%dT%H%M%SZ"), (now+chrono::Duration::hours(2)).format("%Y%m%dT%H%M%SZ"))];
        std::fs::write(
            &config,
            r#"{"world_clocks":["São Paulo","Asia/Kolkata"],"clock_format_24h":false}"#,
        )
        .unwrap();
        // BL1707: the empty calendar already shows an explicit empty-events row, so the live event replaces it and the popup grows by
        // the two world-clock rows' section (12 gap + 20 title + 2 x 22 = 76 px), not by clocks plus a new events section
        wait(&mut socket, &mut state, &mut process, &log, |s| {
            s.shell_surfaces.get(&popup).is_some_and(|p| {
                p.buffer_seq > sequence
                    && p.client_pixels
                        .as_ref()
                        .is_some_and(|b| b.height >= baseline.height + 70 * scale)
            })
        });
        assert_eq!(
            calendar(&state),
            Some(popup),
            "the original open popup must repaint without reopening"
        );
        assert!(
            fixture.seen.queries.lock().unwrap().len() >= 2,
            "format changes must refresh EDS promptly"
        );
        let grown = state.shell_surfaces[&popup].client_pixels.as_ref().unwrap();
        assert_eq!(grown.width, baseline.width);
        let image = std::fs::File::create(format!("/tmp/pc1-cx3-bl575-live-{scale}x.png")).unwrap();
        let mut encoder = png::Encoder::new(image, grown.width, grown.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&grown.pixels)
            .unwrap();

        let region = &grown.pixels
            [(baseline.height.saturating_sub(16 * scale) * grown.width * 4) as usize..];
        let colors: std::collections::HashSet<_> = region
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect();
        assert!(
            colors.len() > 20,
            "new clock/event rows must contain actual glyph pixels"
        );
        let sequence = state.shell_surfaces[&popup].buffer_seq;
        fixture.objects.lock().unwrap().clear();
        std::fs::write(&config, r#"{"world_clocks":[],"clock_format_24h":true}"#).unwrap();
        wait(&mut socket, &mut state, &mut process, &log, |s| {
            s.shell_surfaces.get(&popup).is_some_and(|p| {
                p.buffer_seq > sequence
                    && p.client_pixels
                        .as_ref()
                        .is_some_and(|b| b.height == baseline.height)
            })
        });
        assert_eq!(calendar(&state), Some(popup));
        socket.send_keyboard_key(1, true, None, &mut state);
        socket.send_keyboard_key(1, false, None, &mut state);
        wait(&mut socket, &mut state, &mut process, &log, |s| {
            calendar(s).is_none()
        });
    }
}
