//! BL296: Headless harness — run every Sankasi app binary under the compositor's
//! headless backend, screenshot each window, FAIL on blank/hollow windows.
//!
//! For each app binary (sankasi-files, sankasi-settings, sankasi-terminal,
//! sankasi-store, sankasi-launcher, sankasi-hub, sankasi-welcome,
//! sankasi-notifications):
//!   1. Start a headless compositor with a fresh Wayland socket.
//!   2. Spawn the app binary against that socket.
//!   3. Pump the event loop until a mapped window appears (or timeout).
//!   4. Capture the compositor frame via shell::capture_screenshot.
//!   5. Count unique colours in the window rect; assert >= MIN_UNIQUE_COLOURS.
//!      A blank or hollow window has very few distinct pixel values.
//!
//! Skipped when SANKASI_REAL_APPS is not set (apps may not be installed in CI).
//! When SANKASI_REAL_APPS=1, missing binaries are hard failures.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Minimum number of unique RGBA colours in the window content rect for it to
/// be considered non-blank. A solid-fill window has 1; real UI has hundreds.
const MIN_UNIQUE_COLOURS: usize = 10;

/// Maximum pump iterations (~5 seconds at 16ms) waiting for a mapped window.
const MAX_PUMP_ITERATIONS: u32 = 300;

/// All Sankasi app binaries to test. Each must produce a visible window.
const APP_BINARIES: &[&str] = &[
    "sankasi-files",
    "sankasi-settings",
    "sankasi-terminal",
    "sankasi-store",
    "sankasi-launcher",
    "sankasi-hub",
    "sankasi-welcome",
    "sankasi-notifications",
];

/// Whether real-app tests must fail hard when binaries are missing.
fn real_apps_required() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Check whether a binary exists on PATH or in the cargo target directory.
fn find_binary(name: &str) -> Option<std::path::PathBuf> {
    // Check cargo target/debug first (workspace build artifacts).
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let workspace_root = std::path::Path::new(manifest_dir).parent().unwrap();
    let debug_bin = workspace_root.join("target").join("debug").join(name);
    if debug_bin.exists() {
        return Some(debug_bin);
    }
    // Fall back to PATH.
    which(name)
}

