//! BL2708: Settings is single-instance. The real Settings binary against an in-process compositor: a second launch (a plain one, then
//! `--panel sound`, then `--panel network`, the way the bar, the launcher and the hooks start it) opens no second window: it hands its
//! request to the first, which switches to that pane (and answers which), and the window is asked to come forward through the activation
//! file the compositor watches. When the first one ends, the next launch opens a window again.
use sankasi_compositor::{state::CompositorState, state::OutputConfig, wayland_socket::WaylandSocket};
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Rig {
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Rig {
    fn new() -> Rig {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("run")).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", root.path().join("run"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let config = OutputConfig { physical_size: (1920, 1080), ..Default::default() };
        let state = CompositorState::new(config.clone());
        let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
        socket.shell_filter_off_for_tests();
        Rig { socket, state, root, _guard: guard }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sankasi-settings"));
        c.args(args)
            .env("HOME", self.root.path())
            .env("XDG_CONFIG_HOME", self.root.path().join(".config"))
            .env("XDG_STATE_HOME", self.root.path().join("state"))
            .env("XDG_RUNTIME_DIR", self.root.path().join("run"))
            .env("WAYLAND_DISPLAY", self.socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            .env_remove("SANKASI_SETTINGS_URL")
            .env_remove("SANKASI_SETTINGS_PANEL")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        c
    }

    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.send_configures(&mut self.state);
        self.socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(5));
    }

    fn windows(&self) -> usize {
        self.state.windows.values().filter(|w| w.app_id == "sankasi-settings").count()
    }

    fn seq(&self) -> u64 {
        self.state.windows.values().filter(|w| w.app_id == "sankasi-settings").map(|w| w.client_seq as u64).max().unwrap_or(0)
    }

    #[track_caller]
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            self.pump();
            assert!(Instant::now() < end, "not reached: {what}");
        }
    }

    /// Run a launch to its end while the compositor keeps serving; its stdout and exit status.
    fn launch(&mut self, args: &[&str]) -> (bool, String, Duration) {
        let start = Instant::now();
        let mut c = self.command(args);
        c.stdout(Stdio::piped());
        let mut child = c.spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if let Some(status) = child.try_wait().unwrap() {
                let mut out = String::new();
                std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut out).unwrap();
                return (status.success(), out, start.elapsed());
            }
            if Instant::now() > end {
                let _ = child.kill();
                panic!("the second launch did not end");
            }
        }
    }
}

fn activation_file(root: &Path) -> std::path::PathBuf {
    root.join("run/sankasi/activate/sankasi-settings")
}

#[test]
fn bl2708_a_second_launch_opens_no_second_window_switches_the_pane_of_the_first_and_brings_it_forward() {
    let mut rig = Rig::new();
    let first = Process(rig.command(&[]).stdout(Stdio::null()).spawn().unwrap());
    rig.until("the first window", |r| r.state.windows.values().any(|w| w.app_id == "sankasi-settings" && w.client_pixels.is_some()));
    rig.until("settled", |r| {
        let s = r.seq();
        for _ in 0..40 {
            r.pump();
        }
        r.seq() == s
    });
    assert_eq!(rig.windows(), 1);
    // a plain second launch (the launcher, the bar's Settings item): no second window, the first is asked to come forward
    let (ok, out, took) = rig.launch(&[]);
    assert!(ok, "{out}");
    assert!(out.starts_with("ok "), "the running Settings answered: {out:?}");
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert!(activation_file(rig.root.path()).exists(), "the compositor is asked to bring the window back");
    std::fs::remove_file(activation_file(rig.root.path())).unwrap();
    // --panel sound: the same window shows the Sound pane
    let before = rig.seq();
    let (ok, out, _) = rig.launch(&["--panel", "sound"]);
    assert!(ok);
    assert_eq!(out.trim(), "ok Sound", "the first Settings switched to Sound and said so");
    rig.until("the window redraws", |r| r.seq() > before);
    assert!(activation_file(rig.root.path()).exists());
    // and again, another pane, the way the bar's Network settings opens it
    std::fs::remove_file(activation_file(rig.root.path())).unwrap();
    let (ok, out, _) = rig.launch(&["--panel", "network"]);
    assert!(ok);
    assert_eq!(out.trim(), "ok Network");
    for _ in 0..60 {
        rig.pump();
    }
    assert_eq!(rig.windows(), 1, "still one Settings window after three more launches");
    drop(first);
    // the first ended: its lock went with it, the next launch is the Settings and opens a window
    for _ in 0..40 {
        rig.pump();
    }
    let _again = Process(rig.command(&["--panel", "sound"]).stdout(Stdio::null()).spawn().unwrap());
    rig.until("a new window", |r| r.state.windows.values().any(|w| w.app_id == "sankasi-settings" && w.client_pixels.is_some()));
}

#[test]
fn bl2708_the_request_the_error_and_notification_hooks_make_is_handed_over_too() {
    let mut rig = Rig::new();
    let _first = Process(rig.command(&[]).stdout(Stdio::null()).spawn().unwrap());
    rig.until("the first window", |r| r.state.windows.values().any(|w| w.app_id == "sankasi-settings" && w.client_pixels.is_some()));
    // the disk-full banner: --panel storage --highlight cleanup; a settings link: --open sankasi-settings://keyboard
    let (ok, out, _) = rig.launch(&["--panel", "storage", "--highlight", "cleanup"]);
    assert!(ok && out.starts_with("ok "), "{out:?}");
    let (ok, out, _) = rig.launch(&["--open", "sankasi-settings://keyboard"]);
    assert!(ok);
    assert_eq!(out.trim(), "ok Keyboard");
    assert_eq!(rig.windows(), 1);
}
