//! BL1292: measure actual native bar control ink, not only drawing boxes.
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

// Half-coverage bounds reject faint antialias fringes but count real stroke edges.
fn assert_extent(points: &[(u32, u32)], scale: f32, center: (f64, f64), context: &str) {
    assert!(points.len() > 10, "missing {context}");
    let l = points.iter().map(|p| p.0).min().unwrap();
    let r = points.iter().map(|p| p.0).max().unwrap() + 1;
    let t = points.iter().map(|p| p.1).min().unwrap();
    let b = points.iter().map(|p| p.1).max().unwrap() + 1;
    let extent = (r - l).max(b - t) as f32 / scale;
    assert!(
        (extent - 18.).abs() <= 0.8,
        "{context} at {scale}: visible extent {extent}, bounds {l},{t},{r},{b}"
    );
    assert!(
        ((l + r) as f64 / 2. - center.0).abs() <= 1.0
            && ((t + b) as f64 / 2. - center.1).abs() <= 1.0,
        "{context} at {scale}: off-center bounds {l},{t},{r},{b}, center {center:?}"
    );
}

#[test]
fn bl1292_vectors_and_theme_icons_have_18px_ink_in_both_palettes() {
    use sankasi_top_bar_native::glyphs::*;
    for color in [[240, 242, 248], [24, 28, 36]] {
        for scale in [1., 1.25, 1.5, 2.] {
            for (name, themed) in [
                ("menu", false),
                ("bell", false),
                ("wifi", false),
                ("plug", false),
                ("volume-2", false),
                ("sliders", false),
                ("chevron-down", false),
                ("notifications-symbolic", true),
                ("network-wireless-offline-symbolic", true),
                ("audio-volume-high-symbolic", true),
                ("battery-full-symbolic", true),
            ] {
                let side = (40. * scale) as u32;
                let mut pm = tiny_skia::Pixmap::new(side, side).unwrap();
                // Exercise compact and bar roles consecutively, catching cache collisions.
                if themed {
                    assert!(draw_theme_glyph(&mut pm, name, 20., 20., color, 1., scale));
                    pm.fill(tiny_skia::Color::TRANSPARENT);
                    assert!(draw_bar_theme_glyph(
                        &mut pm, name, 20., 20., color, 1., scale
                    ));
                } else {
                    assert!(draw_bar_glyph(&mut pm, name, 20., 20., color, 1., scale));
                }
                let mut ink = Vec::new();
                for y in 0..side {
                    for x in 0..side {
                        if pm.pixel(x, y).unwrap().alpha() >= 128 {
                            ink.push((x, y));
                        }
                    }
                }
                assert_extent(
                    &ink,
                    scale,
                    ((20. * scale) as f64, (20. * scale) as f64),
                    name,
                );
            }
        }
    }
}

#[test]
fn bl1292_actual_bar_commits_18px_controls_inside_28px_targets_on_all_outputs() {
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
    let widths = [1280., 1280., 1920., 1280.];
    let outputs: Vec<_> = scales
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(i, (s, w))| OutputConfig {
            name: format!("BL1292-{i}"),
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
    let evidence = std::path::PathBuf::from(format!("/tmp/bl1292-{}", std::process::id()));
    std::fs::create_dir_all(&evidence).unwrap();
    for (i, scale) in scales.into_iter().enumerate() {
        let scale = scale as f32;
        let output = format!("sankasi-output-{i}");
        let layout: serde_json::Value = serde_json::from_slice(
            &std::fs::read(runtime.join(format!("sankasi/top-bar-layout-{output}.json"))).unwrap(),
        )
        .unwrap();
        let controls = layout.as_array().unwrap();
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
        // BL2979 leaves the app menu out of the bar until the focused app publishes one (none does in this test), so it is not among the
        // controls measured here; its 18 px glyph is measured by bl1013 and the layout tests
        for kind in [
            "notifications",
            "wifi",
            "volume",
            "power",
            "controlcenter",
        ] {
            let e = controls.iter().find(|e| e["kind"] == kind).unwrap();
            let x = e["x"].as_f64().unwrap();
            assert_eq!(e["w"].as_f64().unwrap(), 28., "{kind} hit target");
            assert_eq!(cb.height as f32 / scale, 28., "bar/target height");
            let mut ink = Vec::new();
            for y in 0..cb.height - 1 {
                let bg = cb.pixels
                    [((y * cb.width + (x * scale as f64).round() as u32) * 4 + 3) as usize]
                    as f64;
                for px in
                    ((x * scale as f64).round() as u32)..(((x + 28.) * scale as f64).round() as u32)
                {
                    let alpha = cb.pixels[((y * cb.width + px) * 4 + 3) as usize] as f64;
                    let coverage = (alpha - bg) / (255. - bg).max(1.);
                    // App-menu is disabled (50% opacity) without a focused app.
                    if coverage >= if kind == "appmenu" { 0.25 } else { 0.5 } {
                        ink.push((px, y));
                    }
                }
            }
            assert_extent(
                &ink,
                scale,
                ((x + 14.) * scale as f64, 14. * scale as f64),
                &format!("{output}/{kind}"),
            );
        }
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
    }
    eprintln!("BL1292 real SHM evidence: {}", evidence.display());
}