/// Simple `which` implementation: search PATH for an executable.
fn which(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    for dir in path.split(':') {
        let candidate = std::path::Path::new(dir).join(name);
        if candidate.is_file() {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = candidate.metadata() {
                if meta.permissions().mode() & 0o111 != 0 {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Create a headless compositor fixture for BL296 testing.
struct HarnessFixture {
    sock: WaylandSocket,
    state: CompositorState,
    _child: Option<std::process::Child>,
    tmp: std::path::PathBuf,
}

impl HarnessFixture {
    fn new(app_name: &str) -> Self {
        let tmp = std::env::temp_dir().join(format!("bl296-{}-{}", app_name, std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &tmp);

        let sock_name = format!("wayland-bl296-{}-{}", app_name, std::process::id());
        std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);
        // Also set WAYLAND_DISPLAY for apps that use the standard env var.
        std::env::set_var("WAYLAND_DISPLAY", &sock_name);

        let out = OutputConfig {
            name: format!("BL296-{}", app_name.to_uppercase()),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.shell_filter_off_for_tests();

        Self {
            sock,
            state,
            _child: None,
            tmp,
        }
    }

    /// Spawn an app binary against this fixture's Wayland socket.
    fn spawn_app(&mut self, binary: &std::path::Path) {
        let display = self
            .sock
            .socket_path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();

        let child = Command::new(binary)
            .env("WAYLAND_DISPLAY", &display)
            .env("XDG_RUNTIME_DIR", &self.tmp)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect(&format!("failed to spawn {:?}", binary));

        self._child = Some(child);
    }

    /// Pump the compositor event loop until a mapped window or layer-shell surface
    /// appears or timeout. BL299: layer-shell surfaces (e.g. sankasi-hub overlay)
    /// live in state.shell_surfaces, not state.windows.
    fn wait_for_window(&mut self) -> bool {
        for _ in 0..MAX_PUMP_ITERATIONS {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            // Check xdg_toplevel windows.
            let has_window = self
                .state
                .windows
                .values()
                .any(|w| w.geometry.width > 0 && w.geometry.height > 0);
            // BL299: check layer-shell surfaces (hub overlay, top bar, etc.).
            let has_shell_surface = self
                .state
                .shell_surfaces
                .values()
                .any(|s| s.geometry.width > 0 && s.geometry.height > 0 && s.client_drawn);
            if has_window || has_shell_surface {
                return true;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        false
    }

    /// Count unique RGBA colours in the window content rect of the captured frame.
    fn count_unique_colours(frame: &[u8], fw: u32, fh: u32, wx: i32, wy: i32, ww: u32, wh: u32) -> usize {
        let mut colours = HashSet::new();
        let x0 = wx.max(0) as u32;
        let y0 = wy.max(0) as u32;
        let x1 = (x0 + ww).min(fw);
        let y1 = (y0 + wh).min(fh);
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = ((y * fw + x) * 4) as usize;
                if idx + 3 < frame.len() {
                    let r = frame[idx];
                    let g = frame[idx + 1];
                    let b = frame[idx + 2];
                    let a = frame[idx + 3];
                    colours.insert((r, g, b, a));
                }
            }
        }
        colours.len()
    }
}

impl Drop for HarnessFixture {
    fn drop(&mut self) {
        if let Some(ref mut child) = self._child {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Clean up temp dir.
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

#[test]
fn bl296_every_app_renders_non_blank_in_headless_compositor() {
    let required = real_apps_required();
    let mut results: Vec<(String, Result<usize, String>)> = Vec::new();

    for &app_name in APP_BINARIES {
        match find_binary(app_name) {
            Some(binary) => {
                let mut f = HarnessFixture::new(app_name);
                f.spawn_app(&binary);

                if !f.wait_for_window() {
                    results.push((
                        app_name.to_string(),
                        Err("no mapped window appeared within timeout".into()),
                    ));
                    continue;
                }

                // Capture the compositor frame.
                let frame = match shell::capture_screenshot(&f.state) {
                    Ok(f) => f,
                    Err(e) => {
                        results.push((app_name.to_string(), Err(format!("capture failed: {}", e))));
                        continue;
                    }
                };
                let (fw, fh) = f.state.output.render_size();

                // Find the first mapped window or layer-shell surface.
                // BL299: layer-shell surfaces (e.g. sankasi-hub) are in shell_surfaces.
                let win_geom = f
                    .state
                    .windows
                    .values()
                    .find(|w| w.geometry.width > 0 && w.geometry.height > 0)
                    .map(|w| w.geometry)
                    .or_else(|| {
                        f.state
                            .shell_surfaces
                            .values()
                            .find(|s| s.geometry.width > 0 && s.geometry.height > 0 && s.client_drawn)
                            .map(|s| s.geometry)
                    });

                match win_geom {
                    Some(g) => {
                        let unique = HarnessFixture::count_unique_colours(
                            &frame,
                            fw,
                            fh,
                            g.x,
                            g.y,
                            g.width,
                            g.height,
                        );
                        if unique >= MIN_UNIQUE_COLOURS {
                            results.push((app_name.to_string(), Ok(unique)));
                        } else {
                            results.push((
                                app_name.to_string(),
                                Err(format!(
                                    "window is blank/hollow: only {} unique colours (need >= {})",
                                    unique, MIN_UNIQUE_COLOURS
                                )),
                            ));
                        }
                    }
                    None => {
                        results.push((
                            app_name.to_string(),
                            Err("mapped window disappeared before capture".into()),
                        ));
                    }
                }
            }
            None => {
                if required {
                    results.push((
                        app_name.to_string(),
                        Err(format!("binary not found (SANKASI_REAL_APPS=1)")),
                    ));
                } else {
                    // Skip silently when not required.
                    eprintln!("SKIP {}: binary not found", app_name);
                }
            }
        }
    }

    // Print summary.
    let mut failures = Vec::new();
    for (name, result) in &results {
        match result {
            Ok(unique) => eprintln!("PASS {}: {} unique colours", name, unique),
            Err(why) => {
                eprintln!("FAIL {}: {}", name, why);
                failures.push(format!("{}: {}", name, why));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "BL296 headless harness failures:\n{}",
        failures.join("\n")
    );
}
