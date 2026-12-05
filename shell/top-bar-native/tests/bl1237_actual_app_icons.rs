//! BL1237: measure padded SVG/PNG artwork in the real bar's committed SHM buffers.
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
fn ink_bounds(pixels: &[u8], width: u32, height: u32, color: [u8; 3]) -> (u32, u32, u32, u32) {
    let (mut l, mut t, mut r, mut b) = (width, height, 0, 0);
    for y in 0..height {
        for x in 0..width {
            let p = &pixels[((y * width + x) * 4) as usize..][..4];
            // Recover source coverage from the committed premultiplied bar.
            // Count the antialiased body at half coverage, not only exact solid
            // RGB pixels (which would discard the visible edge on fractional fits).
            let bg = &pixels[(y * width * 4) as usize..][..4];
            let coverage = (p[3] as f32 - bg[3] as f32) / (255 - bg[3]).max(1) as f32;
            if coverage >= 0.5
                && (0..3).all(|c| {
                    let expected = bg[c] as f32 * (1.0 - coverage) + color[c] as f32 * coverage;
                    (p[c] as f32 - expected).abs() <= 3.0
                })
            {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
        }
    }
    assert!(
        r > l && b > t,
        "actual application artwork must reach the committed bar"
    );
    (l, t, r, b)
}
fn png(path: &std::path::Path, pixels: &[u8], w: u32, h: u32) {
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(pixels).unwrap();
}
#[test]
fn bl1237_native_padded_icons_are_20px_with_six_px_target_gaps_on_every_output() {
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
    let colors = [[18, 188, 210], [200, 90, 40], [80, 190, 60]];
    let first = root.path().join("Sankasi/padded.svg");
    std::fs::create_dir_all(first.parent().unwrap()).unwrap();
    std::fs::write(&first,r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><path fill="#12bcd2" d="M24 24h80v80H24z M48 48v32h32V48z" fill-rule="evenodd"/></svg>"##).unwrap();
    let second = root.path().join("wide.svg");
    std::fs::write(&second,r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><rect x="24" y="44" width="80" height="40" fill="#c85a28"/></svg>"##).unwrap();
    let third = root.path().join("padded.png");
    let mut pixels = vec![0; 96 * 96 * 4];
    for y in 24..72 {
        for x in 24..72 {
            pixels[(y * 96 + x) * 4..(y * 96 + x + 1) * 4].copy_from_slice(&[80, 190, 60, 255]);
        }
    }
    png(&third, &pixels, 96, 96);
    let paths = [first, second, third];
    let ids = ["bl1237-first", "bl1237-wide", "bl1237-png"];
    for (id, icon) in ids.iter().zip(&paths) {
        std::fs::write(
            data.join("applications").join(format!("{id}.desktop")),
            format!(
                "[Desktop Entry]\nType=Application\nName={id}\nIcon={}\nExec=/usr/bin/touch {}\n",
                icon.display(),
                root.path().join(format!("clicked-{id}")).display()
            ),
        )
        .unwrap();
    }
    std::fs::write(
        config.join("sankasi/desktop.json"),
        serde_json::to_vec(&serde_json::json!({"pinned_apps":ids,"reduce_motion":true})).unwrap(),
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
    let outputs: Vec<_> = scales
        .iter()
        .enumerate()
        .map(|(i, s)| OutputConfig {
            name: format!("BL1237-{i}"),
            physical_size: ((1280. * s) as u32, (720. * s) as u32),
            scale: *s,
            ..Default::default()
        })
        .collect();
    let mut state = CompositorState::new(outputs[0].clone());
    let mut socket = WaylandSocket::bind_with_output(&outputs[0]).unwrap();
    socket.shell_filter_off_for_tests();
    for (i, o) in outputs.iter().enumerate().skip(1) {
        let position = (i as i32 * 1280, 0);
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
        if (0..4).all(|i| {
            std::fs::read_to_string(
                runtime.join(format!("sankasi/top-bar-layout-sankasi-output-{i}.json")),
            )
            .is_ok_and(|s| ids.iter().all(|id| s.contains(id)))
        }) && state
            .shell_surfaces
            .values()
            .filter(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .count()
            == 4
            // Layout publication precedes wl_surface.commit. Wait for each
            // actual SHM buffer to contain all fixture apps, not an older
            // startup frame with the default pins.
            && state.shell_surfaces.values().filter(|s| s.kind == ShellKind::TopBar)
                .filter_map(|s| s.client_pixels.as_ref()).all(|cb| colors.iter().all(|color| {
                    cb.pixels.chunks_exact(4).any(|p| p[3] > 200
                        && (0..3).all(|c| p[c].abs_diff(color[c]) <= 3))
                }))
        {
            for _ in 0..3 {
                tick(&mut socket, &mut state);
            }
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30) && child.0.try_wait().unwrap().is_none(),
            "four bars must commit: {}",
            std::fs::read_to_string(&log).unwrap()
        );
    }
    let evidence = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bl1237-native");
    std::fs::create_dir_all(&evidence).unwrap();
    let mut measurements = Vec::new();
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
            .unwrap();
        let cb = bar.client_pixels.as_ref().unwrap();
        let layout: serde_json::Value = serde_json::from_slice(
            &std::fs::read(runtime.join(format!("sankasi/top-bar-layout-{output}.json"))).unwrap(),
        )
        .unwrap();
        let apps: Vec<_> = layout
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["kind"] == "appicon")
            .collect();
        assert_eq!(apps.len(), 3);
        for pair in apps.windows(2) {
            assert_eq!(
                pair[1]["x"].as_f64().unwrap()
                    - (pair[0]["x"].as_f64().unwrap() + pair[0]["w"].as_f64().unwrap()),
                6.,
                "app targets need a deliberate six px gutter"
            );
        }
        png(
            &evidence.join(format!("bar-{i}.png")),
            &cb.pixels,
            cb.width,
            cb.height,
        );
        for (j, color) in colors.into_iter().enumerate() {
            eprintln!(
                "BL1237 measure scale={scale} app={} colour={color:?}",
                ids[j]
            );
            let (l, t, r, b) = ink_bounds(&cb.pixels, cb.width, cb.height, color);
            // BL1520 (later, design review 27 Nov): the app's own colour icon is 20 px logical (40 px at 2x), still fitted to its visible ink
            let want = (20. * scale).round() as u32;
            assert!(
                (r - l).abs_diff(want) <= 1,
                "{scale}x icon {j}: visible width {} must be {want}, not a padded canvas",
                r - l
            );
            let want_h = if j == 1 {
                (10. * scale).round() as u32
            } else {
                want
            };
            assert!(
                (b - t).abs_diff(want_h) <= 1,
                "preserve artwork aspect ratio: {l},{t},{r},{b}"
            );
            let centre = apps[j]["x"].as_f64().unwrap() + apps[j]["w"].as_f64().unwrap() / 2.;
            assert!(
                ((l + r) as f64 / 2. - centre * scale).abs() <= 0.75
                    && ((t + b) as f64 / 2. - 14. * scale).abs() <= 0.75,
                "optical artwork centred: {l},{t},{r},{b}"
            );
            assert!(t > 0 && b < cb.height, "no top/bottom clipping");
            measurements.push(serde_json::json!({"scale":scale,"app":ids[j],"ink_bounds":[l,t,r,b],"target_x":apps[j]["x"],"target_w":apps[j]["w"]}));
        }
        png(
            &evidence.join(format!("bar-{i}.png")),
            &cb.pixels,
            cb.width,
            cb.height,
        );
    }
    // A click at the centre of the newly spaced third target must launch that app.
    let bar = state
        .shell_surfaces
        .values()
        .find(|s| {
            s.kind == ShellKind::TopBar
                && s.output_id
                    .as_ref()
                    .map(|id| id.0.as_str())
                    .unwrap_or("sankasi-output-0")
                    == "sankasi-output-0"
        })
        .unwrap();
    let id = bar.id;
    let layout: serde_json::Value = serde_json::from_slice(
        &std::fs::read(runtime.join("sankasi/top-bar-layout-sankasi-output-0.json")).unwrap(),
    )
    .unwrap();
    let third = layout
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["app"] == ids[2])
        .unwrap();
    let x = third["x"].as_f64().unwrap() + third["w"].as_f64().unwrap() / 2.;
    for event in [None, Some((0x110, true)), Some((0x110, false))] {
        socket.send_pointer_to_layer(id, (0, 0), x, 14., event);
    }
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && !root.path().join(format!("clicked-{}", ids[2])).exists() {
        tick(&mut socket, &mut state);
    }
    assert!(
        root.path().join(format!("clicked-{}", ids[2])).exists(),
        "click must launch the actual third pin"
    );
    assert!(
        !root.path().join(format!("clicked-{}", ids[0])).exists()
            && !root.path().join(format!("clicked-{}", ids[1])).exists(),
        "no neighbouring pin launched"
    );
    std::fs::write(
        evidence.join("measurements.json"),
        serde_json::to_vec_pretty(&measurements).unwrap(),
    )
    .unwrap();
}
