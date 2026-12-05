//! BL1324: actual native bar buffers, hit targets and Show Desktop command.
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, OutputId, OutputInfo, ShellKind},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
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
        for (k, v) in &self.0 {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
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

#[test]
fn bl1324_show_desktop_has_visible_18px_artwork_in_both_themes() {
    for color in [[240, 242, 248], [24, 28, 36]] {
        for scale in [1., 1.25, 1.5, 2.] {
            let size = (40. * scale) as u32;
            let mut pm = tiny_skia::Pixmap::new(size, size).unwrap();
            sankasi_top_bar_native::glyphs::draw_show_desktop_icon(
                &mut pm, 20., 20., color, 1., scale,
            );
            let mut bounds = (size, size, 0, 0);
            for y in 0..size {
                for x in 0..size {
                    if pm.data()[((y * size + x) * 4 + 3) as usize] >= 128 {
                        bounds.0 = bounds.0.min(x);
                        bounds.1 = bounds.1.min(y);
                        bounds.2 = bounds.2.max(x + 1);
                        bounds.3 = bounds.3.max(y + 1);
                    }
                }
            }
            let want = (18. * scale).round() as u32;
            assert!(
                (bounds.2 - bounds.0).abs_diff(want) <= 1,
                "18px visible width at {scale}x: {bounds:?}"
            );
            assert!(
                (bounds.3 - bounds.1).abs_diff(want) <= 1,
                "18px visible height at {scale}x: {bounds:?}"
            );
            assert!(((bounds.0 + bounds.2) as f32 / 2. - 20. * scale).abs() <= 0.6);
            assert!(((bounds.1 + bounds.3) as f32 / 2. - 20. * scale).abs() <= 0.6);
            let alpha = |x: f32, y: f32| {
                pm.data()[((((y * scale) as u32) * size + (x * scale) as u32) * 4 + 3) as usize]
            };
            assert!(alpha(20., 17.) > 180, "arrow shaft is visible");
            assert!(alpha(20., 28.) > 100, "stand is visible");
            assert_eq!(
                alpha(15., 18.),
                0,
                "rectangle interior stays open away from the arrow"
            );
        }
    }
}

#[test]
fn bl1324_actual_bar_keeps_show_desktop_far_right_and_clicks_toggle_windows() {
    use sankasi_compositor::{
        state::{Rect, WindowId},
        windows,
    };
    use std::io::Read;
    use std::os::unix::net::UnixListener;
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("run");
    let config = root.path().join("config");
    let data = root.path().join("data");
    for p in [
        &runtime,
        &config.join("sankasi"),
        &data.join("applications"),
    ] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(
        config.join("sankasi/desktop.json"),
        r#"{"reduce_motion":true,"pinned_apps":[]}"#,
    )
    .unwrap();
    let keys = [
        "HOME",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_DATA_DIRS",
        "SANKASI_NO_XWAYLAND",
    ];
    let _env = Environment(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
    for (k, v) in [
        ("HOME", root.path()),
        ("XDG_RUNTIME_DIR", &runtime),
        ("XDG_CONFIG_HOME", &config),
        ("XDG_DATA_HOME", &data),
        ("XDG_DATA_DIRS", &data),
    ] {
        std::env::set_var(k, v);
    }
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let scales = [1., 1.25, 1.5, 2.];
    let widths = [640., 1280., 1920., 800.];
    let outputs: Vec<_> = scales
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(i, (s, w))| OutputConfig {
            name: format!("BL1324-{i}"),
            physical_size: ((w * s) as u32, (720. * s) as u32),
            scale: *s,
            ..Default::default()
        })
        .collect();
    let mut state = CompositorState::new(outputs[0].clone());
    let mut socket = WaylandSocket::bind_with_output(&outputs[0]).unwrap();
    socket.shell_filter_off_for_tests();
    for (i, o) in outputs.iter().enumerate().skip(1) {
        let position = (i as i32 * 1920, 0);
        state.outputs.push(OutputInfo {
            id: OutputId((i + 1) as u64),
            config: o.clone(),
            position,
            active: true,
            primary: false,
        });
        socket.add_output(o, position);
    }
    std::fs::create_dir_all(runtime.join("sankasi")).unwrap();
    let listener = UnixListener::bind(runtime.join("sankasi/launch.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let log = root.path().join("bar.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    loop {
        tick(&mut socket, &mut state);
        let ready = (0..4).all(|i| {
            runtime
                .join(format!("sankasi/top-bar-layout-sankasi-output-{i}.json"))
                .exists()
        }) && state
            .shell_surfaces
            .values()
            .filter(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .count()
            == 4;
        if ready {
            for _ in 0..5 {
                tick(&mut socket, &mut state);
            }
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30) && child.0.try_wait().unwrap().is_none(),
            "bars must commit: {}",
            std::fs::read_to_string(&log).unwrap()
        );
    }
    let evidence = std::path::PathBuf::from(format!("/tmp/bl1324-{}", std::process::id()));
    std::fs::create_dir_all(&evidence).unwrap();
    let mut targets = Vec::new();
    for i in 0..4 {
        let output = format!("sankasi-output-{i}");
        let layout: serde_json::Value = serde_json::from_slice(
            &std::fs::read(runtime.join(format!("sankasi/top-bar-layout-{output}.json"))).unwrap(),
        )
        .unwrap();
        let controls = layout.as_array().unwrap();
        let show: Vec<_> = controls
            .iter()
            .filter(|e| e["kind"] == "showdesktop")
            .collect();
        assert_eq!(show.len(), 1);
        let x = show[0]["x"].as_f64().unwrap();
        let width = show[0]["w"].as_f64().unwrap();
        assert_eq!(width, 28.);
        assert_eq!(
            x + width,
            widths[i] - 8.,
            "far-right 8px gutter on output {i}"
        );
        assert!(
            controls
                .iter()
                .filter(|e| e["kind"] != "title")
                .all(|e| e["x"].as_f64().unwrap() <= x),
            "no control to the right"
        );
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
            .unwrap();
        let cb = bar.client_pixels.as_ref().unwrap();
        let scale = scales[i];
        let (left, right) = (
            ((x + 5.) * scale).round() as u32,
            ((x + 23.) * scale).round() as u32,
        );
        let mut ink = Vec::new();
        for y in 0..cb.height {
            for px in ((x * scale).round() as u32)..(((x + 28.) * scale).round() as u32) {
                // Recover glyph coverage above the bar's translucent backdrop;
                // half-covered AA edges count, just as in the direct glyph test.
                let bg = cb.pixels[((y * cb.width + (x * scale).round() as u32) * 4 + 3) as usize]
                    as f64;
                let alpha = cb.pixels[((y * cb.width + px) * 4 + 3) as usize] as f64;
                if (alpha - bg) / (255. - bg).max(1.) >= 0.5 {
                    ink.push((px, y));
                }
            }
        }
        assert!(
            ink.len() > 30,
            "actual Show Desktop artwork is present, output {i}"
        );
        let l = ink.iter().map(|p| p.0).min().unwrap();
        let r = ink.iter().map(|p| p.0).max().unwrap() + 1;
        let t = ink.iter().map(|p| p.1).min().unwrap();
        let b = ink.iter().map(|p| p.1).max().unwrap() + 1;
        let want = (18. * scale).round() as u32;
        assert!(
            (r - l).abs_diff(want) <= 1 && (b - t).abs_diff(want) <= 1,
            "committed 18x18 artwork: output {i}, bounds {l},{t},{r},{b}"
        );
        assert!(l.abs_diff(left) <= 1 && r.abs_diff(right) <= 1);
        assert!(
            ((t + b) as f64 / 2. - 14. * scale).abs() <= 0.75,
            "vertically centered"
        );
        let mut enc = png::Encoder::new(
            std::fs::File::create(evidence.join(format!("bar-{i}.png"))).unwrap(),
            cb.width,
            cb.height,
        );
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&cb.pixels)
            .unwrap();
        targets.push((bar.id, x + 14.));
    }
    // The actual bar click emits the existing production command. Apply it at
    // the compositor's normal dispatch boundary and observe real window state.
    for id in [9001, 9002, 9003] {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("Fixture {id}"),
            Rect {
                x: 100,
                y: 120,
                width: 300,
                height: 200,
            },
            format!("bl1324-{id}"),
        );
    }
    state.windows.get_mut(&WindowId(9003)).unwrap().minimized = true;
    for (index, (bar, x)) in [targets[0], targets[3]].into_iter().enumerate() {
        for event in [None, Some((0x110, true)), Some((0x110, false))] {
            socket.send_pointer_to_layer(bar, (0, 0), x, 14., event);
        }
        let started = Instant::now();
        let mut command = String::new();
        loop {
            tick(&mut socket, &mut state);
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(1)))
                        .unwrap();
                    stream.read_to_string(&mut command).unwrap();
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => panic!("{e}"),
            }
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "real button must emit show-desktop: {}",
                std::fs::read_to_string(&log).unwrap()
            );
        }
        assert_eq!(command, "show-desktop\n");
        windows::show_desktop_toggle(&mut state);
        // BL2529: the minimizing is staggered (20 ms a window); let the queue run out
        let settle = Instant::now();
        while !state.show_desktop_stagger_queue.is_empty() && settle.elapsed() < Duration::from_secs(2) {
            windows::drain_show_desktop_stagger(&mut state);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.windows[&WindowId(9001)].minimized, index == 0);
        assert_eq!(state.windows[&WindowId(9002)].minimized, index == 0);
        assert!(
            state.windows[&WindowId(9003)].minimized,
            "previously minimized window stays hidden on restore"
        );
        assert_eq!(state.show_desktop, index == 0);
    }
    println!("BL1324 native evidence: {}", evidence.display());
}
