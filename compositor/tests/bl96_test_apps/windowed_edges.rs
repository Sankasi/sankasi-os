use super::*;

/// Unlike the historical combined smoke test, every case requires that the
/// selected real toolkit paints its menu at the selected output corner.
#[test]
#[serial_test::serial]
fn bl96_each_toolkit_draws_menu_at_all_output_corners() {
    let src_dir = build_windowed_clients();
    let runtime = std::env::temp_dir().join(format!("bl96-edges-{}", std::process::id()));
    std::fs::create_dir_all(&runtime).unwrap();
    let _environment = MenuEnvironment {
        runtime: runtime.clone(),
        old_runtime: std::env::var_os("XDG_RUNTIME_DIR"),
        old_socket: sankasi_env::var_os("SANKASI_WAYLAND_SOCKET"),
    };
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    for (toolkit, binary, color) in [
        ("GTK3", "bl96_gtk3_windowed_menu", [0x33u8, 0xaa, 0x33]),
        ("Qt6", "bl96_qt6_windowed_menu", [0xccu8, 0x55, 0x00]),
    ] {
        for corner in 0..4 {
            std::env::set_var("SANKASI_WAYLAND_SOCKET", format!("bl96-{toolkit}-{corner}"));
            let out = OutputConfig {
                name: "bl96-edges".into(),
                physical_size: (800, 600),
                scale: 1.0,
                refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
            sock.shell_filter_off_for_tests();
            let mut child = Kill::new(
                Command::new(src_dir.join(binary))
                    .env("WAYLAND_DISPLAY", sock.socket_path())
                    .env("XDG_RUNTIME_DIR", &runtime)
                    .env("GDK_BACKEND", "wayland")
                    .env("QT_QPA_PLATFORM", "wayland")
                    .env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
                    .env("DBUS_SESSION_BUS_ADDRESS", "")
                    .env("BL96_WINDOWED_CORNER", corner.to_string())
                    .stdout(Stdio::null())
                    .stderr(Stdio::inherit())
                    .spawn()
                    .unwrap(),
            );
            let start = Instant::now();
            let mut painted = false;
            let mut clicked = false;
            while start.elapsed() < Duration::from_secs(12) {
                sock.poll_clients(&mut state).unwrap();
                sock.send_configures(&mut state);
                sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                // Wayland clients cannot position their own toplevels. Place
                // the real mapped parent before opening its menu.
                for ws in state.windows.values_mut() {
                    if ws.popups.is_empty() {
                        ws.geometry.x = if corner % 2 == 0 {
                            0
                        } else {
                            800 - ws.geometry.width as i32
                        };
                        ws.geometry.y = if corner < 2 {
                            40
                        } else {
                            600 - ws.geometry.height as i32
                        };
                    }
                }
                if !clicked {
                    if let Some(ws) = state.windows.values().find(|w| {
                        w.client_pixels.as_ref().is_some_and(|p| {
                            p.width / p.scale.max(1) == w.geometry.width
                                && p.height / p.scale.max(1) == w.geometry.height
                        })
                    }) {
                        let id = ws.id;
                        let g = ws.geometry;
                        let x = (g.x + g.width as i32 * (if corner % 2 == 0 { 1 } else { 3 }) / 4)
                            as f64;
                        let y =
                            (g.y + g.height as i32 * (if corner < 2 { 1 } else { 3 }) / 4) as f64;
                        sock.send_pointer_button(0x111, true, x, y, Some(id), &mut state);
                        sock.send_pointer_button(0x111, false, x, y, Some(id), &mut state);
                        clicked = true;
                    }
                }
                if state.windows.values().all(|w| w.popups.is_empty()) {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                let frame = shell::capture_screenshot(&state).unwrap();
                for ws in state.windows.values() {
                    for popup in &ws.popups {
                        // xdg_popup geometry is parent-local, not output-local.
                        let x = ws.geometry.x + popup.position.0;
                        let y = ws.geometry.y + popup.position.1;
                        let w = popup.geometry.width;
                        let h = popup.geometry.height;
                        assert!(
                            w > 0
                                && h > 0
                                && x >= 0
                                && y >= 0
                                && x + w as i32 <= 800
                                && y + h as i32 <= 600,
                            "{toolkit} corner {corner}: popup outside output: ({x},{y}) {w}x{h}"
                        );
                        assert_eq!(x + w as i32 / 2 >= 400, corner % 2 == 1,
                            "{toolkit} corner {corner}: popup ({x},{y}) {w}x{h} is in the wrong output half horizontally");
                        assert_eq!(y + h as i32 / 2 >= 300, corner >= 2,
                            "{toolkit} corner {corner}: popup is in the wrong output half vertically");
                        assert!(if corner % 2 == 0 { x <= 32 } else { 800 - x - w as i32 <= 32 },
                            "{toolkit} corner {corner}: menu is not near the selected horizontal output edge");
                        // The desktop reserves up to 60 px above client windows.
                        assert!(if corner < 2 { y <= 92 } else { 600 - y - h as i32 <= 32 },
                            "{toolkit} corner {corner}: menu is not near the selected vertical output edge");
                        if let Some(buffer) = &popup.client_pixels {
                            assert_eq!((buffer.width / buffer.scale, buffer.height / buffer.scale), (w, h),
                                "{toolkit}: shadow margins must not displace or enlarge menu content");
                        }
                        let mut known_pixels = 0u64;
                        for row in y as u32..y as u32 + h {
                            for col in x as u32..x as u32 + w {
                                let offset = ((row * 800 + col) * 4) as usize;
                                if (0..3).all(|c| frame[offset + c].abs_diff(color[c]) <= 12) {
                                    known_pixels += 1;
                                }
                            }
                        }
                        if known_pixels * 100 >= w as u64 * h as u64 * 80 {
                            painted = true;
                            eprintln!("BL96 {toolkit} corner {corner}: {known_pixels}/{} known menu pixels at ({x},{y})", w*h);
                        }
                    }
                }
                if painted {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            eprintln!(
                "{toolkit} corner {corner} clicked={clicked} windows: {:?}",
                state
                    .windows
                    .values()
                    .map(|w| (
                        &w.title,
                        &w.geometry,
                        w.popups.len(),
                        w.client_pixels
                            .as_ref()
                            .map(|p| (p.width, p.height, p.scale))
                    ))
                    .collect::<Vec<_>>()
            );
            assert!(painted, "{toolkit} corner {corner}: no mapped, on-screen menu with >=80% known client colour");
            assert_eq!(
                state.windows.len(),
                1,
                "{toolkit}: menus must be popups, not extra toplevels"
            );
            if let Some(mut process) = child.take() {
                process.kill().unwrap();
                process.wait().unwrap();
            }
            let close_start = Instant::now();
            while !state.windows.is_empty() && close_start.elapsed() < Duration::from_secs(3) {
                sock.poll_clients(&mut state).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                state.windows.is_empty(),
                "{toolkit}: disconnected parent/popup pixels remained registered"
            );
        }
    }
}

struct MenuEnvironment {
    runtime: std::path::PathBuf,
    old_runtime: Option<std::ffi::OsString>,
    old_socket: Option<std::ffi::OsString>,
}
impl Drop for MenuEnvironment {
    fn drop(&mut self) {
        for (key, old) in [
            ("XDG_RUNTIME_DIR", &self.old_runtime),
            ("SANKASI_WAYLAND_SOCKET", &self.old_socket),
        ] {
            if let Some(value) = old {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
        let _ = std::fs::remove_dir_all(&self.runtime);
    }
}

fn build_windowed_clients() -> std::path::PathBuf {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bl96_test_apps");
    for (package, name, source, compiler) in [
        (
            "gtk+-3.0",
            "bl96_gtk3_windowed_menu",
            "gtk3_windowed_menu.c",
            "gcc",
        ),
        (
            "Qt6Widgets",
            "bl96_qt6_windowed_menu",
            "qt6_windowed_menu.cpp",
            "g++",
        ),
    ] {
        let flags = |kind| {
            let result = Command::new("pkg-config")
                .args([kind, package])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "missing native test client dependency: {package}"
            );
            String::from_utf8(result.stdout)
                .unwrap()
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>()
        };
        let mut cflags = flags("--cflags");
        cflags.push("-fPIC".into());
        let libraries = flags("--libs");
        ensure_binary(
            &directory,
            name,
            source,
            compiler,
            &cflags.iter().map(String::as_str).collect::<Vec<_>>(),
            &libraries.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }
    directory
}
