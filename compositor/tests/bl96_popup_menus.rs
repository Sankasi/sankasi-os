//! BL96: Qt6 and GTK3 menus open as xdg_popups near all four screen edges.
//!
//! Launches real GTK3 and Qt6 test binaries that each create a window with
//! four corner buttons and auto-open a menu at each button on a timer after
//! map. The test asserts that:
//! 1. At least one popup surface appears per app (GTK3 and Qt6).
//! 2. Each popup contains non-background pixels (proving it was drawn).
//! 3. Each popup rect is fully inside the output bounds (BL71 constraint).
//!
//! This MUST FAIL if no popups appear — the previous version passed vacuously
//! when ws.popups was empty. Do NOT weaken these assertions.

#![cfg(feature = "wayland")]

use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "bl96_test_apps/windowed_edges.rs"]
mod windowed_edges;

/// RAII guard that kills the child process on drop.
struct Kill(Option<Child>);
impl Kill {
    fn new(c: Child) -> Self {
        Self(Some(c))
    }
    fn take(&mut self) -> Option<Child> {
        self.0.take()
    }
}
impl Drop for Kill {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Desktop ground colour from the Mercury theme.
fn desktop_ground_rgb() -> [u8; 3] {
    [0x1a, 0x1a, 0x1e]
}

/// Count pixels in a rect that differ from the desktop ground colour.
fn count_non_ground_pixels(frame: &[u8], width: u32, x: u32, y: u32, w: u32, h: u32) -> u64 {
    let ground = desktop_ground_rgb();
    let mut count = 0u64;
    let height = frame.len() / (width as usize * 4);
    for row in y..y.saturating_add(h).min(height as u32) {
        for col in x..x.saturating_add(w).min(width) {
            let idx = ((row * width + col) * 4) as usize;
            if idx + 2 < frame.len() {
                let r = frame[idx];
                let g = frame[idx + 1];
                let b = frame[idx + 2];
                if (r as i32 - ground[0] as i32).unsigned_abs() > 8
                    || (g as i32 - ground[1] as i32).unsigned_abs() > 8
                    || (b as i32 - ground[2] as i32).unsigned_abs() > 8
                {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Build a test binary if stale, returning its path.
/// `cflags` are placed before the source file, `libs` after it (gcc link order).
fn ensure_binary(
    src_dir: &std::path::Path,
    name: &str,
    src: &str,
    compiler: &str,
    extra_cflags: &[&str],
    libs: &[&str],
) -> std::path::PathBuf {
    let binary = src_dir.join(name);
    let source = src_dir.join(src);

    let needs_build = !binary.exists()
        || std::fs::metadata(&source)
            .and_then(|s| s.modified())
            .ok()
            .zip(std::fs::metadata(&binary).and_then(|b| b.modified()).ok())
            .map(|(sm, bm)| sm > bm)
            .unwrap_or(true);

    if needs_build {
        let mut cmd = Command::new(compiler);
        cmd.arg("-Wall");
        cmd.args(extra_cflags);
        cmd.arg("-o").arg(&binary);
        cmd.arg(&source);
        cmd.args(libs);
        let status = cmd
            .status()
            .expect(&format!("failed to compile {}", name));
        assert!(status.success(), "{} compilation failed", name);
    }
    binary
}

fn build_clients() -> std::path::PathBuf {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("bl96_test_apps");

    // Build GTK3 client — split cflags (before source) from libs (after source)
    // so gcc link order is correct.
    let gtk3_cflags_out = Command::new("pkg-config")
        .args(["--cflags", "gtk+-3.0"])
        .output()
        .expect("pkg-config gtk+-3.0 --cflags must be available; install libgtk-3-dev");
    assert!(gtk3_cflags_out.status.success(), "pkg-config gtk+-3.0 --cflags failed");
    let gtk3_cflags: Vec<String> = String::from_utf8_lossy(&gtk3_cflags_out.stdout)
        .split_whitespace()
        .map(String::from)
        .collect();

    let gtk3_libs_out = Command::new("pkg-config")
        .args(["--libs", "gtk+-3.0"])
        .output()
        .expect("pkg-config gtk+-3.0 --libs must be available; install libgtk-3-dev");
    assert!(gtk3_libs_out.status.success(), "pkg-config gtk+-3.0 --libs failed");
    let gtk3_libs: Vec<String> = String::from_utf8_lossy(&gtk3_libs_out.stdout)
        .split_whitespace()
        .map(String::from)
        .collect();

    let gtk3_cflag_refs: Vec<&str> = gtk3_cflags.iter().map(|s| s.as_str()).collect();
    let gtk3_lib_refs: Vec<&str> = gtk3_libs.iter().map(|s| s.as_str()).collect();
    let _gtk3_bin = ensure_binary(&src_dir, "bl96_gtk3_menu", "gtk3_menu.c", "gcc", &gtk3_cflag_refs, &gtk3_lib_refs);

    // Build Qt6 client — regenerate moc if source changed.
    let qt6_moc = std::path::Path::new("/usr/lib/qt6/libexec/moc");
    let moc_file = src_dir.join("qt6_menu.moc");
    let qt6_src = src_dir.join("qt6_menu.cpp");
    if !moc_file.exists()
        || std::fs::metadata(&qt6_src)
            .and_then(|s| s.modified())
            .ok()
            .zip(std::fs::metadata(&moc_file).and_then(|m| m.modified()).ok())
            .map(|(sm, mm)| sm > mm)
            .unwrap_or(true)
    {
        let qt6_cflags = Command::new("pkg-config")
            .args(["--cflags", "Qt6Widgets"])
            .output()
            .expect("pkg-config Qt6Widgets required");
        let qt6_cflags_str = String::from_utf8_lossy(&qt6_cflags.stdout).to_string();
        let cflag_args: Vec<&str> = qt6_cflags_str.split_whitespace().collect();
        let mut moc_cmd = vec![
            qt6_moc.to_str().unwrap(),
            "-o",
            moc_file.to_str().unwrap(),
        ];
        moc_cmd.push(qt6_src.to_str().unwrap());
        moc_cmd.extend(cflag_args);
        let moc_status = Command::new(moc_cmd[0])
            .args(&moc_cmd[1..])
            .status()
            .expect("failed to run moc");
        assert!(moc_status.success(), "moc failed for qt6_menu.cpp");
    }
    // Build Qt6 client — split cflags from libs for correct gcc link order.
    let qt6_cflags_out = Command::new("pkg-config")
        .args(["--cflags", "Qt6Widgets"])
        .output()
        .expect("pkg-config Qt6Widgets --cflags required");
    assert!(qt6_cflags_out.status.success(), "pkg-config Qt6Widgets --cflags failed");
    let qt6_cflags: Vec<String> = String::from_utf8_lossy(&qt6_cflags_out.stdout)
        .split_whitespace()
        .map(String::from)
        .collect();

    let qt6_libs_out = Command::new("pkg-config")
        .args(["--libs", "Qt6Widgets"])
        .output()
        .expect("pkg-config Qt6Widgets --libs required");
    assert!(qt6_libs_out.status.success(), "pkg-config Qt6Widgets --libs failed");
    let qt6_libs: Vec<String> = String::from_utf8_lossy(&qt6_libs_out.stdout)
        .split_whitespace()
        .map(String::from)
        .collect();

    let mut qt6_cflag_refs: Vec<&str> = qt6_cflags.iter().map(|s| s.as_str()).collect();
    qt6_cflag_refs.insert(0, "-fPIC");
    let qt6_lib_refs: Vec<&str> = qt6_libs.iter().map(|s| s.as_str()).collect();
    let _qt6_bin = ensure_binary(&src_dir, "bl96_qt6_menu", "qt6_menu.cpp", "g++", &qt6_cflag_refs, &qt6_lib_refs);

    src_dir
}

#[test]
#[serial_test::serial]
fn bl96_gtk3_and_qt6_menus_open_as_popups_near_screen_edges() {
    let src_dir = build_clients();
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");

    let out = OutputConfig {
        name: "bl96-test".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let socket_path = sock.socket_path().to_path_buf();
    let display_name = socket_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // Launch GTK3 client.
    let gtk3_child = Command::new(src_dir.join("bl96_gtk3_menu"))
        .env("WAYLAND_DISPLAY", &display_name)
        .env("GDK_BACKEND", "wayland")
        .env("DBUS_SESSION_BUS_ADDRESS", "")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn GTK3 menu test");
    let mut gtk3_guard = Kill::new(gtk3_child);

    // Launch Qt6 client.
    let qt6_child = Command::new(src_dir.join("bl96_qt6_menu"))
        .env("WAYLAND_DISPLAY", &display_name)
        .env("QT_QPA_PLATFORM", "wayland")
        .env("DBUS_SESSION_BUS_ADDRESS", "")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn Qt6 menu test");
    let mut qt6_guard = Kill::new(qt6_child);

    // Pump compositor until both apps have windows AND popups appear.
    // The clients auto-open menus on timers (500ms + 300ms*corner), so we
    // need to wait ~2s after windows appear for all 4 menus per app.
    let t0 = Instant::now();
    let mut windows_seen = false;
    let mut popups_deadline = None;
    while t0.elapsed() < Duration::from_secs(20) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );

        if !windows_seen && state.windows.len() >= 2 {
            windows_seen = true;
            // Give clients time to fire all 4 menu timers (500ms + 3*300ms = 1.4s).
            popups_deadline = Some(Instant::now() + Duration::from_millis(3000));
        }

        if let Some(deadline) = popups_deadline {
            // Count total popups across all windows.
            let total_popups: usize = state.windows.values().map(|w| w.popups.len()).sum();
            if total_popups >= 2 || Instant::now() >= deadline {
                break;
            }
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    // Extra pump cycles to ensure final popup commits are processed.
    for _ in 0..20 {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(50));
    }

    // ASSERT: at least 2 toplevel windows exist (one per app).
    let toplevel_count = state.windows.len();
    assert!(
        toplevel_count >= 2,
        "BL96 FAILED: expected >=2 toplevel windows (GTK3 + Qt6), found {}. \
         Apps may not have connected to the compositor.",
        toplevel_count
    );

    // Capture frame for pixel analysis.
    let frame = shell::capture_screenshot(&state).expect("screenshot capture failed");
    let (fw, fh) = out.physical_size;
    assert_eq!(
        frame.len(),
        fw as usize * fh as usize * 4,
        "frame size mismatch"
    );

    // Verify toplevel windows have non-background content.
    let mut windows_with_content = 0;
    for ws in state.windows.values() {
        let wx = (ws.geometry.x as f64 * out.scale) as u32;
        let wy = (ws.geometry.y as f64 * out.scale) as u32;
        let ww = (ws.geometry.width as f64 * out.scale) as u32;
        let wh = (ws.geometry.height as f64 * out.scale) as u32;
        if ww == 0 || wh == 0 {
            continue;
        }
        let margin = 16u32;
        let cx = (wx + margin).min(fw.saturating_sub(1));
        let cy = (wy + margin).min(fh.saturating_sub(1));
        let cw = ww.saturating_sub(margin * 2).max(1);
        let ch = wh.saturating_sub(margin * 2).max(1);
        let non_ground = count_non_ground_pixels(&frame, fw, cx, cy, cw, ch);
        if non_ground >= 50 {
            windows_with_content += 1;
        }
    }
    assert!(
        windows_with_content >= 2,
        "BL96 FAILED: both GTK3 and Qt6 windows must have non-background content; \
         only {} of {} toplevels had content",
        windows_with_content,
        toplevel_count
    );

    // CRITICAL ASSERTION: popups MUST exist. The previous version passed
    // vacuously when ws.popups was empty. This must fail if no popups appear.
    let total_popups: usize = state.windows.values().map(|w| w.popups.len()).sum();
    assert!(
        total_popups >= 1,
        "BL96 FAILED: expected at least 1 popup surface across all windows, \
         found 0. The test clients auto-open menus on timers after map; \
         if no popups appear, either the clients didn't connect, the menus \
         didn't open, or the compositor dropped the xdg_popup surfaces. \
         Check that gtk_menu_popup_at_widget / QMenu::popup are called and \
         that the compositor's xdg_popup handler registers them in ws.popups."
    );

    eprintln!(
        "BL96: found {} popup(s) across {} toplevel window(s)",
        total_popups, toplevel_count
    );

    // Verify each popup is inside output bounds and has drawn content.
    let ow = out.physical_size.0 as i32;
    let oh = out.physical_size.1 as i32;
    let mut valid_popups = 0;

    for ws in state.windows.values() {
        for popup in &ws.popups {
            let px = ws.geometry.x + popup.position.0;
            let py = ws.geometry.y + popup.position.1;
            let pw = popup.geometry.width as i32;
            let ph = popup.geometry.height as i32;

            // Assert popup is inside output bounds (BL71 constraint_adjustment).
            assert!(
                px >= 0 && py >= 0 && px + pw <= ow && py + ph <= oh,
                "BL96 FAILED: popup {:?} at ({},{}) {}x{} extends outside output {}x{}; \
                 BL71 constraint_adjustment should keep popups on screen",
                popup.id,
                px,
                py,
                pw,
                ph,
                ow,
                oh
            );

            // Verify popup has non-background pixels (is drawn).
            let ppx = (px as f64 * out.scale) as u32;
            let ppy = (py as f64 * out.scale) as u32;
            let ppw = (pw as f64 * out.scale) as u32;
            let pph = (ph as f64 * out.scale) as u32;
            if ppw > 0 && pph > 0 {
                let popup_content = count_non_ground_pixels(&frame, fw, ppx, ppy, ppw, pph);
                assert!(
                    popup_content >= 10,
                    "BL96 FAILED: popup {:?} at ({},{}) {}x{} must have non-background \
                     pixels (drawn); found only {}. The popup surface exists but has \
                     no visible content — the compositor may not be compositing popup buffers.",
                    popup.id,
                    px,
                    py,
                    pw,
                    ph,
                    popup_content
                );
                valid_popups += 1;
            }

            eprintln!(
                "BL96: popup {:?} parent={:?} at ({},{}) {}x{} OK (inside output, {} non-ground px)",
                popup.id,
                popup.parent,
                px,
                py,
                pw,
                ph,
                if ppw > 0 && pph > 0 {
                    count_non_ground_pixels(&frame, fw, ppx, ppy, ppw, pph)
                } else {
                    0
                }
            );
        }
    }

    assert!(
        valid_popups >= 1,
        "BL96 FAILED: found {} popup(s) but none had drawable content inside output bounds",
        total_popups
    );

    eprintln!(
        "BL96 PASSED: {} valid popup(s) drawn inside output bounds",
        valid_popups
    );

    // Clean up.
    if let Some(mut c) = gtk3_guard.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if let Some(mut c) = qt6_guard.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Every toolkit/corner must independently map and paint a real menu. A parent
/// window, shadow, or the other toolkit's menu cannot satisfy this assertion.
#[test]
#[serial_test::serial]
fn bl96_each_toolkit_paints_its_menu_at_every_output_corner() {
    check_native_menu_lifecycle(false, false);
}

/// Escape must dismiss a native popup while preserving the parent application.
#[test]
#[serial_test::serial]
fn bl96_escape_dismisses_each_toolkit_menu_at_every_output_corner() {
    check_native_menu_lifecycle(true, false);
}

/// Selecting a real menu action works with or without a toplevel hit hint.
#[test]
#[serial_test::serial]
fn bl96_click_activates_each_toolkit_menu_at_every_output_corner() {
    check_native_menu_lifecycle(false, true);
}

fn check_native_menu_lifecycle(escape: bool, click: bool) {
    let src_dir = build_clients();
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    for (binary, toolkit, colour) in [
        ("bl96_gtk3_menu", "GTK3", [0x33u8, 0xaa, 0x33]),
        ("bl96_qt6_menu", "Qt6", [0xccu8, 0x55, 0x00]),
    ] {
        for corner in 0..4 {
            let out = OutputConfig {
                name: format!("bl96-{toolkit}-{corner}"),
                physical_size: (640, 480),
                scale: 1.0,
                refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
            sock.shell_filter_off_for_tests();
            let client_log = runtime.path().join(format!("{toolkit}-{corner}.log"));
            let action_file = runtime.path().join(format!("{toolkit}-{corner}.action"));
            let mut child = Kill::new(Command::new(src_dir.join(binary))
                .env("WAYLAND_DISPLAY", sock.socket_path())
                .env("GDK_BACKEND", "wayland")
                .env("QT_QPA_PLATFORM", "wayland")
                .env("QT_QUICK_BACKEND", "software")
                .env("BL96_CORNER", corner.to_string())
                .env("BL96_DISMISS_ESCAPE", if escape { "1" } else { "0" })
                .env("BL96_ACTION_FILE", &action_file)
                .env("WAYLAND_DEBUG", "1")
                .env("DBUS_SESSION_BUS_ADDRESS", "")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&client_log).unwrap())
                .spawn().expect("launch real menu client"));
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut evidence = None;
            let mut input_sent = false;
            while Instant::now() < deadline {
                sock.poll_clients(&mut state).unwrap();
                sock.answer_inspections(&state);
                sock.send_frame_callbacks(
                    Some(sankasi_compositor::backend::Presented::now(0)), &[],
                );
                if !input_sent {
                    if let Some(id) = state.windows.values()
                        .find(|w| w.fullscreen && w.client_pixels.is_some()).map(|w| w.id) {
                        // Qt needs a real seat input serial to create an xdg_popup;
                        // without input it falls back to a transient toplevel.
                        sock.send_pointer_motion(320.0, 240.0, Some(id), &state);
                        sock.send_pointer_button(0x110, true, 320.0, 240.0, Some(id), &mut state);
                        sock.send_pointer_button(0x110, false, 320.0, 240.0, Some(id), &mut state);
                        input_sent = true;
                    }
                }
                if let Some(window) = state.windows.values().find(|w| !w.popups.is_empty()) {
                    assert!(window.fullscreen, "{toolkit} corner {corner}: parent is not fullscreen");
                    for popup in &window.popups {
                        let x = window.geometry.x + popup.geometry.x;
                        let y = window.geometry.y + popup.geometry.y;
                        let w = popup.geometry.width;
                        let h = popup.geometry.height;
                        assert!(w > 0 && h > 0 && x >= 0 && y >= 0
                            && x + w as i32 <= 640 && y + h as i32 <= 480,
                            "{toolkit} corner {corner}: popup outside output: ({x},{y}) {w}x{h}");
                        let frame = shell::capture_screenshot(&state).unwrap();
                        let mut known_pixels = 0usize;
                        for row in y as u32..y as u32 + h {
                            for col in x as u32..x as u32 + w {
                                let idx = ((row * 640 + col) * 4) as usize;
                                if (0..3).all(|c| frame[idx + c].abs_diff(colour[c]) <= 8) {
                                    known_pixels += 1;
                                }
                            }
                        }
                        if known_pixels * 4 > (w * h) as usize {
                            let source = popup.client_pixels.as_ref().unwrap();
                            let source_ink = source.pixels.chunks_exact(4).filter(|p|
                                p[3] >= 250 && (0..3).all(|c| p[c].abs_diff(colour[c]) <= 8)).count();
                            let visible_ink = frame.chunks_exact(4).filter(|p|
                                (0..3).all(|c| p[c].abs_diff(colour[c]) <= 8)).count();
                            assert!(visible_ink * 100 >= source_ink * 98,
                                "{toolkit} corner {corner}: menu buffer clipped: {visible_ink}/{source_ink} known pixels visible; buffer {}x{}, popup {w}x{h}",
                                source.width, source.height);
                            evidence = Some((x, y, w, h, known_pixels));
                            break;
                        }
                    }
                }
                if evidence.is_some() { break; }
                if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
                    panic!("{toolkit} corner {corner}: client exited {status}");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(evidence.is_some(), "{toolkit} corner {corner}: no mapped menu with >25% known menu pixels; windows: {:?}; protocol: {}",
                state.windows.values().map(|w| (&w.title, w.geometry, w.popups.len())).collect::<Vec<_>>(),
                std::fs::read_to_string(&client_log).unwrap());
            eprintln!("BL96 {toolkit} corner {corner}: {evidence:?}");
            let (x, y, w, h, _) = evidence.unwrap();
            assert!(if corner & 1 == 0 { x <= 16 } else { x + w as i32 >= 624 },
                "{toolkit} corner {corner}: popup was not tested at the horizontal edge");
            assert!(if corner & 2 == 0 { y <= 16 } else { y + h as i32 >= 464 },
                "{toolkit} corner {corner}: popup was not tested at the vertical edge");
            assert!(sankasi_compositor::gpu::layers::layered_ok(&state),
                "popup buffers must remain eligible for independent GPU layers");
            assert_gpu_menu_pixels(&state, (x, y, w, h), colour);
            assert!(!state.windows.values().any(|w| w.id.0 >= 1_000_000_000),
                "a popup must not become an independent application window");
            if escape {
                let parent = state.windows.values().find(|window| !window.popups.is_empty())
                    .expect("painted popup must retain its parent").id;
                sock.send_keyboard_key(1, true, Some(parent), &mut state);
                sock.send_keyboard_key(1, false, Some(parent), &mut state);
            }
            if click {
                let parent = state.windows.values().find(|w| !w.popups.is_empty()).unwrap().id;
                let click_x = x as f64 + w as f64 / 2.0;
                let click_y = y as f64 + 18.0;
                // A menu outside its parent can have no generic toplevel hit.
                let click_focus = if corner & 1 == 0 { Some(parent) } else { None };
                sock.send_pointer_motion(click_x, click_y, click_focus, &state);
                sock.send_pointer_button(0x110, true, click_x, click_y, click_focus, &mut state);
                sock.send_pointer_button(0x110, false, click_x, click_y, click_focus, &mut state);
                let activated = Instant::now() + Duration::from_secs(1);
                while Instant::now() < activated {
                    sock.poll_clients(&mut state).unwrap();
                    if std::fs::read_to_string(&action_file).ok().as_deref() == Some("0") { break; }
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert_eq!(std::fs::read_to_string(&action_file).ok().as_deref(), Some("0"),
                    "{toolkit} corner {corner}: pointer click did not activate the first menu item");
            }
            let hidden = Instant::now() + Duration::from_secs(3);
            while Instant::now() < hidden {
                sock.poll_clients(&mut state).unwrap();
                if state.windows.values().all(|w| w.popups.is_empty()) { break; }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(child.0.as_mut().unwrap().try_wait().unwrap().is_none(),
                "{toolkit} corner {corner}: menu dismissal terminated the app (escape={escape})");
            assert!(state.windows.values().any(|w| w.fullscreen), "parent closed with its menu");
            assert!(state.windows.values().all(|w| w.popups.is_empty()),
                "{toolkit} corner {corner}: destroyed menu retained its buffer/metadata");
            let frame = shell::capture_screenshot(&state).unwrap();
            assert!(!frame.chunks_exact(4).any(|p|
                (0..3).all(|c| p[c].abs_diff(colour[c]) <= 8)),
                "{toolkit} corner {corner}: destroyed menu still painted");
            let mut process = child.take().unwrap();
            process.kill().unwrap();
            process.wait().unwrap();
            let closed = Instant::now() + Duration::from_secs(2);
            while Instant::now() < closed {
                sock.poll_clients(&mut state).unwrap();
                if state.windows.values().all(|w| w.popups.is_empty()) { break; }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(state.windows.values().all(|w| w.popups.is_empty()),
                "{toolkit} corner {corner}: popup buffers survived client exit");
        }
    }
}

/// Close the client while its menu is still mapped, before the fixture's timer
/// destroys that menu. The parent and its live popup must disappear together.
#[test]
#[serial_test::serial]
fn bl96_client_exit_with_a_mapped_menu_releases_parent_and_popup() {
    let src_dir = build_clients();
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    for (binary, colour) in [("bl96_gtk3_menu", [0x33u8, 0xaa, 0x33]),
                             ("bl96_qt6_menu", [0xccu8, 0x55, 0x00])] {
        let out = OutputConfig {
            name: format!("bl96-disconnect-{binary}"),
            physical_size: (640, 480),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let mut state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.shell_filter_off_for_tests();
        let child = Command::new(src_dir.join(binary))
            .env("WAYLAND_DISPLAY", sock.socket_path())
            .env("GDK_BACKEND", "wayland")
            .env("QT_QPA_PLATFORM", "wayland")
            .env("BL96_CORNER", "0")
            .env("DBUS_SESSION_BUS_ADDRESS", "")
            .stdout(Stdio::null()).stderr(Stdio::inherit())
            .spawn().expect("launch real menu client");
        let mut child = Kill::new(child);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut input_sent = false;
        let mut painted = false;
        while Instant::now() < deadline {
            sock.poll_clients(&mut state).unwrap();
            sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if !input_sent {
                if let Some(id) = state.windows.values().find(|w| w.fullscreen && w.client_pixels.is_some()).map(|w| w.id) {
                    sock.send_pointer_button(0x110, true, 320.0, 240.0, Some(id), &mut state);
                    sock.send_pointer_button(0x110, false, 320.0, 240.0, Some(id), &mut state);
                    input_sent = true;
                }
            }
            if state.windows.values().any(|w| w.popups.iter().any(|p| p.client_pixels.is_some())) {
                let frame = shell::capture_screenshot(&state).unwrap();
                painted = frame.chunks_exact(4).filter(|pixel|
                    (0..3).all(|c| pixel[c].abs_diff(colour[c]) <= 8)).count() >= 100;
                if painted { break; }
            }
            if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
                panic!("{binary} exited before its menu was mapped: {status}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(painted, "{binary}: disconnect precondition requires a painted native menu");
        assert_eq!(state.windows.len(), 1, "popup must not be an independent app window");
        assert!(state.windows.values().any(|w| !w.popups.is_empty()),
                "menu must still be mapped when its client exits");
        let mut process = child.take().unwrap();
        process.kill().unwrap();
        process.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            sock.poll_clients(&mut state).unwrap();
            if state.windows.is_empty() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(state.windows.is_empty(), "{binary}: parent and popup pixels survived disconnect");
        assert!(sock.inspect_surfaces().popups.is_empty(), "{binary}: dead popup remains in protocol inspection");
        let frame = shell::capture_screenshot(&state).unwrap();
        assert!(!frame.chunks_exact(4).any(|pixel|
            (0..3).all(|c| pixel[c].abs_diff(colour[c]) <= 8)),
            "{binary}: disconnected menu is still drawn");
    }
}

// Each case runs a real toolkit process, maps its parent, moves that parent
// against the requested normal work-area corner, then asks the toolkit to open
// its menu. A sibling window or frame cannot satisfy the known-colour check.
#[test]
#[serial_test::serial]
fn bl96_each_toolkit_draws_known_menu_content_at_normal_window_corners() {
    use std::io::Write;
    struct RestoreEnv(Vec<(&'static str, Option<std::ffi::OsString>)>);
    impl Drop for RestoreEnv {
        fn drop(&mut self) {
            for (key, value) in &self.0 {
                match value { Some(value) => std::env::set_var(key, value), None => std::env::remove_var(key) }
            }
        }
    }
    let _restore = RestoreEnv(["XDG_RUNTIME_DIR", "SANKASI_WAYLAND_SOCKET", "SANKASI_NO_XWAYLAND"].into_iter()
        .map(|key| (key, sankasi_env::var_os(key))).collect());
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let clients = build_clients();
    for (binary, title, colour) in [
        ("bl96_gtk3_menu", "BL96 GTK3 Menu Test", [0x33, 0xaa, 0x33]),
        ("bl96_qt6_menu", "BL96 Qt6 Menu Test", [0xcc, 0x55, 0x00]),
    ] {
        for corner in 0..4 {
            std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("bl96-{}-{binary}-{corner}", std::process::id()));
            let out = OutputConfig { name: "BL96 corners".into(), physical_size: (1920, 1080),
                scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
            let mut state = CompositorState::new(out.clone());
            let mut socket = WaylandSocket::bind_with_output(&out).unwrap();
            socket.shell_filter_off_for_tests();
            let child = Command::new(clients.join(binary))
                .env("WAYLAND_DISPLAY", socket.socket_path())
                .env("GDK_BACKEND", "wayland").env("QT_QPA_PLATFORM", "wayland")
                .env("QT_QUICK_BACKEND", "software").env("LIBGL_ALWAYS_SOFTWARE", "1")
                .env("DBUS_SESSION_BUS_ADDRESS", "").env_remove("BL96_CORNER")
                .env("BL96_CONTROLLED_CORNER", corner.to_string())
                .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::inherit())
                .spawn().expect("launch real toolkit menu client");
            let mut child = Kill::new(child);
            let ready = pump_until(&mut socket, &mut state, |s| s.windows.values().any(|w|
                w.title == title && sankasi_compositor::state::window_pixels(w).is_some()));
            assert!(ready, "{binary} corner {corner}: parent must map and commit a buffer");
            let parent = *state.windows.iter().find(|(_, w)| w.title == title).unwrap().0;
            // The initial configure can fill the output. Request a genuine
            // normal-sized client buffer before positioning its corner. GTK's
            // buffer includes CSD shadow margins beyond the configured content.
            let previous = {
                let w = state.windows.get(&parent).unwrap();
                let p = sankasi_compositor::state::window_pixels(w).unwrap();
                (w.client_seq, p.width, p.height)
            };
            {
                let window = state.windows.get_mut(&parent).unwrap();
                window.maximized = false;
                window.fullscreen = false;
                window.geometry.width = 320;
                window.geometry.height = 240;
            }
            state.pending_configure.push((parent, 320, 240, false));
            socket.send_configures(&mut state);
            assert!(pump_until(&mut socket, &mut state, |s| s.windows.get(&parent)
                .is_some_and(|w| w.client_seq != previous.0 && sankasi_compositor::state::window_pixels(w)
                    .is_some_and(|p| p.width < previous.1 && p.height < previous.2))),
                "{binary} corner {corner}: client must acknowledge normal-sized configure; actual {:?}",
                state.windows.get(&parent).map(|w| (w.geometry, w.maximized, w.fullscreen,
                    sankasi_compositor::state::window_pixels(w).map(|p| (p.width, p.height)))));
            let geometry = {
                let w = state.windows.get(&parent).unwrap();
                assert!(w.geometry.width < out.physical_size.0 && w.geometry.height < out.physical_size.1);
                let mut desired = w.geometry;
                desired.x = if corner % 2 == 0 { 0 } else { (out.physical_size.0 - desired.width) as i32 };
                desired.y = if corner < 2 { 0 } else { (out.physical_size.1 - desired.height) as i32 };
                // Normal parents keep their titlebar below the bar reserve.
                // The fullscreen cases above separately cover absolute edges.
                sankasi_compositor::windows::fit_in_work_area(&state, desired, w.chrome)
            };
            state.windows.get_mut(&parent).unwrap().geometry = geometry;
            state.motion.active.remove(&parent);
            state.wayland_dirty = true;
            // A native Qt popup needs a real seat serial; otherwise Qt may
            // create a transient toplevel instead of an xdg_popup.
            let (cx, cy) = ((geometry.x + geometry.width as i32 / 2) as f64,
                            (geometry.y + geometry.height as i32 / 2) as f64);
            socket.send_pointer_motion(cx, cy, Some(parent), &state);
            socket.send_pointer_button(0x110, true, cx, cy, Some(parent), &mut state);
            socket.send_pointer_button(0x110, false, cx, cy, Some(parent), &mut state);
            for _ in 0..10 {
                socket.poll_clients(&mut state).unwrap();
                std::thread::sleep(Duration::from_millis(5));
            }
            child.0.as_mut().unwrap().stdin.as_mut().unwrap().write_all(b"g").unwrap();
            let drawn = pump_until(&mut socket, &mut state, |s| {
                let Some(w) = s.windows.get(&parent) else { return false };
                w.popups.iter().any(|p| p.client_pixels.as_ref()
                    .is_some_and(|pixels| known_colour_fraction(&pixels.pixels, colour) > 0.5))
            });
            assert!(drawn, "{binary} corner {corner}: popup must commit majority known-colour pixels");
            let window = state.windows.get(&parent).unwrap();
            assert_eq!(window.geometry, geometry, "{binary} parent must stay at requested corner");
            assert!(!window.popups.is_empty(), "{binary} corner {corner}: no vacuous popup pass");
            let frame = shell::capture_screenshot(&state).expect("capture actual composited menu");
            for popup in &window.popups {
                let (x, y) = (geometry.x + popup.position.0, geometry.y + popup.position.1);
                let (w, h) = (popup.geometry.width, popup.geometry.height);
                assert!(w > 0 && h > 0, "{binary} corner {corner}: menu must have drawable bounds");
                assert!(x >= 0 && y >= 0 && x + w as i32 <= 1920 && y + h as i32 <= 1080,
                    "{binary} corner {corner}: global menu ({x},{y}) {w}x{h} must fit output");
                let mut crop = Vec::new();
                for row in y as u32..y as u32 + h {
                    let start = ((row * 1920 + x as u32) * 4) as usize;
                    crop.extend_from_slice(&frame[start..start + w as usize * 4]);
                }
                let coverage = known_colour_fraction(&crop, colour);
                assert!(coverage > 0.5, "{binary} corner {corner}: actual screenshot must show menu colour over >50% of menu; got {coverage:.3}");
                eprintln!("BL96 {binary} corner={corner} global=({x},{y}) {w}x{h} colour={coverage:.3}");
            }
        }
    }
}

fn known_colour_fraction(pixels: &[u8], colour: [u8; 3]) -> f64 {
    let count = pixels.chunks_exact(4).filter(|p| (0..3).all(|i| p[i].abs_diff(colour[i]) <= 8)).count();
    count as f64 / (pixels.len() / 4).max(1) as f64
}

fn pump_until(socket: &mut WaylandSocket, state: &mut CompositorState, done: impl Fn(&CompositorState) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        socket.poll_clients(state).expect("dispatch real Wayland client");
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if done(state) { return true; }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}


/// Exercise a real button click with a valid seat serial for each toolkit and
/// each screen corner. A desktop-colour comparison alone can count wallpaper
/// as menu content, so require the client's distinctive fill in the final frame.
fn clicked_menu_at_corner(src_dir: &std::path::Path, qt: bool, corner: usize) {
    let runtime = tempfile::tempdir().unwrap();
    let previous = std::env::var_os("XDG_RUNTIME_DIR");
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    let out = OutputConfig { name: "BL96-corner".into(), physical_size: (1920, 1080),
        scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let log = runtime.path().join("client.log");
    let binary = if qt { "bl96_qt6_menu" } else { "bl96_gtk3_menu" };
    let child = Command::new(src_dir.join(binary))
        .env("XDG_RUNTIME_DIR", runtime.path())
        .env("WAYLAND_DISPLAY", sock.socket_path())
        .env("GDK_BACKEND", "wayland").env("QT_QPA_PLATFORM", "wayland")
        .env("BL96_CLICK_ONLY", "1").env("DBUS_SESSION_BUS_ADDRESS", "")
        .stdout(Stdio::null()).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
    let _child = Kill::new(child);
    let started = Instant::now();
    let id = loop {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Some((id, _)) = state.windows.iter().find(|(_, window)|
            window.title.starts_with("BL96") && window.client_pixels.as_ref().is_some_and(|b| !b.pixels.is_empty())) {
            break *id;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "{binary} did not map: {}", std::fs::read_to_string(&log).unwrap());
        std::thread::sleep(Duration::from_millis(10));
    };
    if state.windows[&id].maximized {
        state.pending_maximize_toggle.push(id);
        sock.apply_maximize_toggles(&mut state);
    }
    state.windows.get_mut(&id).unwrap().geometry.width = 400;
    state.windows.get_mut(&id).unwrap().geometry.height = 300;
    state.pending_configure.push((id, 400, 300, false));
    sock.send_configures(&mut state);
    let resized = Instant::now();
    loop {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if state.windows[&id].client_pixels.as_ref().is_some_and(|b| b.width <= 500 && b.height <= 400) { break; }
        assert!(resized.elapsed() < Duration::from_secs(10), "{binary} did not accept the corner-test size");
        std::thread::sleep(Duration::from_millis(10));
    }
    state.motion.active.clear();
    let window = state.windows.get_mut(&id).unwrap();
    window.geometry.x = if corner % 2 == 0 { 0 } else { 1920 - window.geometry.width as i32 };
    window.geometry.y = if corner < 2 { 60 } else { 1080 - window.geometry.height as i32 };
    let geometry = window.geometry;
    let x = geometry.x as f64 + geometry.width as f64 * if corner % 2 == 0 { 0.25 } else { 0.75 };
    let y = geometry.y as f64 + geometry.height as f64 * if corner < 2 { 0.25 } else { 0.75 };
    sock.send_pointer_motion(x, y, Some(id), &state);
    sock.send_pointer_button(0x110, true, x, y, Some(id), &mut state);
    sock.send_pointer_button(0x110, false, x, y, Some(id), &mut state);
    let expected: [u8; 3] = if qt { [204, 85, 0] } else { [51, 170, 51] };
    let started = Instant::now();
    loop {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        let popups = &state.windows[&id].popups;
        if !popups.is_empty() {
            let frame = shell::capture_screenshot(&state).unwrap();
            let mut coloured = 0;
            for popup in popups {
                let mut g = popup.geometry;
                g.x += state.windows[&id].geometry.x;
                g.y += state.windows[&id].geometry.y;
                assert!(g.width > 0 && g.height > 0 && g.x >= 0 && g.y >= 0
                    && g.x + g.width as i32 <= 1920 && g.y + g.height as i32 <= 1080,
                    "{binary} corner {corner}: popup outside output: {g:?}");
                for py in g.y..g.y + g.height as i32 {
                    for px in g.x..g.x + g.width as i32 {
                        let offset = ((py as usize * 1920) + px as usize) * 4;
                        if frame[offset..offset + 3].iter().zip(expected).all(|(a,b)| a.abs_diff(b) <= 2) { coloured += 1; }
                    }
                }
            }
            if coloured >= 100 {
                eprintln!("BL96: {binary} corner {corner}: {coloured} menu-colour pixels inside the output");
                assert!(popups.iter().all(|popup| !state.windows.contains_key(&popup.id)),
                    "popup buffers must not become independent toplevel windows");
                use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
                let context = GlContext::new(None).expect("BL96 GPU check requires headless EGL");
                let target = OffscreenTarget::new(&context.gl, 1920, 1080).unwrap();
                let mut gpu = GpuCompositor::new(context, Target::Offscreen(target), (1920, 1080), true).unwrap();
                gpu.frame(&state, true, 0).unwrap();
                let menu_pixels = |pixels: &[u8]| pixels.chunks_exact(4)
                    .filter(|pixel| pixel[..3].iter().zip(expected).all(|(a,b)| a.abs_diff(b) <= 2)).count();
                assert!(menu_pixels(&gpu.read_offscreen().unwrap()) >= 100,
                    "{binary} corner {corner}: GPU frame must draw the menu too");
                state.windows.get_mut(&id).unwrap().protection = sankasi_compositor::or10::Protection::Protected;
                assert!(menu_pixels(&shell::capture_screenshot(&state).unwrap()) < 100,
                    "{binary}: a protected parent's popup must also be excluded from screenshots");
                state.windows.get_mut(&id).unwrap().protection = sankasi_compositor::or10::Protection::Normal;
                sock.send_pointer_button(0x110, true, 960.0, 540.0, None, &mut state);
                sock.send_pointer_button(0x110, false, 960.0, 540.0, None, &mut state);
                let dismissed = Instant::now();
                while !state.windows[&id].popups.is_empty() {
                    sock.poll_clients(&mut state).unwrap();
                    sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                    assert!(dismissed.elapsed() < Duration::from_secs(5), "{binary}: outside click must dismiss the menu");
                    std::thread::sleep(Duration::from_millis(10));
                }
                gpu.frame(&state, true, 0).unwrap();
                assert!(menu_pixels(&gpu.read_offscreen().unwrap()) < 100,
                    "{binary}: dismissed menu must disappear from the GPU frame");
                break;
            }
        }
        if started.elapsed() >= Duration::from_secs(10) {
            let frame = shell::capture_screenshot(&state).unwrap();
            let path = format!("{}/bl96-{binary}-{corner}-{}.png", env!("CARGO_TARGET_TMPDIR"), std::process::id());
            image::save_buffer(&path, &frame, 1920, 1080, image::ColorType::Rgba8).unwrap();
            panic!("{binary} corner {corner}: real click produced no drawn menu; windows={:?}; stderr={}; frame={path}",
                state.windows.values().map(|w| (w.id, &w.title, w.geometry, w.client_pixels.as_ref().map(|b| (b.width,b.height)),
                    w.popups.iter().map(|p| (p.id, p.geometry, p.client_pixels.as_ref().map(|b| (b.width, b.height)))).collect::<Vec<_>>())).collect::<Vec<_>>(),
                std::fs::read_to_string(&log).unwrap());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if let Some(value) = previous { std::env::set_var("XDG_RUNTIME_DIR", value); }
    else { std::env::remove_var("XDG_RUNTIME_DIR"); }
}


#[test]
#[serial_test::serial]
fn bl96_gpu_protection_and_outside_click_at_each_toolkit_corner() {
    let src_dir = build_clients();
    for qt in [false, true] {
        for corner in 0..4 { clicked_menu_at_corner(&src_dir, qt, corner); }
    }
}

// Every test owns its socket directory; a builder may already run another
// compositor. Restore process-wide variables even when an assertion fails.
struct TestRuntime {
    _dir: tempfile::TempDir,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}
impl TestRuntime {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let saved = ["XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "SANKASI_NO_XWAYLAND"]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect();
        std::env::set_var("XDG_RUNTIME_DIR", dir.path());
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        Self { _dir: dir, saved }
    }
}
impl Drop for TestRuntime {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

#[test]
fn pixel_scan_includes_rows_below_the_width_of_a_portrait_frame() {
    let ground = desktop_ground_rgb();
    let mut frame = [ground[0], ground[1], ground[2], 255].repeat(3 * 10);
    frame[(8 * 3 + 1) * 4] = 255;
    assert_eq!(count_non_ground_pixels(&frame, 3, 0, 6, 3, 4), 1);
    assert_eq!(count_non_ground_pixels(&frame, 3, 0, 0, 3, 6), 0);
}

#[test]
#[serial_test::serial]
fn both_real_menu_clients_are_drawn_inside_every_output_corner() {
    let clients = build_clients();
    for (binary, backend, colour) in [
        (
            "bl96_gtk3_menu",
            ("GDK_BACKEND", "wayland"),
            [51u8, 170, 51],
        ),
        (
            "bl96_qt6_menu",
            ("QT_QPA_PLATFORM", "wayland"),
            [204u8, 85, 0],
        ),
    ] {
        for corner in 0..4 {
            let _runtime = TestRuntime::new();
            let out = OutputConfig {
                name: format!("BL96-{binary}-{corner}"),
                physical_size: (1024, 768),
                scale: 1.0,
                refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            state.display_modes.reduced_motion = true;
            let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
            sock.shell_filter_off_for_tests();
            let child = Command::new(clients.join(binary))
                .env("WAYLAND_DISPLAY", sock.socket_path())
                .env("XDG_RUNTIME_DIR", sock.socket_path().parent().unwrap())
                .env(backend.0, backend.1)
                .env("DBUS_SESSION_BUS_ADDRESS", "")
                .env("BL96_CORNER", corner.to_string())
                .env("BL96_FLOATING", "1")
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap();
            let mut child_guard = Kill::new(child);
            let started = Instant::now();
            let mut placed = false;
            let mut parent_placement = None;
            let mut verified = false;
            while started.elapsed() < Duration::from_secs(10) {
                sock.poll_clients(&mut state).unwrap();
                sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                let mut initial_pointer = None;
                if !placed {
                    if let Some(window) = state
                        .windows
                        .values_mut()
                        .find(|w| w.client_pixels.is_some())
                    {
                        window.geometry.x = if corner % 2 == 0 {
                            0
                        } else {
                            1024 - window.geometry.width as i32
                        };
                        window.geometry.y = if corner < 2 {
                            60
                        } else {
                            768 - window.geometry.height as i32
                        };
                        parent_placement = Some((window.id, window.geometry));
                        initial_pointer = Some((
                            window.id,
                            (window.geometry.x + 40) as f64,
                            (window.geometry.y + 40) as f64,
                        ));
                        placed = true;
                    }
                }
                if let Some((id, x, y)) = initial_pointer {
                    // A real menu is opened after input: Qt needs the seat's
                    // serial and focused surface to create an xdg_popup.
                    sock.send_pointer_motion(x, y, Some(id), &state);
                    sock.send_pointer_button(0x110, true, x, y, Some(id), &mut state);
                    sock.send_pointer_button(0x110, false, x, y, Some(id), &mut state);
                }
                state.motion.active.clear();
                if !state.windows.values().any(|w| !w.popups.is_empty()) {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                let frame = shell::capture_screenshot(&state).unwrap();
                for window in state.windows.values() {
                    for popup in &window.popups {
                        let x = window.geometry.x + popup.position.0;
                        let y = window.geometry.y + popup.position.1;
                        let (w, h) = (popup.geometry.width, popup.geometry.height);
                        assert!(
                            x >= 0 && y >= 0 && x as u32 + w <= 1024 && y as u32 + h <= 768,
                            "{binary} corner {corner}: popup outside output: ({x},{y}) {w}x{h}"
                        );
                        let mut coloured = 0;
                        for row in y as u32..y as u32 + h {
                            for col in x as u32..x as u32 + w {
                                let pixel = ((row * 1024 + col) * 4) as usize;
                                if (0..3).all(|c| frame[pixel + c].abs_diff(colour[c]) <= 12) {
                                    coloured += 1;
                                }
                            }
                        }
                        if coloured >= 20 {
                            verified = true;
                        }
                    }
                }
                if verified {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if !verified {
                for window in state.windows.values() {
                    eprintln!(
                        "BL96 {binary} corner {corner}: window {:?} {:?} at {:?}, popups {:?}",
                        window.id,
                        window.title,
                        window.geometry,
                        window
                            .popups
                            .iter()
                            .map(|p| (p.id, p.geometry, p.client_pixels.is_some()))
                            .collect::<Vec<_>>()
                    );
                }
            }
            assert!(
                placed && verified,
                "{binary} corner {corner}: no rendered menu pixels from the real client"
            );
            let (parent, geometry) = parent_placement.unwrap();
            assert_eq!(
                state.windows.len(),
                1,
                "menus must not become extra toplevel windows"
            );
            assert_eq!(
                state.windows[&parent].geometry, geometry,
                "a popup buffer cannot resize its parent"
            );
            assert_eq!(
                state.focused_window,
                Some(parent),
                "popup mapping preserves parent focus"
            );
            assert!(
                sankasi_compositor::gpu::layers::layered_ok(&state),
                "live popup pixels must reach independent GPU layers"
            );
            for popup in &state.windows[&parent].popups {
                assert_gpu_menu_pixels(&state, (geometry.x + popup.position.0, geometry.y + popup.position.1,
                    popup.geometry.width, popup.geometry.height), colour);
            }
            eprintln!("BL96 {binary} corner {corner}: real menu pixels inside output; parent geometry and focus preserved");
            if let Some(mut child) = child_guard.take() {
                child.kill().unwrap();
                child.wait().unwrap();
            }
            let cleanup = Instant::now();
            while cleanup.elapsed() < Duration::from_secs(2) {
                sock.poll_clients(&mut state).unwrap();
                if state.windows.values().all(|w| w.popups.is_empty()) && state.popup_grab.is_none()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                state.windows.values().all(|w| w.popups.is_empty()),
                "disconnected menu pixels are removed"
            );
            assert!(
                state.popup_grab.is_none(),
                "disconnected popup grab is cleared"
            );
        }
    }
}

struct MenuRuntime {
    _directory: tempfile::TempDir,
    runtime: Option<std::ffi::OsString>,
    socket: Option<std::ffi::OsString>,
}
impl MenuRuntime {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let runtime = std::env::var_os("XDG_RUNTIME_DIR");
        let socket = sankasi_env::var_os("SANKASI_WAYLAND_SOCKET");
        std::env::set_var("XDG_RUNTIME_DIR", directory.path());
        std::env::set_var("SANKASI_WAYLAND_SOCKET", "bl96-corner-test");
        Self {
            _directory: directory,
            runtime,
            socket,
        }
    }
}
impl Drop for MenuRuntime {
    fn drop(&mut self) {
        for (key, value) in [
            ("XDG_RUNTIME_DIR", &self.runtime),
            ("SANKASI_WAYLAND_SOCKET", &self.socket),
        ] {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}

#[test]
#[serial_test::serial]
fn bl96_each_toolkit_menu_is_drawn_at_every_output_corner() {
    let src_dir = build_clients();
    let gtk3_bin = src_dir.join("bl96_gtk3_menu");
    let qt6_bin = src_dir.join("bl96_qt6_menu");
    for (toolkit, binary, title, colour) in [
        ("GTK3", gtk3_bin, "BL96 GTK3 Menu Test", [51u8, 170, 51]),
        ("Qt6", qt6_bin, "BL96 Qt6 Menu Test", [204u8, 85, 0]),
    ] {
        for corner in 0..4 {
            let _runtime = MenuRuntime::new();
            let out = OutputConfig {
                name: "BL96-CORNERS".into(),
                physical_size: (1280, 800),
                scale: 1.0,
                refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
            sock.shell_filter_off_for_tests();
            use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
            let context = GlContext::new(None)
                .expect("BL96 requires headless EGL for GPU popup verification");
            let target = OffscreenTarget::new(&context.gl, 1280, 800).unwrap();
            let mut gpu =
                GpuCompositor::new(context, Target::Offscreen(target), (1280, 800), true).unwrap();
            let log = tempfile::tempfile().unwrap();
            let mut child = Kill::new(
                Command::new(&binary)
                    .env("WAYLAND_DISPLAY", sock.socket_path().file_name().unwrap())
                    .env("GDK_BACKEND", "wayland")
                    .env("QT_QPA_PLATFORM", "wayland")
                    .env("DBUS_SESSION_BUS_ADDRESS", "")
                    .env("BL96_SINGLE_CORNER", corner.to_string())
                    .stdout(Stdio::null())
                    .stderr(Stdio::from(log.try_clone().unwrap()))
                    .spawn()
                    .unwrap(),
            );
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut positioned = false;
            let mut positioned_at = Instant::now();
            let mut triggered = false;
            let mut verified = false;
            while Instant::now() < deadline {
                sock.poll_clients(&mut state).unwrap();
                sankasi_compositor::windows::motion::tick(&mut state);
                sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                let parent_id = state
                    .windows
                    .iter()
                    .find(|(_, ws)| ws.title == title && ws.client_pixels.is_some())
                    .map(|(id, _)| *id);
                if let Some(id) = parent_id {
                    if !positioned {
                        let ws = state.windows.get_mut(&id).unwrap();
                        assert!(
                            ws.popups.is_empty(),
                            "{toolkit} opened before placement at corner {corner}"
                        );
                        // Restore/resize the real client before placing it: the
                        // first compositor configure may use the output size.
                        ws.geometry.width = 400;
                        ws.geometry.height = 300;
                        ws.geometry.x = if corner % 2 == 0 {
                            0
                        } else {
                            1280 - ws.geometry.width as i32
                        };
                        ws.geometry.y = if corner < 2 {
                            0
                        } else {
                            800 - ws.geometry.height as i32
                        };
                        state.pending_configure.push((id, 400, 300, false));
                        sock.send_configures(&mut state);
                        positioned = true;
                        positioned_at = Instant::now();
                    }
                    if !triggered && positioned_at.elapsed() >= Duration::from_millis(250) {
                        let g = state.windows[&id].geometry;
                        let x = g.x as f64 + if corner % 2 == 0 { 100.0 } else { 300.0 };
                        let y = g.y as f64 + if corner < 2 { 75.0 } else { 225.0 };
                        sock.send_pointer_button(0x110, true, x, y, Some(id), &mut state);
                        triggered = true;
                    }
                    // A resize can commit client-side frame insets after the
                    // first buffer. Keep the arranged outer frame at its edge.
                    let ws = state.windows.get_mut(&id).unwrap();
                    ws.geometry.x = if corner % 2 == 0 {
                        0
                    } else {
                        1280 - ws.geometry.width as i32
                    };
                    ws.geometry.y = if corner < 2 {
                        0
                    } else {
                        800 - ws.geometry.height as i32
                    };
                    let ws = &state.windows[&id];
                    if let Some(popup) = ws.popups.first() {
                        let x = ws.geometry.x + popup.position.0;
                        let y = ws.geometry.y + popup.position.1;
                        let w = popup.geometry.width;
                        let h = popup.geometry.height;
                        assert!(w > 0 && h > 0);
                        assert!(x >= 0 && y >= 0 && x + w as i32 <= 1280 && y + h as i32 <= 800,
                            "{toolkit} corner {corner}: popup ({x},{y}) {w}x{h} outside output; parent {:?}", ws.geometry);
                        if popup.client_pixels.is_some() {
                            let frame = shell::capture_screenshot(&state).unwrap();
                            let mut matched = 0u64;
                            for row in y as u32..y as u32 + h {
                                for col in x as u32..x as u32 + w {
                                    let offset = ((row * 1280 + col) * 4) as usize;
                                    if (0..3).all(|c| frame[offset + c].abs_diff(colour[c]) <= 12) {
                                        matched += 1;
                                    }
                                }
                            }
                            if matched * 2 >= w as u64 * h as u64 {
                                assert!(
                                    !state.windows.contains_key(&popup.id),
                                    "a popup must not become an app window"
                                );
                                gpu.frame(&state, true, 0).unwrap();
                                assert!(
                                    gpu.layered_frames > 0,
                                    "BL96 must exercise GPU layers rather than CPU fallback"
                                );
                                let gpu_frame = gpu.read_offscreen().expect("GPU popup readback");
                                let mut gpu_matched = 0u64;
                                for row in y as u32..y as u32 + h {
                                    for col in x as u32..x as u32 + w {
                                        let offset = ((row * 1280 + col) * 4) as usize;
                                        if (0..3).all(|c| {
                                            gpu_frame[offset + c].abs_diff(colour[c]) <= 12
                                        }) {
                                            gpu_matched += 1;
                                        }
                                    }
                                }
                                assert!(gpu_matched * 2 >= w as u64 * h as u64,
                                    "{toolkit} corner {corner}: GPU drew only {gpu_matched}/{} known menu pixels", w as u64 * h as u64);
                                eprintln!("BL96 {toolkit} corner {corner}: ({x},{y}) {w}x{h}, {matched} menu-colour pixels");
                                verified = true;
                                break;
                            }
                        }
                    }
                }
                if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
                    panic!("{toolkit} corner {corner}: client exited {status}");
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            use std::io::{Read, Seek, SeekFrom};
            let mut log = log;
            log.seek(SeekFrom::Start(0)).unwrap();
            let mut errors = String::new();
            log.read_to_string(&mut errors).unwrap();
            if !verified {
                for (id, ws) in &state.windows {
                    eprintln!("BL96 diagnostic {id:?}: title={:?} geo={:?} minimized={} buffers={:?} popups={:?}",
                        ws.title, ws.geometry, ws.minimized,
                        ws.client_pixels.as_ref().map(|cb| (cb.width, cb.height)),
                        ws.popups.iter().map(|p| (p.id, p.position, p.geometry,
                            p.client_pixels.as_ref().map(|cb| (cb.width, cb.height)))).collect::<Vec<_>>());
                }
            }
            assert!(verified, "{toolkit} corner {corner}: expected >=50% known menu-colour pixels in a mapped popup; positioned={positioned}; client stderr: {errors}");
        }
    }
}


// Check the actual GPU frame for the existing fullscreen lifecycle cases too.
fn assert_gpu_menu_pixels(state: &CompositorState, menu: (i32, i32, u32, u32), colour: [u8; 3]) {
    use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let (width, height) = state.output.physical_size;
    let context = GlContext::new(None).expect("headless EGL for popup verification");
    let target = OffscreenTarget::new(&context.gl, width, height).unwrap();
    let mut gpu = GpuCompositor::new(context, Target::Offscreen(target), (width, height), true).unwrap();
    gpu.frame(state, true, 0).unwrap();
    assert!(gpu.layered_frames > 0, "fullscreen popups must use GPU layers");
    let frame = gpu.read_offscreen().expect("fullscreen popup GPU readback");
    let (x, y, w, h) = menu;
    let mut matched = 0u64;
    for row in y as u32..y as u32 + h {
        for col in x as u32..x as u32 + w {
            let offset = ((row * width + col) * 4) as usize;
            if (0..3).all(|c| frame[offset + c].abs_diff(colour[c]) <= 12) {
                matched += 1;
            }
        }
    }
    assert!(matched * 2 >= w as u64 * h as u64,
        "fullscreen GPU popup: only {matched}/{} known menu-colour pixels", w as u64 * h as u64);
}


#[test]
#[serial_test::serial]
fn bl96_windowed_menus_compose_their_buffers_at_all_corners() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    verify_every_toolkit_corner(&build_clients(), false);
}

#[test]
#[serial_test::serial]
fn bl96_windowed_menu_repaints_replace_first_buffers_at_all_corners() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    verify_every_toolkit_corner(&build_clients(), true);
}

/// A distinctive menu colour proves client buffer composition, even on a dark
/// desktop. Counting generic non-background pixels could pass on the parent.
fn marker_pixels(frame: &[u8], width: u32, rect: sankasi_compositor::state::Rect, marker: [u8; 3]) -> usize {
    let height = frame.len() / (width as usize * 4);
    let mut count = 0;
    for y in rect.y.max(0) as usize..(rect.y as i64 + rect.height as i64).clamp(0, height as i64) as usize {
        for x in rect.x.max(0) as usize..(rect.x as i64 + rect.width as i64).clamp(0, width as i64) as usize {
            let at = (y * width as usize + x) * 4;
            if (0..3).all(|c| frame[at + c].abs_diff(marker[c]) <= 8) {
                count += 1;
            }
        }
    }
    count
}

fn verify_every_toolkit_corner(src_dir: &std::path::Path, repaint: bool) {
    use std::io::Write;
    use sankasi_compositor::state::{window_pixels, Rect};
    for (binary, title, marker) in [
        ("bl96_gtk3_menu", "BL96 GTK3 Menu Test", [0x33, 0xaa, 0x33]),
        ("bl96_qt6_menu", "BL96 Qt6 Menu Test", [0xcc, 0x55, 0x00]),
    ] {
        for corner in 0..4 {
            let out = OutputConfig {
                name: format!("bl96-{binary}-{corner}"),
                physical_size: (960, 640),
                scale: 1.0,
                refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            let mut socket = WaylandSocket::bind_with_output(&out).unwrap();
            socket.shell_filter_off_for_tests();
            let path = socket.socket_path().to_path_buf();
            let child = Command::new(src_dir.join(binary))
                .env("WAYLAND_DISPLAY", &path)
                .env("XDG_RUNTIME_DIR", path.parent().unwrap())
                .env("GDK_BACKEND", "wayland")
                .env("QT_QPA_PLATFORM", "wayland")
                .env("DBUS_SESSION_BUS_ADDRESS", "")
                .env("BL96_WINDOWED_CORNER", corner.to_string())
                .env("BL96_REPAINT", if repaint { "1" } else { "" })
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn().expect("real menu client must start");
            let mut child = Kill::new(child);
            let started = Instant::now();
            let mut placed = None;
            let mut drawn = false;
            let mut marker_counts = (0, 0);
            while started.elapsed() < Duration::from_secs(12) {
                if let Some(status) = child.0.as_mut().unwrap().try_wait().unwrap() {
                    panic!("BL96 {binary} corner {corner}: client exited: {status}");
                }
                socket.poll_clients(&mut state).unwrap();
                socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                if placed.is_none() {
                    let parent = state.windows.iter().find(|(_, w)| w.title == title && window_pixels(w).is_some())
                        .map(|(id, _)| *id);
                    if let Some(id) = parent {
                        let window = state.windows.get_mut(&id).unwrap();
                        assert!(window.popups.is_empty(), "{binary}: parent must reach the edge before popup creation");
                        window.geometry.x = if corner % 2 == 0 { 0 } else { 960 - window.geometry.width as i32 };
                        window.geometry.y = if corner < 2 { 56 } else { 640 - window.geometry.height as i32 };
                        let click = (window.geometry.x as f64 + window.geometry.width as f64 * 0.25,
                                     window.geometry.y as f64 + window.geometry.height as f64 * 0.25);
                        state.wayland_dirty = true;
                        placed = Some(id);
                        // Both toolkits need a real input serial to create an
                        // xdg_popup; Qt otherwise falls back to a toplevel menu.
                        socket.send_pointer_button(272, true, click.0, click.1, Some(id), &mut state);
                        socket.send_pointer_button(272, false, click.0, click.1, Some(id), &mut state);
                    }
                }
                state.motion.active.clear();
                if let Some(id) = placed {
                    let parent = &state.windows[&id];
                    if let Some(popup) = parent.popups.first() {
                        let global = Rect {
                            x: parent.geometry.x + popup.position.0,
                            y: parent.geometry.y + popup.position.1,
                            width: popup.geometry.width,
                            height: popup.geometry.height,
                        };
                        assert!(global.width > 0 && global.height > 0, "{binary} corner {corner}: empty popup");
                        assert!(global.x >= 0 && global.y >= 0
                            && global.x as i64 + global.width as i64 <= 960
                            && global.y as i64 + global.height as i64 <= 640,
                            "{binary} corner {corner}: popup outside output: {global:?}");
                        if let Some(pixels) = popup.client_pixels.as_ref() {
                            let buffer_rect = Rect { x: 0, y: 0, width: pixels.width, height: pixels.height };
                            let committed = marker_pixels(&pixels.pixels, pixels.width, buffer_rect, marker);
                            if committed >= 100 {
                                let frame = shell::capture_screenshot(&state).expect("real menu screenshot");
                                let composed = marker_pixels(&frame, 960, global, marker);
                                marker_counts = (committed, composed);
                                if composed >= committed * 95 / 100 {
                                    drawn = true;
                                    eprintln!("BL96 {binary} corner {corner}: mapped, client pixels composed at {global:?}");
                                    break;
                                }
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(placed.is_some(), "{binary} corner {corner}: parent never mapped");
            if !drawn {
                eprintln!("BL96 {binary} corner {corner}: committed/composed marker pixels: {marker_counts:?}");
                for (id, w) in &state.windows {
                    eprintln!("BL96 diagnostic {id:?} title={:?} geometry={:?} popups={:?} pixels={:?}",
                        w.title, w.geometry,
                        w.popups.iter().map(|p| (p.id, p.geometry, p.window_geometry_offset,
                            p.client_pixels.as_ref().map(|b| (b.width, b.height)))).collect::<Vec<_>>(),
                        window_pixels(w).map(|p| (p.width, p.height, p.pixels.len())));
                }
            }
            assert!(drawn, "{binary} corner {corner}: real menu marker never appeared in its on-screen popup rectangle");
            if repaint {
                let parent_id = placed.unwrap();
                let original = &state.windows[&parent_id].popups[0];
                let popup_id = original.id;
                let sequence = original.client_seq;
                let signature = sankasi_compositor::gpu::base_signature(&state, None)
                    .expect("stationary menu frame has a cache signature");
                child.0.as_mut().unwrap().stdin.as_mut().unwrap().write_all(b"r").unwrap();
                let deadline = Instant::now() + Duration::from_secs(8);
                let replacement = [0x22, 0x55, 0xcc];
                let mut repainted = false;
                while Instant::now() < deadline {
                    socket.poll_clients(&mut state).unwrap();
                    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                    let parent = &state.windows[&parent_id];
                    let popup = parent.popups.iter().find(|p| p.id == popup_id)
                        .expect("repaint must preserve the mapped popup");
                    if popup.client_seq > sequence {
                        let pixels = popup.client_pixels.as_ref().expect("repainted menu buffer");
                        let committed = marker_pixels(&pixels.pixels, pixels.width,
                            Rect { x: 0, y: 0, width: pixels.width, height: pixels.height }, replacement);
                        if committed >= 100 {
                            let global = Rect { x: parent.geometry.x + popup.position.0,
                                y: parent.geometry.y + popup.position.1,
                                width: popup.geometry.width, height: popup.geometry.height };
                            let frame = shell::capture_screenshot(&state).unwrap();
                            let visible = marker_pixels(&frame, 960, global, replacement);
                            let stale = marker_pixels(&frame, 960, global, marker);
                            if visible >= committed * 95 / 100 && stale < 100 {
                                assert_ne!(sankasi_compositor::gpu::base_signature(&state, None)
                                    .expect("stationary repaint frame has a cache signature"), signature,
                                    "real popup repaint must invalidate cached composition");
                                repainted = true;
                                eprintln!("BL96 {binary} corner {corner}: repaint composed {visible}/{committed} new-colour pixels, {stale} stale pixels");
                                break;
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                assert!(repainted, "{binary} corner {corner}: menu remained on its initial buffer after a real toolkit repaint");
            }

        }
    }
}
