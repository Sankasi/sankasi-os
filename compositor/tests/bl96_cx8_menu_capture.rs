//! BL96: independent real-client CPU/GPU menu capture and lifecycle matrix.
#![cfg(feature = "wayland")]
use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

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

fn build_clients() -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bl96_cx8_clients");
    for (name, source, compiler, package) in [
        ("bl96_gtk3_menu", "gtk3_menu.c", "gcc", "gtk+-3.0"),
        ("bl96_qt6_menu", "qt6_menu.cpp", "g++", "Qt6Widgets"),
    ] {
        let flags = |kind| {
            let output = Command::new("pkg-config").args([kind, package]).output().unwrap();
            assert!(output.status.success(), "{package} development files are required");
            String::from_utf8(output.stdout).unwrap().split_whitespace().map(String::from).collect::<Vec<_>>()
        };
        let status = Command::new(compiler).args(["-Wall", "-fPIC"])
            .args(flags("--cflags")).arg(sources.join(source))
            .args(flags("--libs")).arg("-o").arg(directory.path().join(name))
            .status().unwrap();
        assert!(status.success(), "compile real {package} menu client");
    }
    let path = directory.path().to_path_buf();
    (directory, path)
}

fn isolated_runtime() -> tempfile::TempDir {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    runtime
}

/// Unlike a desktop-background difference, the fixture colour proves that the
/// menu's buffer, rather than its parent or shadow, reached the composed frame.
fn fixture_pixels(frame: &[u8], stride: u32, rect: sankasi_compositor::state::Rect,
                  colour: [u8; 3]) -> usize {
    let mut count = 0;
    for y in rect.y as u32..rect.y as u32 + rect.height {
        for x in rect.x as u32..rect.x as u32 + rect.width {
            let i = ((y * stride + x) * 4) as usize;
            if (0..3).all(|c| frame[i + c].abs_diff(colour[c]) <= 20) {
                count += 1;
            }
        }
    }
    count
}

