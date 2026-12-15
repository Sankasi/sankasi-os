//! BL9739 (pc5audit/files-wrong-surface, P0): the PC5 audit's files.png showed Microsoft Teams — the launched app's window never came
//! forward, so the capture (and the person) kept the previous app. These tests run the shipped launcher launch path (`spawn_app`, the
//! same function the tiles and Enter use) in a real headless session: another app holds the focus, Files is launched, and its window
//! must take the focus, top the stack, and show its title, sidebar and file listing. The second test covers the already-running case:
//! the activation handoff must reveal the existing Files window instead of leaving the active app in front of it.
use super::*;
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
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

/// The shipped app binaries, built into this test's own target directory (the same pattern the Settings session tests use for the bar).
fn app_binary(package: &str, bin: &str) -> std::path::PathBuf {
    static BINS: OnceLock<Mutex<std::collections::HashMap<String, std::path::PathBuf>>> = OnceLock::new();
    let map = BINS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut map = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = map.get(bin) {
        return p.clone();
    }
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let exe = std::env::current_exe().unwrap();
    let target = exe.parent().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    let p = target.join("debug").join(bin);
    // a binary newer than the app's own source is already current: use it without taking the
    // shared build lock (on a busy builder that lock can be held for many minutes)
    let src = root.join("apps").join(package.trim_start_matches("sankasi-")).join("src/main.rs");
    let fresh = |bin: &std::path::Path, src: &std::path::Path| {
        match (bin.metadata(), src.metadata()) {
            (Ok(b), Ok(s)) => b.modified().ok() >= s.modified().ok(),
            _ => false,
        }
    };
    if p.exists() && fresh(&p, &src) {
        map.insert(bin.to_string(), p.clone());
        return p;
    }
    let mut child = Command::new(env!("CARGO"))
        .args(["build", "-q", "-p", package, "--bin", bin, "--target-dir"])
        .arg(&target)
        .current_dir(&root)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("run cargo");
    let until = Instant::now() + Duration::from_secs(240);
    loop {
        match child.try_wait().expect("wait cargo") {
            Some(status) => {
                assert!(status.success(), "cargo build {package}");
                break;
            }
            None if Instant::now() >= until => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("cargo build {package} did not finish in 240 s (shared build lock contended)");
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    map.insert(bin.to_string(), p.clone());
    p
}

struct Session {
    root: tempfile::TempDir,
    _env: Environment,
    socket: WaylandSocket,
    state: CompositorState,
    children: Vec<Process>,
}

impl Session {
    fn new() -> Session {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            [
                "HOME",
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_DATA_DIRS",
                "XDG_RUNTIME_DIR",
                "WAYLAND_DISPLAY",
                "DBUS_SESSION_BUS_ADDRESS",
                "SANKASI_NO_XWAYLAND",
            ]
            .map(|k| (k, std::env::var_os(k)))
            .to_vec(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join(".local/share"));
        std::env::set_var("XDG_DATA_DIRS", root.path().join("share"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        // a home with places and entries, so the listing has rows to show
        for place in ["Documents", "Downloads", "Music", "Pictures", "Videos"] {
            std::fs::create_dir_all(root.path().join(place)).unwrap();
        }
        for n in 0..12 {
            std::fs::write(root.path().join("Documents").join(format!("note-{n:02}.txt")), "content").unwrap();
        }
        // the shipped .desktop the launcher resolves: Exec is the real Files binary
        let apps = root.path().join(".local/share/applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            apps.join("sankasi-files.desktop"),
            format!("[Desktop Entry]\nName=Files\nExec={}\n", app_binary("sankasi-files", "sankasi-files").display()),
        )
        .unwrap();
        let config = OutputConfig { physical_size: (1920, 1080), ..Default::default() };
        let mut state = CompositorState::new(config.clone());
        state.display_modes.reduced_motion = true;
        let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
        socket.shell_filter_off_for_tests();
        // spawn_app's child inherits the process environment, as on the real session
        std::env::set_var("WAYLAND_DISPLAY", socket.socket_path());
        Session { root, _env: env, socket, state, children: vec![] }
    }

    fn tick(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.apply_maximize_toggles(&mut self.state);
        self.socket.apply_snaps(&mut self.state);
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        // the main loop's activation-request drain (compositor/src/main.rs), same functions and directory
        let dir = self.root.path().join("runtime/sankasi/activate");
        let requests = windows::take_activation_requests(&dir);
        if !requests.is_empty() {
            let (found, _) = windows::apply_activation_requests(&mut self.state, &requests);
            if found.iter().any(|(_, f)| *f) {
                self.state.wayland_dirty = true;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    fn wait(&mut self, condition: impl Fn(&CompositorState) -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(30);
        while !condition(&self.state) {
            self.tick();
            if Instant::now() >= until {
                return false;
            }
        }
        true
    }

    fn spawn(&mut self, bin: &str, package: &str) {
        let child = Command::new(app_binary(package, bin))
            .env("WAYLAND_DISPLAY", self.socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(self.root.path().join(format!("{bin}-stderr.log"))).unwrap())
            .spawn()
            .unwrap();
        self.children.push(Process(child));
    }

    fn window_of(&self, app_id: &str) -> Option<WindowId> {
        self.state.windows.values().find(|w| w.app_id == app_id).map(|w| w.id)
    }

    fn stderr_of(&self, bin: &str) -> String {
        std::fs::read_to_string(self.root.path().join(format!("{bin}-stderr.log"))).unwrap_or_default()
    }
}

/// Distinct colours in a region of a client buffer: ink, not one flat fill.
fn distinct(px: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut s = std::collections::HashSet::new();
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            s.insert([px[i], px[i + 1], px[i + 2], px[i + 3]]);
        }
    }
    s.len()
}

#[test]
fn bl9739_launching_files_from_another_app_focuses_and_shows_its_interface() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = Session::new();
    // another app holds the focus first, as Teams did on PC5
    s.spawn("sankasi-settings", "sankasi-settings");
    assert!(
        s.wait(|st| st.windows.values().any(|w| w.app_id == "sankasi-settings" && w.client_pixels.is_some())
            && st.focused_window.is_some()),
        "Settings never mapped.\n{}",
        s.stderr_of("sankasi-settings")
    );
    let settings = s.window_of("sankasi-settings").unwrap();
    assert_eq!(s.state.focused_window, Some(settings));
    let baseline = sankasi_compositor::shell::capture_screenshot(&s.state).unwrap_or_default();
    // the shipped launcher launch path: resolves the .desktop Exec, spawns, hands off activation
    spawn_app("sankasi-files");
    assert!(
        s.wait(|st| st.windows.values().any(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some())),
        "Files never mapped after the launcher launched it from another app.\n{}",
        s.stderr_of("sankasi-files")
    );
    let files = s.window_of("sankasi-files").unwrap();
    // its own window takes the focus and tops the stack, above the app that was active
    assert_eq!(s.state.focused_window, Some(files), "the launched Files window must take the focus");
    assert_eq!(
        windows::stacking_order(&s.state).last().copied(),
        Some(files),
        "the launched Files window must be raised above the active app"
    );
    assert_eq!(s.state.windows[&files].title, "Files - Sankasi OS");
    // the listing arrives asynchronously: wait until the file rows carry ink in the window's buffer
    let listing_drawn = s.wait(|st| {
        st.windows.get(&files).and_then(|w| w.client_pixels.as_ref()).is_some_and(|buf| {
            distinct(&buf.pixels, buf.width, 400, 200, 1200.min(buf.width), 800.min(buf.height)) > 4
        })
    });
    assert!(listing_drawn, "the file listing is drawn");
    // and the interface is visible in the composed screen, not hidden behind the previous app:
    // the sidebar frost is composited (vibrancy), so judge the sidebar where a capture sees it
    for _ in 0..10 {
        s.tick();
    }
    let shot = sankasi_compositor::shell::capture_screenshot(&s.state).expect("composed screen");
    let changed = shot.chunks_exact(4).zip(baseline.chunks_exact(4)).filter(|(a, b)| a != b).count();
    assert!(changed > shot.len() / 4 / 20, "Files must be visible in the composed screen ({changed} pixels changed)");
    let region_changed = |x0: u32, y0: u32, x1: u32, y1: u32| {
        let mut n = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * 1920 + x) * 4) as usize;
                if shot[i..i + 4] != baseline[i..i + 4] {
                    n += 1;
                }
            }
        }
        n
    };
    assert!(distinct(&shot, 1920, 20, 100, 200, 600) > 8, "the sidebar is visible in the composed screen");
    assert!(region_changed(400, 200, 1200, 800) > 500, "the file listing shows, not the previous app's content");
}

