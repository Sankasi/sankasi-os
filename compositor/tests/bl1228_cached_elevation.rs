//! BL1228 measures the CPU frame submitted by the cached display path, not only screenshots.
use sankasi_compositor::{
    gpu, layer_shell, shell,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
};
const W: u32 = 800;
const H: u32 = 640;
const PANEL: Rect = Rect {
    x: 100,
    y: 40,
    width: 400,
    height: 350,
};
const ID: ShellSurfaceId = ShellSurfaceId(2);
fn scene(scale: f64) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        name: "BL1228-cached-elevation".into(),
        physical_size: ((W as f64 * scale) as u32, (H as f64 * scale) as u32),
        scale,
        ..Default::default()
    });
    // Keep the pointer outside every probe and frame: cursor rendering has its own tests.
    state.cursor_position = (2000., 2000.);
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: W,
            height: H,
        },
        1,
        0,
        None,
        "bl1228-wall".into(),
    );
    layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(1),
        ClientBufferPixels {
            width: W,
            height: H,
            scale: 1,
            pixels: [18, 21, 26, 255].repeat((W * H) as usize),
        },
    );
    state
}
fn buffer(alpha: u8, radius: f64) -> ClientBufferPixels {
    let mut pixels = Vec::new();
    for y in 0..PANEL.height {
        for x in 0..PANEL.width {
            let inside = shell::corner_coverage(
                x.min(PANEL.width - 1 - x) as f32,
                y.min(PANEL.height - 1 - y) as f32,
                radius as f32,
            ) >= 0.5;
            pixels.extend_from_slice(&if inside {
                [alpha / 8, alpha / 7, alpha / 6, alpha]
            } else {
                [0; 4]
            });
        }
    }
    ClientBufferPixels {
        width: PANEL.width,
        height: PANEL.height,
        scale: 1,
        pixels,
    }
}
fn popup(state: &mut CompositorState, namespace: &str, alpha: u8) {
    layer_shell::register_layer_surface(
        state,
        ID,
        ShellKind::Launcher,
        PANEL,
        50,
        0,
        None,
        namespace.into(),
    );
    layer_shell::set_layer_buffer(
        state,
        ID,
        buffer(
            alpha,
            shell::layer_corner_radius(ShellKind::Launcher, namespace),
        ),
    );
    assert_eq!(
        gpu::overlay(state),
        Some(ID),
        "exercise the cached overlay branch"
    );
}
fn luminance(frame: &[u8], scale: f64, x: f64, y: f64) -> f64 {
    let w = (W as f64 * scale) as usize;
    let i = ((y * scale).floor() as usize * w + (x * scale).floor() as usize) * 4;
    0.2126 * frame[i] as f64 + 0.7152 * frame[i + 1] as f64 + 0.0722 * frame[i + 2] as f64
}
fn measure(before: &[u8], after: &[u8], scale: f64, namespace: &str) {
    let bottom = (PANEL.y + PANEL.height as i32) as f64;
    let drop = |dy| {
        luminance(before, scale, 300., bottom + dy) - luminance(after, scale, 300., bottom + dy)
    };
    // BL3794: e3 ambient is y 14 / blur 32 (dark-elevation addendum 2): sampled where it is, not past its tail at +32
    let ambient_y = if namespace == "sankasi-launcher" {
        16.
    } else {
        12.
    };
    let (contact, ambient) = (drop(1.), drop(ambient_y));
    eprintln!("BL1228 {namespace} {scale}x contact={contact:.3} ambient={ambient:.3}");
    assert!(contact >= 5. && ambient >= 2. && contact > ambient,
        "{namespace} {scale}x must have distinct readable contact/ambient luminance: {contact}/{ambient}");
    let profile: Vec<_> = (1..150).map(|y| drop(y as f64)).collect();
    assert!(
        profile.windows(2).all(|v| v[1] <= v[0] + 1.01),
        "no detached band: {profile:?}"
    );
    assert!(
        profile.iter().all(|&v| v >= 0.),
        "a shadow must never brighten wallpaper"
    );
    assert_eq!(
        drop(149.),
        0.,
        "ambient must taper completely, without a distant halo"
    );
}
#[test]
fn bl1228_submitted_cached_frame_has_launcher_menu_and_notification_elevation() {
    for scale in [1., 1.25, 1.5, 2.] {
        for namespace in [
            "sankasi-launcher",
            "sankasi-battery-menu",
            "sankasi-notifications",
        ] {
            for alpha in [180, 255] {
                let mut state = scene(scale);
                let before = shell::capture_screenshot(&state).unwrap();
                popup(&mut state, namespace, alpha);
                let mut cache = shell::FrameCache::default();
                shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
                measure(&before, &cache.pixels, scale, namespace);
                let full = shell::capture_screenshot(&state).unwrap();
                // Compare the complete exterior; includes both rounded upper corners and side/ambient tails.
                let (pw, ph) = state.output.physical_size;
                for y in 0..ph {
                    for x in 0..pw {
                        let (lx, ly) = (x as f64 / scale, y as f64 / scale);
                        if lx >= PANEL.x as f64
                            && lx < (PANEL.x + PANEL.width as i32) as f64
                            && ly >= PANEL.y as f64
                            && ly < (PANEL.y + PANEL.height as i32) as f64
                        {
                            let cb = state.shell_surfaces[&ID].client_pixels.as_ref().unwrap();
                            let ix = (lx - PANEL.x as f64).floor() as u32;
                            let iy = (ly - PANEL.y as f64).floor() as u32;
                            if cb.pixels[((iy * cb.width + ix) * 4 + 3) as usize] != 0 {
                                continue;
                            }
                        }
                        let i = ((y * pw + x) * 4) as usize;
                        assert_eq!(
                            &cache.pixels[i..i + 4],
                            &full[i..i + 4],
                            "{namespace} {scale}x exterior at {x},{y}"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn bl1228_cached_shadow_survives_partial_rows_and_clears_on_blank_move_and_dismissal() {
    for namespace in [
        "sankasi-launcher",
        "sankasi-battery-menu",
        "sankasi-notifications",
    ] {
        let mut state = scene(1.);
        let before = shell::capture_screenshot(&state).unwrap();
        popup(&mut state, namespace, 255);
        let mut cache = shell::FrameCache::default();
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        let original = cache.pixels.clone();
        let mut changed = state.shell_surfaces[&ID].client_pixels.clone().unwrap();
        let i = ((100 * changed.width + 100) * 4) as usize;
        changed.pixels[i..i + 4].copy_from_slice(&[90, 100, 110, 255]);
        layer_shell::set_layer_buffer(&mut state, ID, changed.clone());
        assert_eq!(state.shell_surfaces[&ID].buffer_rows, Some((100, 101)));
        assert!(
            matches!(
                shell::compose_cached(&state, &mut cache, true, false, None).unwrap(),
                shell::Damage::Rect(_)
            ),
            "keep the row-update optimization"
        );
        assert_ne!(cache.pixels, original);
        measure(&before, &cache.pixels, 1., namespace);
        let first = cache.pixels.clone();
        for _ in 0..3 {
            changed.pixels[i] += 1;
            layer_shell::set_layer_buffer(&mut state, ID, changed.clone());
            shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
            let bottom = ((PANEL.y as u32 + PANEL.height) * W * 4) as usize;
            assert_eq!(
                &cache.pixels[bottom..],
                &first[bottom..],
                "hover updates must not accumulate shadows"
            );
        }
        let painted = changed.clone();
        changed.pixels.fill(0);
        layer_shell::set_layer_buffer(&mut state, ID, changed);
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        assert!(
            cache.pixels == before,
            "blank commit must clear the entire old footprint"
        );
        layer_shell::set_layer_buffer(&mut state, ID, painted);
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        measure(&before, &cache.pixels, 1., namespace);
        state.shell_surfaces.get_mut(&ID).unwrap().geometry.x += 30;
        let mut changed = state.shell_surfaces[&ID].client_pixels.clone().unwrap();
        changed.pixels[i] += 1;
        layer_shell::set_layer_buffer(&mut state, ID, changed);
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        let full = shell::capture_screenshot(&state).unwrap();
        assert!(
            cache.pixels == full,
            "moving while committing one row must discard the old shadow base"
        );
        state.display_modes.reduced_transparency = true;
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        let solid = cache.pixels.clone();
        let y = (PANEL.y as u32 + PANEL.height + 1) * W * 4;
        assert_eq!(
            &solid[y as usize..],
            &before[y as usize..],
            "accessibility mode remains shadow-free"
        );
        state.display_modes.reduced_transparency = false;
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        measure(&before, &cache.pixels, 1., namespace);
        layer_shell::remove_layer_surface(&mut state, ID);
        shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
        assert!(cache.pixels == before, "dismissal leaves no ghost");
    }
}

#[cfg(feature = "wayland")]
#[test]
#[serial_test::serial]
fn bl1228_real_native_launcher_menu_and_notifications_submit_measurable_shadows() {
    use sankasi_compositor::wayland_socket::WaylandSocket;
    use std::{
        path::PathBuf,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };
    struct Bar(Child);
    impl Drop for Bar {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    struct Env(Option<std::ffi::OsString>, Option<std::ffi::OsString>);
    impl Drop for Env {
        fn drop(&mut self) {
            for (name, value) in [
                ("XDG_RUNTIME_DIR", &self.0),
                ("SANKASI_NO_XWAYLAND", &self.1),
            ] {
                if let Some(v) = value {
                    std::env::set_var(name, v);
                } else {
                    std::env::remove_var(name);
                }
            }
        }
    }
    fn pump(socket: &mut WaylandSocket, state: &mut CompositorState, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            socket.poll_clients(state).unwrap();
            socket.answer_inspections(state);
            socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn click(socket: &mut WaylandSocket, state: &CompositorState, x: f64) {
        let bar = state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_drawn)
            .unwrap();
        for event in [None, Some((0x110, true)), Some((0x110, false))] {
            socket.send_pointer_to_layer(bar.id, (bar.geometry.x, bar.geometry.y), x, 14., event);
        }
    }
    for scale in [1., 2.] {
        let runtime = tempfile::tempdir().unwrap();
        let _env = Env(
            std::env::var_os("XDG_RUNTIME_DIR"),
            sankasi_env::var_os("SANKASI_NO_XWAYLAND"),
        );
        std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let mut state = scene(scale);
        let mut socket = WaylandSocket::bind_with_output(&state.output).unwrap();
        socket.shell_filter_off_for_tests();
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target"));
        let _bar = Bar(Command::new(target.join("debug/sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("XDG_RUNTIME_DIR", runtime.path())
            .env("XDG_CONFIG_HOME", runtime.path().join("config"))
            .env("XDG_CACHE_HOME", runtime.path().join("cache"))
            .env("XDG_DATA_HOME", runtime.path().join("data"))
            .env("XDG_STATE_HOME", runtime.path().join("state"))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(runtime.path().join("bar.log")).unwrap())
            .spawn()
            .expect("build the native bar with the required the build host Cargo wrapper first"));
        let layout_path = runtime.path().join("sankasi/top-bar-layout.json");
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            pump(&mut socket, &mut state, 20);
            if layout_path.exists()
                && state
                    .shell_surfaces
                    .values()
                    .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            {
                break;
            }
        }
        let layout: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&layout_path).expect("native bar geometry"))
                .unwrap();
        pump(&mut socket, &mut state, 250);
        let evidence = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("bl1228-native-{}", scale as u32));
        std::fs::create_dir_all(&evidence).unwrap();
        let (pw, ph) = state.output.physical_size;
        let mut observations = Vec::new();
        for (button, namespace) in [
            ("appgrid", "sankasi-launcher"),
            ("power", "sankasi-battery-menu"),
            ("notifications", "sankasi-notifications"),
        ] {
            let before = shell::capture_screenshot(&state).unwrap();
            let entry = layout
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["kind"] == button)
                .expect("published button");
            let x = entry["x"].as_f64().unwrap() + entry["w"].as_f64().unwrap() / 2.;
            click(&mut socket, &state, x);
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                pump(&mut socket, &mut state, 20);
                if state
                    .shell_surfaces
                    .values()
                    // BL3795: the launcher's first buffer at 2x is fully transparent for about 2 s; wait for ink (an empty buffer rightly casts no shadow)
                    .any(|s| s.namespace == namespace && s.visible && s.client_pixels.as_ref().is_some_and(|c| c.pixels.chunks_exact(4).any(|q| q[3] != 0)))
                {
                    break;
                }
            }
            pump(&mut socket, &mut state, 250);
            let popup = state
                .shell_surfaces
                .values()
                .find(|s| s.namespace == namespace && s.visible && s.client_pixels.is_some())
                .expect("actual native popup must commit");
            let g = popup.geometry;
            if namespace == "sankasi-launcher" {
                assert_eq!(
                    gpu::overlay(&state),
                    Some(popup.id),
                    "native launcher must exercise cached overlay composition"
                );
            }
            let mut cache = shell::FrameCache::default();
            shell::compose_cached(&state, &mut cache, true, false, None).unwrap();
            let full = shell::capture_screenshot(&state).unwrap();
            let bottom = (g.y + g.height as i32) as f64;
            let cx = (g.x as f64 + g.width as f64 / 2.).clamp(0., W as f64 - 1.);
            let ambient_y = if namespace == "sankasi-launcher" {
                16.
            } else {
                12.
            };
            let drop = |dy| {
                luminance(&before, scale, cx, bottom + dy)
                    - luminance(&cache.pixels, scale, cx, bottom + dy)
            };
            let (contact, ambient) = (drop(1.), drop(ambient_y));
            assert!(
                contact >= 5. && ambient >= 1.5 && contact > ambient,
                "actual {namespace} {scale}x cached luminance contact={contact}, ambient={ambient}"
            );
            for dy in 0..(H as i32 - bottom as i32).min(150) {
                let y = ((bottom + dy as f64) * scale) as usize;
                let lo = y * pw as usize * 4;
                let hi = lo + pw as usize * 4;
                assert_eq!(
                    &cache.pixels[lo..hi],
                    &full[lo..hi],
                    "actual {namespace} lower exterior {dy}"
                );
                assert!(drop(dy as f64) >= 0., "no bright halo");
            }
            for (name, pixels) in [
                ("before", &before),
                ("cached", &cache.pixels),
                ("full", &full),
            ] {
                image::save_buffer(
                    evidence.join(format!("{namespace}-{name}.png")),
                    pixels,
                    pw,
                    ph,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            observations.push(serde_json::json!({"namespace":namespace,"scale":scale,"bounds":{"x":g.x,"y":g.y,"w":g.width,"h":g.height},"sample_x":cx,"bottom":bottom,"ambient_offset":ambient_y,"contact_luminance_drop":contact,"ambient_luminance_drop":ambient}));
            eprintln!("BL1228 native {namespace} {scale}x: {contact:.3}/{ambient:.3}");
            socket.send_keyboard_key(1, true, None, &mut state);
            socket.send_keyboard_key(1, false, None, &mut state);
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                pump(&mut socket, &mut state, 20);
                if !state
                    .shell_surfaces
                    .values()
                    .any(|s| s.namespace == namespace && s.visible && s.client_pixels.is_some())
                {
                    break;
                }
            }
            assert!(
                !state
                    .shell_surfaces
                    .values()
                    .any(|s| s.namespace == namespace && s.visible && s.client_pixels.is_some()),
                "native popup dismissed"
            );
        }
        std::fs::write(
            evidence.join("measurements.json"),
            serde_json::to_vec_pretty(&observations).unwrap(),
        )
        .unwrap();
    }
}