#[test]
#[serial_test::serial]
fn bl96_each_toolkit_menu_is_drawn_and_constrained_at_every_output_corner() {
    let _runtime = isolated_runtime();
    let (_binaries, clients) = build_clients();
    for (binary, title, colour) in [
        ("bl96_gtk3_menu", "BL96 GTK3 Menu Test", [0x33, 0xaa, 0x33]),
        ("bl96_qt6_menu", "BL96 Qt6 Menu Test", [0xcc, 0x55, 0x00]),
    ] {
        for corner in 0..4 {
            let out = OutputConfig {
                name: format!("bl96-{binary}-{corner}"),
                physical_size: (800, 600), scale: 1.0, refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
            sock.shell_filter_off_for_tests();
            let child = Command::new(clients.join(binary))
                .env("WAYLAND_DISPLAY", sock.socket_path())
                .env("GDK_BACKEND", "wayland")
                .env("QT_QPA_PLATFORM", "wayland")
                .env("DBUS_SESSION_BUS_ADDRESS", "")
                .env("NO_AT_BRIDGE", "1")
                .env("BL96_CX8_CLICK_CORNER", corner.to_string())
                .stdout(Stdio::null()).stderr(Stdio::inherit())
                .spawn().expect("launch real menu client");
            let mut child = Kill::new(child);
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut placed = false;
            let mut resized_at = None;
            let mut clicked = false;
            let mut observed = false;
            let mut last_menu = None;
            while Instant::now() < deadline {
                sock.poll_clients(&mut state).unwrap();
                sock.send_configures(&mut state);
                sock.send_frame_callbacks(
                    Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                if let Some((id, _)) = state.windows.iter().find(|(_, w)| w.title == title) {
                    let id = *id;
                    let ready = sankasi_compositor::state::window_pixels(&state.windows[&id])
                        .map(|cb| (cb.width, cb.height));
                    if ready.is_some() && resized_at.is_none() {
                        state.pending_configure.push((id, 400, 300, false));
                        sock.send_configures(&mut state);
                        resized_at = Some(Instant::now());
                    }
                    if !placed && ready == Some((400, 300))
                        && resized_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(250)) {
                        let w = state.windows.get_mut(&id).unwrap();
                        w.geometry.width = 400;
                        w.geometry.height = 300;
                        w.geometry.x = if corner % 2 == 0 { 0 } else { 400 };
                        w.geometry.y = if corner / 2 == 0 {
                            (sankasi_compositor::windows::TOP_BAR_HEIGHT
                             + sankasi_compositor::ssd::TITLEBAR_HEIGHT) as i32
                        } else { 300 };
                        state.pending_configure.push((id, 400, 300, false));
                        sock.send_configures(&mut state);
                        placed = true;
                    }
                    state.motion.active.clear();
                    if placed && !clicked {
                        let parent = &state.windows[&id];
                        let x = parent.geometry.x as f64 + if corner % 2 == 0 { 100.0 } else { 300.0 };
                        let y = parent.geometry.y as f64 + if corner / 2 == 0 { 75.0 } else { 225.0 };
                        sock.send_pointer_button(0x110, true, x, y, Some(id), &mut state);
                        sock.send_pointer_button(0x110, false, x, y, Some(id), &mut state);
                        clicked = true;
                    }
                    let parent = &state.windows[&id];
                    for popup in &parent.popups {
                        let rect = sankasi_compositor::state::Rect {
                            x: parent.geometry.x + popup.position.0,
                            y: parent.geometry.y + popup.position.1,
                            width: popup.geometry.width, height: popup.geometry.height,
                        };
                        assert!(rect.width > 0 && rect.height > 0,
                                "{binary} corner {corner}: empty menu");
                        assert!(rect.x >= 0 && rect.y >= 0
                                && rect.x as u32 + rect.width <= 800
                                && rect.y as u32 + rect.height <= 600,
                                "{binary} corner {corner}: menu outside output: {rect:?}");
                        if popup.client_pixels.is_some() {
                            let frame = shell::capture_screenshot(&state).unwrap();
                            let count = fixture_pixels(&frame, 800, rect, colour);
                            last_menu = Some((rect, count));
                            if count * 2 >= rect.width as usize * rect.height as usize {
                                let expected_x = if corner % 2 == 0 { 0 } else { 400 };
                                let expected_y = if corner / 2 == 0 {
                                    (sankasi_compositor::windows::TOP_BAR_HEIGHT
                                     + sankasi_compositor::ssd::TITLEBAR_HEIGHT) as i32
                                } else { 300 };
                                assert_eq!((parent.geometry.x, parent.geometry.y), (expected_x, expected_y),
                                           "{binary} corner {corner}: parent was not at the tested edge");
                                assert_eq!(state.windows.len(), 1, "popup must not become an app window");
                                use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
                                let ctx = GlContext::new(None).expect("Mesa EGL is required for popup regression");
                                let target = OffscreenTarget::new(&ctx.gl, 800, 600).unwrap();
                                let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (800, 600), true).unwrap();
                                gpu.frame(&state, true, 0).unwrap();
                                assert!(gpu.layered_frames > 0, "exercise the native GPU popup layer path");
                                let gpu_frame = gpu.read_offscreen().unwrap();
                                let gpu_count = fixture_pixels(&gpu_frame, 800, rect, colour);
                                assert!(gpu_count * 2 >= rect.width as usize * rect.height as usize,
                                        "{binary} corner {corner}: GPU menu missing ({gpu_count} fixture pixels)");
                                eprintln!("{binary} corner {corner}: {rect:?}, CPU={count}, GPU={gpu_count} menu-colour pixels");
                                // A menu inherits its parent's capture exclusion.
                                state.windows.get_mut(&id).unwrap().protection = sankasi_compositor::or10::Protection::Protected;
                                let protected = shell::capture_screenshot(&state).unwrap();
                                assert_eq!(fixture_pixels(&protected, 800, rect, colour), 0);
                                gpu.frame(&state, true, 0).unwrap();
                                assert_eq!(fixture_pixels(&gpu.read_offscreen().unwrap(), 800, rect, colour), 0);
                                state.windows.get_mut(&id).unwrap().protection = sankasi_compositor::or10::Protection::Normal;
                                gpu.frame(&state, true, 0).unwrap();
                                assert!(fixture_pixels(&gpu.read_offscreen().unwrap(), 800, rect, colour) * 2
                                        >= rect.width as usize * rect.height as usize);
                                assert!(state.popup_grab.is_some(), "real menu must acquire its popup grab");
                                sock.send_keyboard_key(1, true, Some(id), &mut state);
                                for _ in 0..10 {
                                    sock.poll_clients(&mut state).unwrap();
                                    sock.send_frame_callbacks(
                                        Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                                    std::thread::sleep(Duration::from_millis(10));
                                }
                                assert!(state.windows[&id].popups.is_empty(), "Escape must dismiss the menu");
                                let dismissed = shell::capture_screenshot(&state).unwrap();
                                assert_eq!(fixture_pixels(&dismissed, 800, rect, colour), 0,
                                           "CPU frame retained dismissed menu pixels");
                                gpu.frame(&state, true, 0).unwrap();
                                assert_eq!(fixture_pixels(&gpu.read_offscreen().unwrap(), 800, rect, colour), 0,
                                           "GPU damage retained dismissed menu pixels");
                                observed = true;
                                break;
                            }
                        }
                    }
                }
                if observed { break; }
                assert!(child.0.as_mut().unwrap().try_wait().unwrap().is_none(),
                        "{binary} corner {corner}: client exited before drawing a menu");
                std::thread::sleep(Duration::from_millis(10));
            }
            if !observed {
                for window in state.windows.values() {
                    let buffer = sankasi_compositor::state::window_pixels(window).map(|p| {
                        let count = p.pixels.chunks_exact(4).filter(|pixel|
                            (0..3).all(|c| pixel[c].abs_diff(colour[c]) <= 20)).count();
                        (p.width, p.height, count)
                    });
                    eprintln!("{binary} corner {corner}: window {:?} {:?}, geometry {:?}, buffer {:?}, popups {:?}",
                              window.id, window.title, window.geometry, buffer, window.popups);
                }
            }
            assert!(placed && observed,
                    "{binary} corner {corner}: no popup with >=50% fixture colour in the composed output; placed={placed}, last={last_menu:?}");
            let mut process = child.take().unwrap();
            process.kill().unwrap();
            process.wait().unwrap();
            let cleanup = Instant::now() + Duration::from_secs(2);
            while !state.windows.is_empty() && Instant::now() < cleanup {
                sock.poll_clients(&mut state).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(state.windows.is_empty(), "closed client left a ghost window");
        }
    }
}
