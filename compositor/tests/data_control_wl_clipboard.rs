//! BL872: wl-copy and wl-paste (wl-clipboard) work against the compositor with no window.
//!
//! wl-clipboard sets and reads the clipboard through a data-control protocol (ext-data-control-v1, else zwlr_data_control_v1)
//! and, only when the compositor has neither, falls back to making a real surface that takes the keyboard focus to own the
//! selection. Without the protocol that fallback was a maximized, empty "wl-clipboard" window on the desktop (the test machine, 26 Nov).
//! This test runs the real wl-copy and wl-paste binaries against the real compositor socket, and asserts that the text goes
//! through and that no window was ever mapped. Skipped, with a message, where wl-clipboard is not installed.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static ENV: Mutex<()> = Mutex::new(());

fn have(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

struct Desk {
    sock: WaylandSocket,
    state: CompositorState,
    dir: std::path::PathBuf,
    display: std::ffi::OsString,
}

impl Desk {
    fn new(tag: &str) -> Desk {
        let dir = std::env::temp_dir().join(format!("bl872-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let out = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
            ..Default::default()
        };
        let state = CompositorState::new(out.clone());
        let sock = WaylandSocket::bind_with_output(&out).unwrap();
        let display = sock.socket_path().file_name().unwrap().to_owned();
        Desk { sock, state, dir, display }
    }

    fn pump(&mut self, ms: u64) {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    /// Run `cmd` with the compositor serving it until it exits (or 15 s); its stdout and whether it exited cleanly.
    fn run(&mut self, mut cmd: Command, stdin: Option<&str>) -> (String, bool) {
        // wl-copy leaves a copy of itself serving the selection, which holds any pipe it inherited open: its output goes to files
        let log = self.dir.join("child-out");
        let elog = self.dir.join("child-err");
        cmd.env("WAYLAND_DISPLAY", &self.display)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .stdout(std::fs::File::create(&log).unwrap())
            .stderr(std::fs::File::create(&elog).unwrap());
        if stdin.is_some() {
            cmd.stdin(Stdio::piped());
        }
        let mut child = cmd.spawn().expect("spawn");
        if let Some(t) = stdin {
            child.stdin.take().unwrap().write_all(t.as_bytes()).unwrap();
        }
        let t0 = Instant::now();
        loop {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if let Some(st) = child.try_wait().unwrap() {
                let out = std::fs::read_to_string(&log).unwrap_or_default();
                let err = std::fs::read_to_string(&elog).unwrap_or_default();
                if !st.success() {
                    eprintln!("exit {st:?}: {err}");
                }
                return (out, st.success());
            }
            if t0.elapsed() > Duration::from_secs(15) {
                let _ = child.kill();
                return (String::new(), false);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = Command::new("pkill").args(["-f", &format!("wl-copy.*{}", self.dir.display())]).status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn wl_copy_and_wl_paste_work_and_no_window_is_ever_mapped() {
    if !have("wl-copy") || !have("wl-paste") {
        eprintln!("SKIP: wl-clipboard is not installed");
        return;
    }
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = Desk::new("clip");
    // copy: wl-copy takes the text on its standard input, serves it in the background
    let (_, ok) = d.run(Command::new("wl-copy"), Some("clipboard-from-wl-copy"));
    assert!(ok, "wl-copy exits cleanly");
    d.pump(300);
    assert!(d.state.windows.is_empty(), "wl-copy mapped a window: {:?}", d.state.windows.values().map(|w| (&w.app_id, &w.title)).collect::<Vec<_>>());
    // paste
    let mut paste = Command::new("wl-paste");
    paste.arg("--no-newline");
    let (out, ok) = d.run(paste, None);
    assert!(ok, "wl-paste exits cleanly");
    assert_eq!(out, "clipboard-from-wl-copy", "the copied text comes back");
    assert!(d.state.windows.is_empty(), "no window mapped by wl-paste either");
    // a second copy replaces the first
    let (_, ok) = d.run(Command::new("wl-copy"), Some("second"));
    assert!(ok);
    let mut paste = Command::new("wl-paste");
    paste.arg("--no-newline");
    let (out, _) = d.run(paste, None);
    assert_eq!(out, "second");
    // the primary selection too
    let mut cp = Command::new("wl-copy");
    cp.arg("--primary");
    let (_, ok) = d.run(cp, Some("primary-text"));
    assert!(ok);
    let mut pp = Command::new("wl-paste");
    pp.args(["--primary", "--no-newline"]);
    let (out, _) = d.run(pp, None);
    assert_eq!(out, "primary-text");
    // clearing
    let mut clear = Command::new("wl-copy");
    clear.arg("--clear");
    let (_, ok) = d.run(clear, None);
    assert!(ok);
    assert!(d.state.windows.is_empty());
}
