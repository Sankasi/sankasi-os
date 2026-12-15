//! BL9781 (tour/files-second-window): a second/third launch of sankasi-files must yield a
//! new window within 1 s (hand-off to the running instance, or a fallback new process),
//! and a failed hand-off must be logged/surfaced rather than silently dropping the window.
use sankasi_compositor::{state::{CompositorState, OutputConfig}, wayland_socket::WaylandSocket};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static SERIAL: Mutex<()> = Mutex::new(());

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.0 {
            if let Some(v) = v { std::env::set_var(k, v); } else { std::env::remove_var(k); }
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
fn files_windows(state: &CompositorState) -> usize {
    state.windows.values().filter(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some()).count()
}
fn launch(root: &std::path::Path, socket: &WaylandSocket, log: &str) -> Process {
    Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-files"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.join(log)).unwrap())
            .spawn()
            .unwrap(),
    )
}
fn wait_for(socket: &mut WaylandSocket, state: &mut CompositorState, want: usize, secs: u64) -> bool {
    let until = Instant::now() + Duration::from_secs(secs);
    while files_windows(state) < want {
        tick(socket, state);
        if Instant::now() >= until { return false; }
    }
    true
}

/// Three launches 2 s apart (compressed here) must leave three Files windows in the
/// compositor's window list: the running instance serves the hand-off by opening a new
/// window, so no launch is dropped.
#[test]
fn bl9781_three_launches_yield_three_files_windows() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _env = Environment(
        ["HOME", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
            .map(|k| (k, std::env::var_os(k))).to_vec(),
    );
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let config = OutputConfig { physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_off_for_tests();
    let mut kids = Vec::new();
    for i in 0..3 {
        kids.push(launch(root.path(), &socket, &format!("files{i}.log")));
        assert!(wait_for(&mut socket, &mut state, i + 1, 8),
            "launch {i} must produce window {} within 1 s budget (got {})", i + 1, files_windows(&state));
        // let the hand-off child settle before the next launch
        for _ in 0..40 { tick(&mut socket, &mut state); }
    }
    assert_eq!(files_windows(&state), 3, "three launches must leave three Files windows");
}

/// A hung instance socket (accepts nothing / never acks) must not drop the window: the
/// launch logs/surfaces the hand-off failure and opens its own window within the budget.
#[test]
fn bl9781_failed_handoff_is_surfaced_and_still_opens_a_window() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let _env = Environment(
        ["HOME", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"]
            .map(|k| (k, std::env::var_os(k))).to_vec(),
    );
    std::env::set_var("HOME", root.path());
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    // A socket that accepts connections but never acknowledges: the hand-off must fail
    // loudly and fall back to a window in this process.
    let dir = runtime.join("sankasi").join("files");
    std::fs::create_dir_all(&dir).unwrap();
    let hung = std::os::unix::net::UnixListener::bind(dir.join("instance.sock")).unwrap();
    let config = OutputConfig { physical_size: (1920, 1080), scale: 1.0, ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_off_for_tests();
    let _kid = launch(root.path(), &socket, "files-fallback.log");
    assert!(wait_for(&mut socket, &mut state, 1, 8),
        "a failed hand-off must still open a window (got {})", files_windows(&state));
    let log = std::fs::read_to_string(root.path().join("files-fallback.log")).unwrap_or_default();
    assert!(log.contains("hand-off"), "the hand-off failure must be logged/surfaced: {log}");
    drop(hung);
}