#[test]
fn bl9739_the_launch_handoff_reveals_an_already_running_files_window() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = Session::new();
    s.spawn("sankasi-files", "sankasi-files");
    assert!(
        s.wait(|st| st.windows.values().any(|w| w.app_id == "sankasi-files" && w.client_pixels.is_some())),
        "Files never mapped.\n{}",
        s.stderr_of("sankasi-files")
    );
    let files = s.window_of("sankasi-files").unwrap();
    // another app takes the focus and covers it
    s.spawn("sankasi-settings", "sankasi-settings");
    assert!(
        s.wait(|st| st.focused_window.is_some() && st.focused_window != Some(files)),
        "Settings never took the focus.\n{}",
        s.stderr_of("sankasi-settings")
    );
    // launching Files again from the launcher must bring the existing window forward
    spawn_app("sankasi-files");
    let dir = s.root.path().join("runtime/sankasi/activate");
    let requests = windows::take_activation_requests(&dir);
    assert!(requests.iter().any(|r| r == "sankasi-files"), "the launcher must hand the launch to the activation path");
    let (found, focused) = windows::apply_activation_requests(&mut s.state, &requests);
    assert!(found.iter().any(|(id, f)| id == "sankasi-files" && *f), "the request must find the running Files window");
    assert_eq!(focused, Some(files));
    assert_eq!(s.state.focused_window, Some(files), "the existing Files window must be focused again");
    assert_eq!(windows::stacking_order(&s.state).last().copied(), Some(files), "and raised above the active app");
}
