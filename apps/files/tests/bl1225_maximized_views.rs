//! The actual Files binary retains its xdg maximized state across view switches.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
    windows,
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
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.0 {
            if let Some(v) = v {
                std::env::set_var(k, v)
            } else {
                std::env::remove_var(k)
            }
        }
    }
}
fn tick(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.apply_maximize_toggles(state);
    socket.apply_snaps(state);
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(5));
}
fn wait(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    condition: impl Fn(&CompositorState) -> bool,
) {
    let until = Instant::now() + Duration::from_secs(20);
    while !condition(state) {
        tick(socket, state);
        assert!(
            Instant::now() < until,
            "Files did not reach expected view/geometry"
        );
    }
}
#[test]
fn bl1225_actual_files_stays_maximized_in_list_grid_and_columns_and_remains_resizable() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _env = Environment(
        [
            "HOME",
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "SANKASI_NO_XWAYLAND",
        ]
        .map(|k| (k, sankasi_env::var_os(k)))
        .to_vec(),
    );
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let directory = root.path().join("documents");
    std::fs::create_dir(&directory).unwrap();
    for n in 0..40 {
        std::fs::write(directory.join(format!("report-{n:02}.txt")), "content").unwrap();
    }
    let config = OutputConfig {
        physical_size: (1920, 1080),
        ..Default::default()
    };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.path().join("files-stderr.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-files"))
            .arg(&directory)
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("SANKASI_FILES_DEBUG", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    wait(&mut socket, &mut state, |s| {
        s.windows
            .values()
            .any(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some())
    });
    let id: WindowId = state
        .windows
        .values()
        .find(|w| w.app_id == "sankasi-files")
        .unwrap()
        .id;
    assert!(windows::can_maximize(&state.windows[&id]));
    assert!(!windows::fixed_size(&state.windows[&id]));
    assert_eq!(
        sankasi_compositor::window_rules::fixed_width("sankasi-files"),
        None
    );
    if !state.windows[&id].maximized {
        state.pending_maximize_toggle.push(id);
    }
    wait(&mut socket, &mut state, |s| {
        s.windows[&id].maximized && s.windows[&id].client_pixels.as_ref().unwrap().width == 1920
    });
    let maximized = state.windows[&id].geometry;
    let debug = root.path().join(".local/state/sankasi/files-debug.log");
    for (key, view) in [
        (2, "list"),
        (3, "grid"),
        (4, "columns"),
        (2, "list"),
        (3, "grid"),
    ] {
        let before = state.windows[&id].client_seq;
        socket.send_keyboard_key(29, true, Some(id), &mut state); // Ctrl
        socket.send_keyboard_key(key, true, Some(id), &mut state);
        socket.send_keyboard_key(key, false, Some(id), &mut state);
        socket.send_keyboard_key(29, false, Some(id), &mut state);
        wait(&mut socket, &mut state, |s| {
            s.windows[&id].client_seq > before
                && std::fs::read_to_string(&debug)
                    .unwrap_or_default()
                    .lines()
                    .rev()
                    .find(|l| l.contains(" state sidebar_w="))
                    .is_some_and(|l| l.contains(&format!("view={view} ")))
        });
        for _ in 0..20 {
            tick(&mut socket, &mut state);
        }
        assert!(
            state.windows[&id].maximized,
            "switching to {view} must preserve maximization"
        );
        assert_eq!(state.windows[&id].geometry, maximized);
        assert_eq!(
            state.windows[&id].client_pixels.as_ref().unwrap().width,
            1920
        );
        assert!(child.0.try_wait().unwrap().is_none());
        // Restore, drag to half width, and maximize again using real configure/SHM.
        state.pending_maximize_toggle.push(id);
        wait(&mut socket, &mut state, |s| !s.windows[&id].maximized);
        for width in [960, 1280] {
            let origin = state.windows[&id].geometry;
            windows::update_resize(&mut state, id, origin.x + width, origin.y + 720).unwrap();
            state.pending_configure.push((id, width as u32, 720, false));
            wait(&mut socket, &mut state, |s| {
                s.windows[&id].client_pixels.as_ref().unwrap().width == width as u32
            });
            assert_eq!(state.windows[&id].geometry.width, width as u32);
            assert!(windows::can_maximize(&state.windows[&id]), "BL1362: {view} at {width}");
            assert!(!windows::fixed_size(&state.windows[&id]));
        }
        state.pending_maximize_toggle.push(id);
        wait(&mut socket, &mut state, |s| {
            s.windows[&id].maximized && s.windows[&id].client_pixels.as_ref().unwrap().width == 1920
        });
    }
}
