//! TB10-end-to-end: the real sankasi-top-bar binary must receive configure
//! AND commit a 1920×28 buffer within 1 second of connecting to the test
//! compositor.
//!
//! Regression for the test machine where:
//! - Phase 1: bar logged "entering main loop" but never received configure
//!   (root cause: WaylandSource not wired into calloop event loop).
//! - Phase 2: compositor sent configure but bar never processed it because
//!   the event queue was never dispatched.
//!
//! This test spawns the real binary against a headless 1920×1080 compositor,
//! pumps aggressively, and asserts the bar's stderr contains both
//! "configure received size=1920x28" AND "buffer attached and committed"
//! within 1 second. If configure arrives but no buffer commit follows,
//! the draw path or SHM pool creation is broken.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn native_top_bar_bin() -> PathBuf {
    let st = Command::new(env!("CARGO"))
        .args([
            "build",
            "-j",
            "8",
            "--quiet",
            "-p",
            "sankasi-top-bar-native",
            "--bin",
            "sankasi-top-bar",
        ])
        .current_dir(repo())
        .status()
        .expect("cargo build sankasi-top-bar-native");
    assert!(st.success(), "cargo build sankasi-top-bar-native");
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| repo().join("target"));
    target_dir.join("debug").join("sankasi-top-bar")
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn bar_commits_1920x28_buffer_within_1_second() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tag = format!("tb10-cfg-{}", std::process::id());
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&tag);
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();
    // Set SANKASI_WAYLAND_SOCKET on the TEST PROCESS so bind_with_output
    // creates the socket with a unique name in our isolated rt/ directory.
    // We also pass XDG_RUNTIME_DIR and WAYLAND_DISPLAY explicitly to the
    // child Command so the bar connects to the correct socket regardless of
    // inherited env from previous tests or the parent process.
    let sock_name = format!("wayland-{}", tag);
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    // Verify the socket file actually exists on disk before spawning the bar.
    // If this fails, bind_with_output succeeded but the socket was never created
    // (or was cleaned up), and the bar will connect to a different compositor.
    let sock_path = sock.socket_path().to_path_buf();
    assert!(
        sock_path.exists(),
        "compositor socket {:?} must exist after bind_with_output (XDG_RUNTIME_DIR={:?})",
        sock_path, rt
    );
    // Disable shell filter so the bar can bind layer-shell without a broker.
    sock.shell_filter_off_for_tests();
    let display = sock_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // Spawn the real bar binary with piped stderr.
    let bin = native_top_bar_bin();
    let mut bar_cmd = Command::new(&bin);
    // Pass XDG_RUNTIME_DIR and WAYLAND_DISPLAY explicitly on the child Command
    // (not via std::env::set_var) so the bar connects to the correct socket
    // regardless of what the test process's own env points to.
    bar_cmd
        .env("XDG_RUNTIME_DIR", &rt)
        .env("WAYLAND_DISPLAY", &display)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut bar_child = bar_cmd.spawn().expect("spawn sankasi-top-bar");

    // Drain stderr in a background thread so the pipe buffer never fills.
    let stderr_reader = bar_child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut reader = std::io::BufReader::new(stderr);
            let _ = reader.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).to_string()
        })
    });

    let mut _kill = Kill(bar_child);

    // Pump aggressively (every 2ms) for up to 1 second, checking stderr
    // for both "configure received size=1920x28" AND "buffer attached and committed".
    let t0 = Instant::now();
    let deadline = Duration::from_secs(1);
    let mut configure_seen = false;
    let mut buffer_committed = false;
    #[allow(unused_assignments)] // BL4845 warnings sweep
    let mut stderr_so_far = String::new();

    while t0.elapsed() < deadline && !(configure_seen && buffer_committed) {
        sock.poll_clients(&mut state).unwrap();
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(2));

        // Check if the bar has exited early (connection failure).
        if let Ok(Some(status)) = _kill.0.try_wait() {
            let log = stderr_reader
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            panic!(
                "bar exited with {:?} before configure arrived.\nstderr:\n{}",
                status, log
            );
        }
    }

    // After pumping, kill the bar and collect all stderr output.
    drop(_kill);
    stderr_so_far = stderr_reader
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    configure_seen = stderr_so_far.contains("configure received size=1920x28");
    buffer_committed = stderr_so_far.contains("buffer attached and committed");

    assert!(
        configure_seen && buffer_committed,
        "bar did not complete full lifecycle within {}s.\n\
         configure received: {}\n\
         buffer committed:   {}\n\
         Expected both 'configure received size=1920x28' AND \
         'buffer attached and committed' in stderr.\n\
         If configure arrived but no buffer: WaylandSource is wired but \
         draw path or SHM pool creation is broken.\n\
         If neither: WaylandSource still not dispatching the event queue.\n\
         stderr:\n{}",
        deadline.as_secs(),
        configure_seen,
        buffer_committed,
        stderr_so_far
    );
}