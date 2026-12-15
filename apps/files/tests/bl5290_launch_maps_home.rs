//! BL5290 (defect/10-files, loop #40 VERIFY FAIL): the screen tour's `10-files` capture showed the bare desktop — the Files window never
//! mapped. This test runs the shipped binary the way the tour launches it (no directory argument, so Home; maximized at start; a 2x output
//! like the 3840x2160 capture host) against a real headless compositor socket and requires the window to map, commit its first frame and
//! keep committing. When it does not, the app's own stderr is printed so the panic or stall is named, not guessed.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

static SERIAL: Mutex<()> = Mutex::new(());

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
) -> bool {
    let until = Instant::now() + Duration::from_secs(20);
    while !condition(state) {
        tick(socket, state);
        if Instant::now() >= until {
            return false;
        }
    }
    true
}

/// A home directory with the usual places and a few entries, as on the capture host.
fn home_skeleton(root: &std::path::Path) {
    for place in ["Documents", "Downloads", "Music", "Pictures", "Videos"] {
        std::fs::create_dir_all(root.join(place)).unwrap();
    }
    for n in 0..12 {
        std::fs::write(root.join("Documents").join(format!("note-{n:02}.txt")), "content").unwrap();
    }
    std::fs::write(root.join("Documents").join("a very long file name that the name column must truncate with an ellipsis.txt"), "x").unwrap();
}

struct Session {
    root: tempfile::TempDir,
    _env: Environment,
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    /// the composed screen before Files was launched (wallpaper only)
    baseline: Vec<u8>,
}

fn launch_home(scale: f64) -> Session {
    launch_home_with_state(scale, None, (1920, 1080))
}

/// `saved_state` is the state.json a previous session left behind, as on the capture host.
fn launch_home_with_state(scale: f64, saved_state: Option<&str>, physical: (u32, u32)) -> Session {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let env = Environment(
        ["HOME", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
            .map(|k| (k, sankasi_env::var_os(k)))
            .to_vec(),
    );
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    home_skeleton(root.path());
    if let Some(json) = saved_state {
        let dir = root.path().join(".config/sankasi/files");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("state.json"), json).unwrap();
    }
    let config = OutputConfig {
        physical_size: physical,
        scale,
        ..Default::default()
    };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_off_for_tests();
    let baseline = sankasi_compositor::shell::capture_screenshot(&state).unwrap_or_default();
    // the tour runs `sankasi-files` with no argument: Home, maximized at start
    let child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-files"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("files-stderr.log")).unwrap())
            .spawn()
            .unwrap(),
    );
    Session { root, _env: env, child, socket, state, baseline }
}

impl Session {
    fn stderr(&self) -> String {
        std::fs::read_to_string(self.root.path().join("files-stderr.log")).unwrap_or_default()
    }
    fn files_window(&self) -> Option<WindowId> {
        self.state.windows.values().find(|w| w.app_id == "sankasi-files").map(|w| w.id)
    }
}

#[test]
fn bl5290_the_tour_launch_of_home_maps_and_keeps_drawing_at_2x() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // the capture host's exact output: 3840x2160 at 2x scale (logical 1920x1080)
    let mut s = launch_home_with_state(2.0, None, (3840, 2160));
    let mapped = wait(&mut s.socket, &mut s.state, |st| {
        st.windows
            .values()
            .any(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some())
    });
    assert!(
        mapped,
        "the Files window never committed a frame on the tour's launch path (Home, maximized, 2x).\napp stderr:\n{}",
        s.stderr()
    );
    let id = s.files_window().unwrap();
    assert!(s.state.windows[&id].maximized, "the tour captures the maximized Home list");
    // the window keeps painting: a later commit follows the first (no stall after the first frame)
    let seq = s.state.windows[&id].client_seq;
    let kept = wait(&mut s.socket, &mut s.state, |st| st.windows[&id].client_seq > seq);
    assert!(
        kept,
        "Files committed once and then stopped drawing.\napp stderr:\n{}",
        s.stderr()
    );
    assert!(
        s.child.0.try_wait().unwrap().is_none(),
        "the Files process died after mapping.\napp stderr:\n{}",
        s.stderr()
    );
    // and the window is VISIBLE in the composed screen, not merely committed: the tour's grim
    // capture showed bare desktop, so prove the compositor actually paints Files over the wallpaper.
    for _ in 0..10 {
        tick(&mut s.socket, &mut s.state);
    }
    let shot = sankasi_compositor::shell::capture_screenshot(&s.state).expect("composed screen");
    assert_eq!(shot.len(), s.baseline.len(), "same output size");
    let changed = shot
        .chunks_exact(4)
        .zip(s.baseline.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    let total = shot.len() / 4;
    assert!(
        changed > total / 20,
        "the composed screen barely differs from the bare desktop ({changed}/{total} pixels): the Files window is not visible in it"
    );
}

#[test]
fn bl5290_a_restored_session_on_the_capture_host_still_maps_and_draws() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // the state a prior tour session leaves: Home, list view, a dragged sidebar, maximized geometry
    let saved = r#"{
        "last_folder": "",
        "view_mode": "list",
        "window": { "width": 1920, "height": 1080 },
        "sidebar_w": 240,
        "show_advanced": false,
        "density": "Standard"
    }"#;
    let mut s = launch_home_with_state(2.0, Some(saved), (1920, 1080));
    let mapped = wait(&mut s.socket, &mut s.state, |st| {
        st.windows
            .values()
            .any(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some())
    });
    assert!(
        mapped,
        "Files with a restored session never committed a frame (Home, maximized, 2x).\napp stderr:\n{}",
        s.stderr()
    );
    let id = s.files_window().unwrap();
    let seq = s.state.windows[&id].client_seq;
    let kept = wait(&mut s.socket, &mut s.state, |st| st.windows[&id].client_seq > seq);
    assert!(
        kept,
        "Files with a restored session committed once and then stopped drawing.\napp stderr:\n{}",
        s.stderr()
    );
    assert!(
        s.child.0.try_wait().unwrap().is_none(),
        "the Files process died after mapping with a restored session.\napp stderr:\n{}",
        s.stderr()
    );
}

#[test]
fn bl5290_the_tour_launch_of_home_maps_and_keeps_drawing_at_1x() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = launch_home(1.0);
    let mapped = wait(&mut s.socket, &mut s.state, |st| {
        st.windows
            .values()
            .any(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some())
    });
    assert!(
        mapped,
        "the Files window never committed a frame on the tour's launch path (Home, maximized, 1x).\napp stderr:\n{}",
        s.stderr()
    );
    let id = s.files_window().unwrap();
    let seq = s.state.windows[&id].client_seq;
    let kept = wait(&mut s.socket, &mut s.state, |st| st.windows[&id].client_seq > seq);
    assert!(
        kept,
        "Files committed once and then stopped drawing.\napp stderr:\n{}",
        s.stderr()
    );
    assert!(
        s.child.0.try_wait().unwrap().is_none(),
        "the Files process died after mapping.\napp stderr:\n{}",
        s.stderr()
    );
}
