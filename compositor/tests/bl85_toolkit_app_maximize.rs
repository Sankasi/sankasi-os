//! BL85 + Coordinator 13:52: verify our toolkit apps (sankasi-terminal) open
//! maximized with correct app_id and title through the headless compositor.
//!
//! Spawns the real `sankasi-terminal` binary against a headless Wayland socket,
//! pumps the compositor event loop until the window appears, then asserts:
//! 1. The window is maximized (not a small centred window).
//! 2. The app_id is "sankasi-terminal" (not empty or default).
//! 3. The title contains "Terminal" (not "Sankasi OS" fallback).
//!
//! When SANKASI_REAL_APPS=1 is set, missing binary is a hard failure.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// RAII guard that kills the child process on drop.
struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn real_apps_required() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn terminal_binary() -> Option<std::path::PathBuf> {
    // Check CARGO_TARGET_DIR first, then standard target paths.
    if let Ok(td) = std::env::var("CARGO_TARGET_DIR") {
        let p = std::path::PathBuf::from(td).join("release/sankasi-terminal");
        if p.exists() {
            return Some(p);
        }
    }
    for candidate in [
        "/data/cargo-target/release/sankasi-terminal",
        "/data/cargo-target/debug/sankasi-terminal",
    ] {
        let p = std::path::PathBuf::from(candidate);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

#[test]
fn bl85_sankasi_terminal_opens_maximized_with_correct_app_id_and_title() {
    let bin = match terminal_binary() {
        Some(p) => p,
        None => {
            if real_apps_required() {
                panic!(
                    "BL85: sankasi-terminal binary not found. \
                     Build with: cargo build --release -p sankasi-terminal"
                );
            }
            eprintln!("SKIP: sankasi-terminal binary not found");
            return;
        }
    };

    let tmp = std::env::temp_dir().join(format!("bl85-term-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &tmp);

    let out = OutputConfig {
        name: "BL85-HEADLESS".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();

    // Extract display name from socket path (matches BL70 pattern).
    let display = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // Spawn the real sankasi-terminal binary.
    let child = Command::new(&bin)
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn sankasi-terminal");
    let _guard = Kill(child);

    // Pump the compositor event loop until the terminal window appears.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut found_window = false;
    while Instant::now() < deadline {
        sock.poll_clients(&mut state).unwrap();
        sock.answer_inspections(&state);
        std::thread::sleep(Duration::from_millis(50));
        if !state.windows.is_empty() {
            found_window = true;
            break;
        }
    }
    assert!(
        found_window,
        "BL85: sankasi-terminal must create a window within 30 seconds"
    );

    // Give the terminal extra time to commit its first buffer and settle.
    for _ in 0..20 {
        sock.poll_clients(&mut state).unwrap();
        sock.answer_inspections(&state);
        std::thread::sleep(Duration::from_millis(50));
    }

    // Find the terminal window by app_id.
    let term_ws = state
        .windows
        .values()
        .find(|ws| ws.app_id == "sankasi-terminal")
        .expect("BL85: window with app_id 'sankasi-terminal' must exist");

    // BL85 assertion 1: terminal is maximized.
    assert!(
        term_ws.maximized,
        "BL85: sankasi-terminal must open maximized, got geometry {}x{} at ({},{})",
        term_ws.geometry.width,
        term_ws.geometry.height,
        term_ws.geometry.x,
        term_ws.geometry.y
    );

    // BL85 assertion 2: app_id is correct.
    assert_eq!(
        term_ws.app_id, "sankasi-terminal",
        "BL85: app_id must be 'sankasi-terminal'"
    );

    // BL85 assertion 3: title contains "Terminal" (not just "Sankasi OS").
    assert!(
        term_ws.title.to_lowercase().contains("terminal"),
        "BL85: title must contain 'Terminal', got '{}'",
        term_ws.title
    );

    // BL85 assertion 4: maximized geometry fills most of the output.
    // The exact height depends on TOP_BAR_HEIGHT and any dock; accept >= 1000.
    assert!(
        term_ws.geometry.width >= 1900,
        "BL85: maximized width must be >= 1900, got {}",
        term_ws.geometry.width
    );
    assert!(
        term_ws.geometry.height >= 1000,
        "BL85: maximized height must be >= 1000, got {}",
        term_ws.geometry.height
    );
}