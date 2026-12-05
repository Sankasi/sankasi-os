//! BL176: Fullscreen video (mpv --fs) covers the top bar; Esc leaves fullscreen.
//!
//! Launches mpv with a test video in fullscreen mode against the headless
//! compositor and verifies:
//! 1. The window enters fullscreen state (ws.fullscreen == true)
//! 2. The window geometry matches the full output size (covers top bar area)
//! 3. Sending Esc key causes the window to leave fullscreen (ws.fullscreen == false)
//!
//! When SANKASI_REAL_APPS=1 and mpv is missing, the test FAILS (not skips).
//! Install with: sudo apt-get install mpv

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Pump the compositor until `done` returns true or timeout elapses.
fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    timeout: Duration,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

const MPV_BIN: &str = "/usr/bin/mpv";
const TEST_VIDEO: &str = "/tmp/bl176_test_video.mp4";

/// Evdev keycode for Escape.
const KEY_ESC: u32 = 1;

fn require_real_apps() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
}

fn setup_headless(tag: &str) -> (String, CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!(
        "sankasi-bl176-{}-{}-{}",
        tag,
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_dir_all(&rt);
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    let socket_name = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    (socket_name, state, sock, rt)
}

/// BL176: mpv --fs enters fullscreen and covers the full output (including top bar area).
#[test]
#[serial]
fn bl176_mpv_fullscreen_covers_top_bar() {
    if !std::path::Path::new(MPV_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install mpv",
                MPV_BIN
            );
        }
        eprintln!("SKIP: {} not found", MPV_BIN);
        return;
    }
    if !std::path::Path::new(TEST_VIDEO).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Generate with: ffmpeg -y -f lavfi -i 'color=c=red:size=320x240:duration=2' \
                 -c:v libx264 -pix_fmt yuv420p /tmp/bl176_test_video.mp4",
                TEST_VIDEO
            );
        }
        eprintln!("SKIP: {} not found", TEST_VIDEO);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("fs");

    let mut child: Child = Command::new(MPV_BIN)
        .args([
            "--fs",
            "--no-config",
            "--no-terminal",
            "--vo=gpu",
            "--gpu-context=wayland",
            "--loop=inf",
            TEST_VIDEO,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn mpv");

    // Wait for mpv to map and enter fullscreen.
    let entered_fs = pump(&mut sock, &mut state, Duration::from_secs(30), |s| {
        s.windows.values().any(|w| w.fullscreen)
    });

    let window_info: Vec<(String, String, bool, (i32, i32, u32, u32))> = state
        .windows
        .values()
        .map(|w| {
            (
                w.app_id.clone(),
                w.title.clone(),
                w.fullscreen,
                (w.geometry.x, w.geometry.y, w.geometry.width, w.geometry.height),
            )
        })
        .collect();

    if !entered_fs {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "mpv did not enter fullscreen within 30s.\n\
             Windows seen: {:?}\n\
             mpv cannot go fullscreen on Sankasi.",
            window_info
        );
    }

    // Verify the fullscreen window covers the full output (geometry starts at 0,0
    // and matches output size). This proves it covers the top bar area.
    let fs_window = state
        .windows
        .values()
        .find(|w| w.fullscreen)
        .expect("fullscreen window disappeared");

    let output_size = state.output.logical_size();

    assert_eq!(
        fs_window.geometry.x, 0,
        "fullscreen window x must be 0 (covering top bar area), got {}",
        fs_window.geometry.x
    );
    assert_eq!(
        fs_window.geometry.y, 0,
        "fullscreen window y must be 0 (covering top bar area), got {}",
        fs_window.geometry.y
    );
    assert_eq!(
        fs_window.geometry.width, output_size.0,
        "fullscreen window width must match output width {}, got {}",
        output_size.0, fs_window.geometry.width
    );
    assert_eq!(
        fs_window.geometry.height, output_size.1,
        "fullscreen window height must match output height {}, got {}",
        output_size.1, fs_window.geometry.height
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&rt);
}

/// BL176: Esc key exits fullscreen in mpv.
#[test]
#[serial]
fn bl176_esc_exits_fullscreen() {
    if !std::path::Path::new(MPV_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install mpv",
                MPV_BIN
            );
        }
        eprintln!("SKIP: {} not found", MPV_BIN);
        return;
    }
    if !std::path::Path::new(TEST_VIDEO).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.",
                TEST_VIDEO
            );
        }
        eprintln!("SKIP: {} not found", TEST_VIDEO);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("esc");

    let mut child: Child = Command::new(MPV_BIN)
        .args([
            "--fs",
            "--no-config",
            "--no-terminal",
            "--vo=gpu",
            "--gpu-context=wayland",
            "--loop=inf",
            TEST_VIDEO,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn mpv");

    // Wait for mpv to enter fullscreen.
    let entered_fs = pump(&mut sock, &mut state, Duration::from_secs(30), |s| {
        s.windows.values().any(|w| w.fullscreen)
    });

    if !entered_fs {
        let _ = child.kill();
        let _ = child.wait();
        panic!("mpv did not enter fullscreen within 30s; cannot test Esc exit");
    }

    // Find the focused fullscreen window to send Esc to.
    let focused_id = state
        .windows
        .iter()
        .find(|(_, w)| w.fullscreen && w.focused)
        .map(|(id, _)| *id)
        .or_else(|| {
            state
                .windows
                .iter()
                .find(|(_, w)| w.fullscreen)
                .map(|(id, _)| *id)
        });

    let target_id = focused_id.expect("must have a fullscreen window to send Esc to");

    // Send Esc press + release to exit fullscreen.
    sock.send_keyboard_key(KEY_ESC, true, Some(target_id), &mut state);
    sock.send_keyboard_key(KEY_ESC, false, Some(target_id), &mut state);

    // Wait for mpv to leave fullscreen.
    let exited_fs = pump(&mut sock, &mut state, Duration::from_secs(10), |s| {
        s.windows
            .get(&target_id)
            .map(|w| !w.fullscreen)
            .unwrap_or(true)
    });

    assert!(
        exited_fs,
        "mpv did not exit fullscreen after Esc key within 10s.\n\
         Window state: {:?}",
        state.windows.get(&target_id).map(|w| (w.fullscreen, w.geometry))
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&rt);
}