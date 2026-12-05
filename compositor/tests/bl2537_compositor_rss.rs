//! BL2537: the resident set of the compositor stays within 180 MB at steady state (4 GB RAM target with 25% headroom).
//! The real compositor binary runs headless (as the BL1195 test starts it) with one real toolkit client window on it; its VmRSS is read from
//! /proc/<pid>/status every 10 s for 5 minutes once the window has painted, and the highest sample must stay within the ceiling.
//! Asserted in release builds (cargo test --release), where the five minutes run in full; a debug build only proves the rig works.
use sankasi_compositor::probe::vm_rss_kb;
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const CEILING_KB: u64 = 180 * 1024;
const CLIENT: &str = "BL2537_CLIENT";

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn client() -> ! {
    let mut window = sankasi_toolkit::window::Window::new(sankasi_toolkit::window::WindowConfig {
        app_id: "bl2537-client".into(),
        ..Default::default()
    })
    .unwrap();
    let (w, h) = window.size();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut frame = sankasi_toolkit::render::Renderer::new(w, h);
    frame.clear(theme.bg);
    window.present(frame.pixels());
    loop {
        window.wait_events_or_fds(&[], 10);
    }
}

#[test]
fn bl2537_compositor_resident_set_stays_within_180_mb_over_five_idle_minutes() {
    if std::env::var(CLIENT).is_ok() {
        client();
    }
    let root = tempfile::tempdir().unwrap();
    for d in ["home", "config", "state", "data", "run", "tmp"] {
        std::fs::create_dir(root.path().join(d)).unwrap();
    }
    let run = root.path().join("run");
    std::fs::set_permissions(&run, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let log = root.path().join("compositor.log");
    let compositor = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"))
            .env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("config"))
            .env("XDG_CONFIG_DIRS", root.path().join("config"))
            .env("XDG_STATE_HOME", root.path().join("state"))
            .env("XDG_DATA_HOME", root.path().join("data"))
            .env("XDG_RUNTIME_DIR", &run)
            .env("TMPDIR", root.path().join("tmp"))
            .env("SANKASI_TEST_OUTPUT", "1920x1080")
            .env("SANKASI_HEADLESS", "1")
            .env("SANKASI_HEADLESS_COMPOSE", "1")
            .env("SANKASI_NO_LIBSEAT", "1")
            .env("SANKASI_NO_XWAYLAND", "1")
            .env("SANKASI_GPU", "0")
            .env("DBUS_SYSTEM_BUS_ADDRESS", format!("unix:path={}/no-system-bus", root.path().display()))
            .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-session-bus", root.path().display()))
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let pid = compositor.0.id();
    let until = Instant::now() + Duration::from_secs(30);
    // A headless compositor's socket is `sankasi-wayland-headless-<pid>` in its TMPDIR.
    let socket = root.path().join("tmp").join(format!("sankasi-wayland-headless-{pid}"));
    while !socket.exists() {
        assert!(Instant::now() < until, "the compositor made no socket: {}", std::fs::read_to_string(&log).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(50));
    }
    let _client = Process(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bl2537_compositor_resident_set_stays_within_180_mb_over_five_idle_minutes", "--test-threads=1"])
            .env(CLIENT, "1")
            .env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("config"))
            .env("XDG_RUNTIME_DIR", &run)
            .env("WAYLAND_DISPLAY", &socket)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // Let the window map and paint before the measurement starts.
    std::thread::sleep(Duration::from_secs(3));
    let (total, every) = if cfg!(debug_assertions) {
        (Duration::from_secs(3), Duration::from_secs(1))
    } else {
        (Duration::from_secs(300), Duration::from_secs(10))
    };
    let (start, mut next) = (Instant::now(), Instant::now());
    let mut samples = Vec::new();
    while start.elapsed() < total {
        if Instant::now() >= next {
            samples.push(vm_rss_kb(pid).unwrap_or_else(|| panic!("the compositor died: {}", std::fs::read_to_string(&log).unwrap_or_default())));
            next += every;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let max = *samples.iter().max().unwrap();
    eprintln!("BL2537 compositor VmRSS max {max} KiB over {} samples (ceiling {CEILING_KB} KiB)", samples.len());
    assert!(samples.len() >= 3, "{samples:?}");
    if !cfg!(debug_assertions) {
        assert!(samples.len() >= 30, "{}", samples.len());
        assert!(max <= CEILING_KB, "compositor resident set {max} KiB exceeds the {CEILING_KB} KiB ceiling: {samples:?}");
    }
}
