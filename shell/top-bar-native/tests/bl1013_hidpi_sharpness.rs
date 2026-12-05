//! TB9/BL1013: measure actual native glyph edges in a 4K scale-2 bar buffer.
use sankasi_top_bar_native::glyphs;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
const WIDTH: u32 = 3840;
const HEIGHT: u32 = 56;
const CENTRE: (f32, f32) = (54.0, 14.0);
const ICONS: [&str; 9] = [
    "app-menu",
    "bell",
    "wifi",
    "volume-2",
    "plug",
    "sliders",
    "chevron-down",
    "launcher-dots",
    "show-desktop",
];

fn frame(name: &str, scale: f32) -> Pixmap {
    let mut pm = Pixmap::new((1920.0 * scale) as u32, (28.0 * scale) as u32).unwrap();
    match name {
        "launcher-dots" => {
            glyphs::draw_launcher_dots(&mut pm, CENTRE.0, CENTRE.1, [255; 3], 1.0, scale)
        }
        "show-desktop" => {
            glyphs::draw_show_desktop_icon(&mut pm, CENTRE.0, CENTRE.1, [255; 3], 1.0, scale)
        }
        _ => assert!(glyphs::draw_bar_glyph(
            &mut pm, name, CENTRE.0, CENTRE.1, [255; 3], 1.0, scale
        )),
    }
    pm
}
fn alias_fraction(pm: &Pixmap) -> f32 {
    let (mut worst, mut nonempty) = (0.0f32, 0usize);
    // Check all grid phases so a shifted 1x mask cannot evade the 2x2 test.
    for oy in 0..2 {
        for ox in 0..2 {
            let (mut same, mut total) = (0usize, 0usize);
            for y in (oy..pm.height() - 1).step_by(2) {
                for x in (ox..pm.width() - 1).step_by(2) {
                    let a = [
                        pm.pixel(x, y).unwrap().alpha(),
                        pm.pixel(x + 1, y).unwrap().alpha(),
                        pm.pixel(x, y + 1).unwrap().alpha(),
                        pm.pixel(x + 1, y + 1).unwrap().alpha(),
                    ];
                    if a.iter().all(|v| *v == 0) {
                        continue;
                    }
                    total += 1;
                    if a.iter().all(|v| *v == a[0]) {
                        same += 1;
                    }
                }
            }
            assert!(total > 0, "glyph must be visible");
            nonempty += total;
            worst = worst.max(same as f32 / total as f32);
        }
    }
    assert!(nonempty > 20);
    worst
}
fn uncertainty(pm: &Pixmap) -> f32 {
    let (mut ambiguous, mut coverage) = (0u64, 0u64);
    for p in pm.pixels() {
        let a = p.alpha() as u64;
        ambiguous += a.min(255 - a);
        coverage += a;
        assert_eq!(
            (p.red(), p.green(), p.blue()),
            (p.alpha(), p.alpha(), p.alpha()),
            "white masks must have grayscale coverage, without LCD colour fringes"
        );
    }
    assert!(coverage > 255 * 30, "real glyph ink");
    ambiguous as f32 / coverage as f32
}
fn crossing(a: &[f32], level: f32) -> Option<f32> {
    a.windows(2).enumerate().find_map(|(i, p)| {
        (p[0] <= level && p[1] >= level && p[1] > p[0])
            .then(|| i as f32 + (level - p[0]) / (p[1] - p[0]))
    })
}
fn menu_edge_spread(pm: &Pixmap) -> Result<f32, String> {
    menu_edge_spread_at(pm, (CENTRE.0 * 2.0) as u32)
}
fn menu_edge_spread_at(pm: &Pixmap, x: u32) -> Result<f32, String> {
    let values: Vec<f32> = (0..pm.height())
        .map(|y| pm.pixel(x, y).unwrap().alpha() as f32 / 255.0)
        .collect();
    let mut runs = Vec::new();
    let mut start = None;
    for (i, a) in values.iter().enumerate() {
        if *a > 0.0 {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(first) = start.take() {
            runs.push((first, i));
        }
    }
    if runs.len() != 3 {
        return Err(format!(
            "expected three real menu strokes, got {}",
            runs.len()
        ));
    }
    let mut worst = 0.0f32;
    for (first, end) in runs {
        let mut profile = values[first - 1..=end].to_vec();
        for _ in 0..2 {
            let low = crossing(&profile, 0.1).ok_or("missing 10% edge")?;
            let high = crossing(&profile, 0.9).ok_or("no opaque 90% stroke core")?;
            worst = worst.max(high - low);
            profile.reverse();
        }
    }
    Ok(worst)
}
fn menu_quality(pm: &Pixmap) -> Result<(), String> {
    let spread = menu_edge_spread(pm)?;
    if spread > 1.85 {
        return Err(format!(
            "10–90% edge spread {spread:.3} exceeds 1.85 physical px"
        ));
    }
    let alias = alias_fraction(pm);
    if alias > 0.90 {
        return Err(format!(
            "repeated 2x2 block fraction {alias:.3} exceeds 0.90"
        ));
    }
    Ok(())
}

#[test]
fn bl1013_native_4k_scale_two_glyph_edges_stay_within_sharpness_thresholds() {
    let dir = std::env::temp_dir().join("bl1013-dev");
    std::fs::create_dir_all(&dir).unwrap();
    let mut sheet = Pixmap::new(WIDTH, HEIGHT).unwrap();
    for (i, name) in ICONS.iter().enumerate() {
        let pm = frame(name, 2.0);
        assert_eq!((pm.width(), pm.height()), (WIDTH, HEIGHT));
        let ambiguity = uncertainty(&pm);
        let alias = alias_fraction(&pm);
        eprintln!(
            "BL1013 {name}: ambiguous coverage={ambiguity:.4}, block alias fraction={alias:.4}"
        );
        if matches!(*name, "bell" | "wifi" | "volume-2" | "launcher-dots") {
            assert!(
                ambiguity >= 0.02,
                "curved glyph {name} needs real antialias coverage, not hard thresholding"
            );
        }
        assert!(
            ambiguity <= 0.40,
            "{name}: AA fringe energy must stay below 40% of actual ink coverage"
        );
        assert!(
            alias <= 0.90,
            "{name}: excessive repeated 2x2 blocks indicate a 1x raster enlarged to 2x"
        );
        let shift = (i as i32 * 64) - 80;
        sheet.draw_pixmap(
            shift,
            0,
            pm.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let menu = frame("app-menu", 2.0);
    let spread = menu_edge_spread(&menu).unwrap();
    eprintln!("BL1013 menu edge 10–90% spread={spread:.4} physical px");
    menu_quality(&menu).unwrap();
    sheet
        .save_png(dir.join("native-glyphs-3840-scale2.png"))
        .unwrap();
}

#[test]
fn bl1013_quality_gate_rejects_bilinear_blur_and_nearest_one_x_aliasing() {
    let low = frame("app-menu", 1.0);
    for filter in [FilterQuality::Bilinear, FilterQuality::Nearest] {
        let mut up = Pixmap::new(WIDTH, HEIGHT).unwrap();
        let paint = PixmapPaint {
            quality: filter,
            ..Default::default()
        };
        up.draw_pixmap(
            0,
            0,
            low.as_ref(),
            &paint,
            Transform::from_scale(2.0, 2.0),
            None,
        );
        assert!(
            menu_quality(&up).is_err(),
            "actual 1x glyph upscaled with {filter:?} must fail the same quality gate"
        );
    }
}

#[test]
fn bl1013_output_scale_cache_and_integer_placement_preserve_native_edges() {
    let expected = frame("app-menu", 2.0);
    for scale in [1.0, 1.25, 1.5, 2.0, 1.0, 2.0] {
        let _ = frame("app-menu", scale);
        let again = frame("app-menu", 2.0);
        assert!(
            expected.data() == again.data(),
            "cache must never reuse another output scale's raster"
        );
        menu_quality(&again).unwrap();
    }
}

#[test]
fn bl1013_packaged_theme_svg_masks_also_rasterize_natively_at_scale_two() {
    // The release test uses the real packaged assets, independent of whether
    // the build host has the desktop icon package installed system-wide.
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi");
    let previous = std::env::var_os("SANKASI_ICON_THEME_DIR");
    std::env::set_var("SANKASI_ICON_THEME_DIR", root);
    let mut sheet = Pixmap::new(WIDTH, HEIGHT).unwrap();
    for (i, name) in [
        "audio-volume-high-symbolic",
        "network-wireless-signal-excellent-symbolic",
        "battery-full-symbolic",
        "notification-symbolic",
    ]
    .iter()
    .enumerate()
    {
        let mut pm = Pixmap::new(WIDTH, HEIGHT).unwrap();
        assert!(
            glyphs::draw_bar_theme_glyph(&mut pm, name, CENTRE.0, CENTRE.1, [255; 3], 1.0, 2.0),
            "packaged theme glyph {name}"
        );
        let ambiguity = uncertainty(&pm);
        let alias = alias_fraction(&pm);
        eprintln!(
            "BL1013 SVG {name}: ambiguous coverage={ambiguity:.4}, block alias fraction={alias:.4}"
        );
        assert!(
            ambiguity <= 0.40,
            "{name}: excessive native SVG edge ambiguity"
        );
        assert!(
            alias <= 0.90,
            "{name}: repeated 2x2 blocks indicate a reused 1x raster"
        );
        sheet.draw_pixmap(
            i as i32 * 64 - 80,
            0,
            pm.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let dir = std::env::temp_dir().join("bl1013-dev");
    std::fs::create_dir_all(&dir).unwrap();
    sheet
        .save_png(dir.join("theme-glyphs-3840-scale2.png"))
        .unwrap();
    match previous {
        Some(value) => std::env::set_var("SANKASI_ICON_THEME_DIR", value),
        None => std::env::remove_var("SANKASI_ICON_THEME_DIR"),
    }
}

#[test]
fn bl1013_real_bar_commits_a_sharp_native_4k_scale_two_buffer() {
    use sankasi_compositor::{
        state::{CompositorState, OutputConfig, ShellKind},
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
    struct Runtime(Option<std::ffi::OsString>);
    impl Drop for Runtime {
        fn drop(&mut self) {
            match &self.0 {
                Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
                None => std::env::remove_var("XDG_RUNTIME_DIR"),
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("run");
    let config = root.path().join(".config/sankasi");
    let data = root.path().join("data");
    for p in [&runtime, &config, &data] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(
        config.join("desktop.json"),
        r#"{"reduce_motion":true,"reduce_transparency":false,"pinned_apps":[]}"#,
    )
    .unwrap();
    let _runtime = Runtime(std::env::var_os("XDG_RUNTIME_DIR"));
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    let output = OutputConfig {
        name: "BL1013-4K".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let log = root.path().join("bar.log");
    let mut child = Process(
        Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("XDG_CONFIG_HOME", root.path().join(".config"))
            .env("XDG_DATA_HOME", &data)
            .env("XDG_DATA_DIRS", &data)
            .env(
                "SANKASI_ICON_THEME_DIR",
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../design/icon-theme/Sankasi"),
            )
            .env("SANKASI_NO_XWAYLAND", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let layout_path = runtime.join("sankasi/top-bar-layout-sankasi-output-0.json");
    let start = Instant::now();
    loop {
        socket.poll_clients(&mut state).unwrap();
        socket.sync_window_list(&state);
        socket.send_configures(&mut state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        let ready = layout_path.exists()
            && state.shell_surfaces.values().any(|bar| {
                bar.kind == ShellKind::TopBar
                    && bar
                        .client_pixels
                        .as_ref()
                        .is_some_and(|p| p.width == WIDTH && p.height == HEIGHT)
            });
        if ready {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30) && child.0.try_wait().unwrap().is_none(),
            "bar must commit a native 3840x56 buffer: {}",
            std::fs::read_to_string(&log).unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let layout: serde_json::Value =
        serde_json::from_slice(&std::fs::read(layout_path).unwrap()).unwrap();
    let menu = layout
        .as_array()
        .unwrap()
        .iter()
        // BL2979 leaves the app menu out of the bar until the focused app publishes one (no app does in this test), so the
        // sharpness is measured on the app grid button, the always-present icon of the left cluster
        .find(|e| e["kind"] == "appgrid")
        .unwrap();
    let x = menu["x"].as_f64().unwrap() as f32;
    let w = menu["w"].as_f64().unwrap() as f32;
    let bar = state
        .shell_surfaces
        .values()
        .find(|bar| {
            bar.kind == ShellKind::TopBar
                && bar
                    .client_pixels
                    .as_ref()
                    .is_some_and(|p| p.width == WIDTH && p.height == HEIGHT)
        })
        .unwrap();
    let pixels = bar.client_pixels.as_ref().unwrap();
    assert_eq!(
        (pixels.width, pixels.height),
        (3840, 56),
        "physical SHM size, not a 1920px raster magnified by the compositor"
    );
    let left = (x * 2.0).round() as u32;
    let right = ((x + w) * 2.0).round() as u32;
    // Remove the actual glass background using an empty inset sample per row.
    // Normalize contrast because the app menu is intentionally 50% opaque when
    // no window is focused. Green is invariant under RGBA/ARGB byte ordering.
    let mut delta = vec![0.0f32; (WIDTH * HEIGHT) as usize];
    let mut peak = 0.0f32;
    for y in 1..HEIGHT - 1 {
        let bg = pixels.pixels[((y * WIDTH + left + 2) * 4 + 1) as usize] as f32;
        for px in left..right {
            let value = (pixels.pixels[((y * WIDTH + px) * 4 + 1) as usize] as f32 - bg).abs();
            delta[(y * WIDTH + px) as usize] = value;
            peak = peak.max(value);
        }
    }
    assert!(
        peak >= 20.0,
        "actual app-menu glyph must have visible contrast"
    );
    let mut mask = Pixmap::new(WIDTH, HEIGHT).unwrap();
    for (p, value) in mask.pixels_mut().iter_mut().zip(delta) {
        let a = (value / peak * 255.0).round() as u8;
        *p = tiny_skia::PremultipliedColorU8::from_rgba(a, a, a, a).unwrap();
    }
    let spread = menu_edge_spread_at(&mask, ((x + w / 2.0) * 2.0).round() as u32).unwrap();
    let alias = alias_fraction(&mask);
    eprintln!("BL1013 actual SHM: 3840x56, 10–90% edge spread={spread:.4}px, block alias fraction={alias:.4}");
    assert!(
        spread <= 1.85,
        "actual committed app-menu edges must remain native and sharp"
    );
    assert!(
        alias <= 0.90,
        "actual committed glyph cannot be a 1x nearest-upscaled raster"
    );
    let dir = std::env::temp_dir().join("bl1013-dev");
    std::fs::create_dir_all(&dir).unwrap();
    Pixmap::from_vec(
        pixels.pixels.to_vec(),
        tiny_skia::IntSize::from_wh(WIDTH, HEIGHT).unwrap(),
    )
    .unwrap()
    .save_png(dir.join("actual-bar-shm-3840-scale2.png"))
    .unwrap();
    mask.save_png(dir.join("actual-menu-edge-mask.png"))
        .unwrap();
}
