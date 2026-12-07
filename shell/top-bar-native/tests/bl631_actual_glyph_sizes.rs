//! Measure the actual native bar/launcher SHM commits, not a duplicate renderer.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, OutputId, OutputInfo, ShellKind},
    wayland_socket::WaylandSocket,
};
use std::{
    collections::VecDeque,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const INK: [u8; 3] = [18, 188, 210];
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(name, value);
            } else {
                std::env::remove_var(name);
            }
        }
    }
}
fn tick(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.sync_window_list(state);
    socket.send_configures(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(10));
}
fn save(path: &std::path::Path, pixels: &[u8], width: u32, height: u32) {
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(pixels)
        .unwrap();
}
fn bounds(pixels: &[u8], width: u32, height: u32) -> (u32, u32, u32, u32) {
    let mut found = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let p = &pixels[((y * width + x) * 4) as usize..][..4];
            if (0..3).all(|c| p[c].abs_diff(INK[c]) <= 2) && p[3] > 200 {
                found.push((x, y));
            }
        }
    }
    assert!(
        !found.is_empty(),
        "the application's actual Icon= image must reach the committed surface"
    );
    (
        found.iter().map(|p| p.0).min().unwrap(),
        found.iter().map(|p| p.1).min().unwrap(),
        found.iter().map(|p| p.0).max().unwrap() + 1,
        found.iter().map(|p| p.1).max().unwrap() + 1,
    )
}
fn nine_dots(pixels: &[u8], width: u32, scale: f64) {
    let (left, right, top, bottom) = (
        (8.0 * scale).round() as u32,
        (36.0 * scale).round() as u32,
        (2.0 * scale).round() as u32,
        (26.0 * scale).round() as u32,
    );
    let background = &pixels[(left * 4) as usize..][..3];
    let mut points = std::collections::HashSet::new();
    for y in top..bottom {
        for x in left..right {
            let p = &pixels[((y * width + x) * 4) as usize..][..3];
            if (0..3)
                .map(|c| p[c].abs_diff(background[c]) as u32)
                .sum::<u32>()
                > 240
            {
                points.insert((x, y));
            }
        }
    }
    let mut components = Vec::new();
    while let Some(start) = points.iter().copied().next() {
        points.remove(&start);
        let mut q = VecDeque::from([start]);
        let mut component = vec![start];
        while let Some((x, y)) = q.pop_front() {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let next = ((x as i32 + dx) as u32, (y as i32 + dy) as u32);
                    if points.remove(&next) {
                        q.push_back(next);
                        component.push(next);
                    }
                }
            }
        }
        components.push(component);
    }
    assert_eq!(
        components.len(),
        9,
        "the leftmost launcher must be nine distinct round dots at {scale}x"
    );
    for c in components {
        let w = c.iter().map(|p| p.0).max().unwrap() - c.iter().map(|p| p.0).min().unwrap() + 1;
        let h = c.iter().map(|p| p.1).max().unwrap() - c.iter().map(|p| p.1).min().unwrap() + 1;
        assert!(
            (w as f64 - 4.0 * scale).abs() <= 2.0 && (h as f64 - 4.0 * scale).abs() <= 2.0,
            "round 4px launcher dots, got {w}x{h} at {scale}x"
        );
    }
}
#[test]
fn bl631_actual_outputs_commit_22px_pins_32px_launcher_icons_and_nine_dots() {
    let root = tempfile::Builder::new()
        .prefix("bl631-cx4-")
        .tempdir()
        .unwrap()
        .keep();
    eprintln!("BL631 evidence: {}", root.display());
    let runtime = root.as_path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    let config = root.as_path().join("config");
    std::fs::create_dir_all(config.join("sankasi")).unwrap();
    let data = root.as_path().join("data");
    std::fs::create_dir_all(data.join("applications")).unwrap();
    // Full-bleed Sankasi artwork calibrates the requested canvas size. Other
    // themes intentionally use the existing 84% optical-ink normalization.
    let icon = root.join("icons/Sankasi/scalable/apps/fixture.svg");
    std::fs::create_dir_all(icon.parent().unwrap()).unwrap();
    std::fs::write(&icon,r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path fill="#12bcd2" d="M0 0h32v32H0z M10 10v12h12V10z" fill-rule="evenodd"/></svg>"##).unwrap();
    std::fs::write(
        data.join("applications/bl631-glyph.desktop"),
        format!(
            "[Desktop Entry]\nType=Application\nName=BL631 Glyph\nExec=/bin/true\nIcon={}\n",
            icon.display()
        ),
    )
    .unwrap();
    std::fs::write(
        config.join("sankasi/desktop.json"),
        r#"{"pinned_apps":["bl631-glyph"],"reduce_motion":true}"#,
    )
    .unwrap();
    let _env = Environment(
        [
            "XDG_RUNTIME_DIR",
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "SANKASI_NO_XWAYLAND",
        ]
        .into_iter()
        .map(|k| (k, sankasi_env::var_os(k)))
        .collect(),
    );
    for (k, v) in [
        ("XDG_RUNTIME_DIR", runtime.as_path()),
        ("HOME", root.as_path()),
        ("XDG_CONFIG_HOME", config.as_path()),
        ("XDG_DATA_HOME", data.as_path()),
        ("XDG_DATA_DIRS", data.as_path()),
    ] {
        std::env::set_var(k, v);
    }
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let scales = [1.0, 1.25, 1.5, 2.0];
    let configs: Vec<_> = scales
        .iter()
        .enumerate()
        .map(|(i, s)| OutputConfig {
            name: format!("BL631-{i}"),
            physical_size: ((1280.0 * s) as u32, (720.0 * s) as u32),
            scale: *s,
            refresh_hz: 60,
            ..Default::default()
        })
        .collect();
    let mut state = CompositorState::new(configs[0].clone());
    let mut socket = WaylandSocket::bind_with_output(&configs[0]).unwrap();
    socket.shell_filter_off_for_tests();
    for (i, config) in configs.iter().enumerate().skip(1) {
        let position = (i as i32 * 1280, 0);
        state.outputs.push(OutputInfo {
            id: OutputId((i + 1) as u64),
            config: config.clone(),
            position,
            active: true,
            primary: false,
        });
        socket.add_output(config, position);
    }
    let log = root.as_path().join("bar.log");
    eprintln!(
        "BL631 actual bar binary: {}",
        env!("CARGO_BIN_EXE_sankasi-top-bar")
    );
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("RUST_LOG", "info")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    loop {
        tick(&mut socket, &mut state);
        let bars = state
            .shell_surfaces
            .values()
            .filter(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .count();
        let pins_loaded = (0..4).all(|i| {
            std::fs::read_to_string(
                runtime
                    .join("sankasi")
                    .join(format!("top-bar-layout-sankasi-output-{i}.json")),
            )
            .is_ok_and(|text| text.contains("bl631-glyph"))
        });
        if bars == 4 && pins_loaded {
            // Layout dumps are written immediately before committing each frame.
            for _ in 0..3 {
                tick(&mut socket, &mut state);
            }
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30) && child.0.try_wait().unwrap().is_none(),
            "four native bars must draw: {}",
            std::fs::read_to_string(&log).unwrap()
        );
    }
    for (i, scale) in scales.into_iter().enumerate() {
        let output = format!("sankasi-output-{i}");
        let bar = state
            .shell_surfaces
            .values()
            .find(|s| {
                s.kind == ShellKind::TopBar
                    && s.output_id
                        .as_ref()
                        .map(|id| id.0.as_str())
                        .unwrap_or("sankasi-output-0")
                        == output
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing bar for {output}: {:?}",
                    state
                        .shell_surfaces
                        .values()
                        .filter(|s| s.kind == ShellKind::TopBar)
                        .map(|s| (&s.output_id, s.geometry))
                        .collect::<Vec<_>>()
                )
            });
        let bar_id = bar.id;
        let pixels = bar.client_pixels.as_ref().unwrap();
        // BL1315: measure actual layer-shell geometry, reservation, and SHM commits
        // on the primary and secondary outputs (not the legacy duplicate painter).
        // BL4395 superseded BL1315's 28px with 36px bar height.
        assert_eq!(bar.geometry.height, 36, "BL4395: logical bar height at {scale}x");
        assert_eq!(bar.exclusive_zone_px, 36, "BL4395: workspace reservation at {scale}x");
        assert_eq!(pixels.height, (36.0 * scale).round() as u32,
            "BL4395: actual native buffer must have 36/45/54/72 physical rows");
        assert_eq!(pixels.pixels.len(), (pixels.width * pixels.height * 4) as usize);
        if let Some((_, height)) = bar.client_dest {
            // BL4395 superseded BL1315's 28px with 36px bar height.
            assert_eq!(height, 36, "BL4395: fractional viewport keeps logical height");
        }
        eprintln!("BL631 checking pinned icon {i} at {scale}x");
        save(
            &root.join(format!("bar-{i}.png")),
            &pixels.pixels,
            pixels.width,
            pixels.height,
        );
        let b = bounds(&pixels.pixels, pixels.width, pixels.height);
        // BL4395 scaled bar from 28→36 px; pinned icon scaled proportionally to 24 px logical.
        let expected = (24.0 * scale).round() as u32;
        assert_eq!(
            (b.2 - b.0, b.3 - b.1),
            (expected, expected),
            "actual pinned icon at {scale}x"
        );
        assert!(
            ((b.0 + b.2) as f64 / 2.0 - 109.0 * scale).abs() <= 0.5
                && ((b.1 + b.3) as f64 / 2.0 - 18.0 * scale).abs() <= 0.5,
            "24px icon centred in 36px target: {b:?}"
        );
        nine_dots(&pixels.pixels, pixels.width, scale);
        // BL4395: pointer enters the launcher icon region at scaled coordinates.
        socket.send_pointer_to_layer(bar_id, (0, 0), 28.0, 18.0, None);
        socket.send_pointer_to_layer(bar_id, (0, 0), 28.0, 18.0, Some((0x110, true)));
        socket.send_pointer_to_layer(bar_id, (0, 0), 28.0, 18.0, Some((0x110, false)));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            tick(&mut socket, &mut state);
            if let Some(popup) = state.shell_surfaces.values().find(|s| {
                s.namespace == "sankasi-launcher"
                    && s.client_pixels.as_ref().is_some_and(|pixels| {
                        pixels
                            .pixels
                            .chunks_exact(4)
                            .any(|p| (0..3).all(|c| p[c].abs_diff(INK[c]) <= 2) && p[3] > 200)
                    })
            }) {
                let pixels = popup.client_pixels.as_ref().unwrap();
                eprintln!("BL631 checking launcher icon {i} at {scale}x");
                save(
                    &root.join(format!("launcher-{i}.png")),
                    &pixels.pixels,
                    pixels.width,
                    pixels.height,
                );
                let b = bounds(&pixels.pixels, pixels.width, pixels.height);
                let expected = (32.0 * scale).round() as u32;
                assert_eq!(
                    (b.2 - b.0, b.3 - b.1),
                    (expected, expected),
                    "actual launcher icon at {scale}x"
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "actual launcher must commit: {}",
                std::fs::read_to_string(&log).unwrap()
            );
        }
        socket.send_keyboard_key(1, true, None, &mut state);
        socket.send_keyboard_key(1, false, None, &mut state);
        let deadline = Instant::now() + Duration::from_secs(5);
        while state
            .shell_surfaces
            .values()
            .any(|s| s.namespace == "sankasi-launcher")
        {
            tick(&mut socket, &mut state);
            assert!(Instant::now() < deadline, "Escape closes the launcher");
        }
        // BL1880: Escape returns the keyboard focus to the Launcher button (its ring); the bar then asks the compositor to keep the keyboard
        // on it (the main loop does that), and a second Escape gives the keys back to the window, which ends the ring: the next output's
        // bar is measured as it is at rest
        socket.focus_top_bar();
        for _ in 0..10 {
            tick(&mut socket, &mut state);
        }
        socket.unfocus_top_bar(&mut state);
        // give every output's bar the time to repaint without the ring before the next one is measured
        let settle = Instant::now() + Duration::from_millis(500);
        while Instant::now() < settle {
            tick(&mut socket, &mut state);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
