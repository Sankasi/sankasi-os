//! Super events delivered over Wayland must change the actual bar's committed
//! trigger pixels, not merely a drawing helper's input parameter.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, ShellKind},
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
        for (key, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(key, value),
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
fn wait(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    child: &mut Process,
    log: &Path,
    mut done: impl FnMut(&CompositorState) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        pump(socket, state);
        if done(state) {
            return;
        }
        assert!(
            child.0.try_wait().unwrap().is_none() && Instant::now() < end,
            "bar did not reach expected state: {}",
            std::fs::read_to_string(log).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn trigger_x(runtime: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(runtime.join("sankasi/top-bar-layout.json")).ok()?;
    let elements: serde_json::Value = serde_json::from_str(&text).ok()?;
    elements
        .as_array()?
        .iter()
        .find(|e| e["kind"] == "appgrid")?["x"]
        .as_f64()
        .map(|x| x.round() as u32)
}
fn trigger_pixel(state: &CompositorState, x: u32, scale: u32) -> Option<[u8; 4]> {
    let bar = state
        .shell_surfaces
        .values()
        .find(|s| s.kind == ShellKind::TopBar)?;
    let pixels = bar.client_pixels.as_ref()?;
    let index = (14 * scale * pixels.width + (x + 1) * scale) as usize * 4;
    pixels.pixels.get(index..index + 4)?.try_into().ok()
}
fn launcher_open(state: &CompositorState) -> bool {
    state
        .shell_surfaces
        .values()
        .any(|s| s.namespace == "sankasi-launcher" && s.visible && s.client_pixels.is_some())
}
fn key(socket: &mut WaylandSocket, state: &mut CompositorState, key: u32, pressed: bool) {
    socket.send_keyboard_key(key, pressed, None, state);
}

#[test]
fn bl660_super_tap_changes_actual_trigger_pixels_and_escape_restores_them() {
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
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir_all(&runtime).unwrap();
        let empty_bin = root.path().join("bin");
        std::fs::create_dir_all(&empty_bin).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("wayland-bl660-{scale}"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let output = OutputConfig {
            physical_size: (1280 * scale, 720 * scale),
            scale: scale as f64,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let log = root.path().join("bar.log");
        let mut child = Process(
            Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
                .env("WAYLAND_DISPLAY", socket.socket_path())
                .env("HOME", root.path())
                .env("XDG_CONFIG_HOME", root.path().join("config"))
                .env("XDG_DATA_HOME", root.path().join("data"))
                .env("XDG_DATA_DIRS", root.path().join("data"))
                .env(
                    "DBUS_SESSION_BUS_ADDRESS",
                    "unix:path=/absent/bl660-session-bus",
                )
                .env(
                    "DBUS_SYSTEM_BUS_ADDRESS",
                    "unix:path=/absent/bl660-system-bus",
                )
                .env("PATH", &empty_bin)
                .env("RUST_LOG", "info")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .unwrap(),
        );
        wait(&mut socket, &mut state, &mut child, &log, |s| {
            trigger_x(&runtime)
                .and_then(|x| trigger_pixel(s, x, scale))
                .is_some()
        });
        let x = trigger_x(&runtime).unwrap();
        let selected = sankasi_ui::theme::Theme::dark().token("selected").unwrap();
        let selected = [selected[0], selected[1], selected[2], 255];
        assert!(!launcher_open(&state));
        assert_ne!(trigger_pixel(&state, x, scale).unwrap(), selected);
        socket.focus_top_bar();
        // A press alone is not a tap: the launcher must wait for release so
        // Super chords do not accidentally select the trigger.
        key(&mut socket, &mut state, 125, true);
        let until = Instant::now() + Duration::from_millis(150);
        while Instant::now() < until {
            pump(&mut socket, &mut state);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!launcher_open(&state));
        assert_ne!(trigger_pixel(&state, x, scale).unwrap(), selected);
        key(&mut socket, &mut state, 125, false);
        wait(&mut socket, &mut state, &mut child, &log, |s| {
            launcher_open(s) && trigger_pixel(s, x, scale) == Some(selected)
        });
        // A second tap must close the actual popup and remove the fill.
        key(&mut socket, &mut state, 125, true);
        key(&mut socket, &mut state, 125, false);
        wait(&mut socket, &mut state, &mut child, &log, |s| {
            !launcher_open(s) && trigger_pixel(s, x, scale).is_some_and(|p| p != selected)
        });
        socket.focus_top_bar();
        key(&mut socket, &mut state, 125, true);
        key(&mut socket, &mut state, 125, false);
        wait(&mut socket, &mut state, &mut child, &log, |s| {
            launcher_open(s) && trigger_pixel(s, x, scale) == Some(selected)
        });
        key(&mut socket, &mut state, 1, true);
        key(&mut socket, &mut state, 1, false);
        wait(&mut socket, &mut state, &mut child, &log, |s| {
            !launcher_open(s) && trigger_pixel(s, x, scale).is_some_and(|p| p != selected)
        });
    }
}
