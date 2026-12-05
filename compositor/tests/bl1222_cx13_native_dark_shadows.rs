//! BL1222: actual native launcher and notification panels on dark wallpaper,
//! including rounded cutouts and both CPU and EGL lower-shadow measurements.
#![cfg(feature = "wayland")]

use sankasi_compositor::{
    gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
    shell,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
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

fn pump(socket: &mut WaylandSocket, state: &mut CompositorState, duration: Duration) {
    let until = Instant::now() + duration;
    while Instant::now() < until {
        socket.poll_clients(state).unwrap();
        socket.answer_inspections(state);
        socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    pixels[((y * width + x) * 4) as usize..((y * width + x) * 4 + 4) as usize]
        .try_into()
        .unwrap()
}

#[test]
#[serial_test::serial]
fn bl1222_real_launcher_and_notification_lower_shadows_on_dark_wallpaper() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        check_dark_shadow_pair(scale, scale == 1.0 || scale == 2.0);
    }
}

fn check_dark_shadow_pair(scale: f64, check_gpu: bool) {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let height = if check_gpu {
        (1080.0 * scale).round() as u32
    } else if scale == 1.0 {
        1080
    } else {
        1440
    };
    let output = OutputConfig {
        physical_size: (1920, height),
        scale,
        ..Default::default()
    };
    let (logical_w, logical_h) = output.logical_size();
    let mut state = CompositorState::new(output.clone());
    state.cursor_position = (800.0, 900.0);
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    socket.shell_filter_off_for_tests();
    let wall_id = ShellSurfaceId(9_000_000);
    sankasi_compositor::layer_shell::register_layer_surface(
        &mut state,
        wall_id,
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: logical_w,
            height: logical_h,
        },
        1,
        0,
        None,
        "bl1222-wallpaper".into(),
    );
    let mut wall = vec![0; (logical_w * logical_h * 4) as usize];
    for y in 0..logical_h {
        for x in 0..logical_w {
            let v = if (x / 64 + y / 64) % 2 == 0 {
                28u8
            } else {
                52u8
            };
            let i = ((y * logical_w + x) * 4) as usize;
            wall[i..i + 4].copy_from_slice(&[v, v, v.saturating_add(12), 255]);
        }
    }
    let ss = state.shell_surfaces.get_mut(&wall_id).unwrap();
    ss.client_drawn = true;
    ss.client_pixels = Some(ClientBufferPixels {
        width: logical_w,
        height: logical_h,
        scale: 1,
        pixels: wall,
    });

    // Built explicitly via the required Cargo wrapper before running this test.
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target"));
    let binary = target.join("debug/sankasi-top-bar");
    let _bar = Bar(Command::new(&binary)
        .env("WAYLAND_DISPLAY", socket.socket_path())
        .env("XDG_RUNTIME_DIR", runtime.path())
        .env("XDG_CONFIG_HOME", runtime.path().join("config"))
        .env("XDG_CACHE_HOME", runtime.path().join("cache"))
        .env("XDG_DATA_HOME", runtime.path().join("data"))
        .env("XDG_STATE_HOME", runtime.path().join("state"))
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(runtime.path().join("bar.log")).unwrap())
        .spawn()
        .expect("build sankasi-top-bar through the required Cargo wrapper first"));
    let layout_path = runtime.path().join("sankasi/top-bar-layout.json");
    let ready = Instant::now() + Duration::from_secs(15);
    while Instant::now() < ready {
        pump(&mut socket, &mut state, Duration::from_millis(20));
        if layout_path.exists()
            && state
                .shell_surfaces
                .values()
                .any(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
        {
            break;
        }
    }
    let layout: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&layout_path)
            .expect("the real bar must publish its button geometry"),
    )
    .unwrap();
    pump(&mut socket, &mut state, Duration::from_millis(200));
    let before = shell::capture_screenshot(&state).unwrap();
    let mut gpu = check_gpu.then(|| {
        let gl = GlContext::new(None)
            .expect("BL1222 GPU evidence requires surfaceless Mesa EGL on the CI runner");
        let target = OffscreenTarget::new(&gl.gl, 1920, height).unwrap();
        GpuCompositor::new(gl, Target::Offscreen(target), (1920, height), true).unwrap()
    });
    let gpu_before = gpu.as_mut().map(|gpu| {
        gpu.frame(&state, true, 0).unwrap();
        gpu.read_offscreen().unwrap()
    });
    let evidence = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "bl1222-cx13-dark-native-{}",
        (scale * 100.0).round() as u32
    ));
    std::fs::create_dir_all(&evidence).unwrap();
    image::save_buffer(
        evidence.join("before-cpu.png"),
        &before,
        1920,
        height,
        image::ColorType::Rgba8,
    )
    .unwrap();
    if let Some(baseline) = &gpu_before {
        image::save_buffer(
            evidence.join("before-gpu.png"),
            baseline,
            1920,
            height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    for (button, namespace) in [
        ("appgrid", "sankasi-launcher"),
        ("notifications", "sankasi-notifications"),
    ] {
        let entry = layout
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["kind"] == button)
            .expect("status button");
        let x = entry["x"].as_f64().unwrap() + entry["w"].as_f64().unwrap() / 2.0;
        let click = |socket: &mut WaylandSocket, state: &CompositorState| {
            let bar = state
                .shell_surfaces
                .values()
                .find(|s| s.kind == ShellKind::TopBar && s.client_drawn)
                .unwrap();
            for event in [None, Some((0x110, true)), Some((0x110, false))] {
                socket.send_pointer_to_layer(
                    bar.id,
                    (bar.geometry.x, bar.geometry.y),
                    x,
                    14.0,
                    event,
                );
            }
        };
        click(&mut socket, &state);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            pump(&mut socket, &mut state, Duration::from_millis(20));
            if state
                .shell_surfaces
                .values()
                // BL3795: the launcher's first buffer at 2x is fully transparent for about 2 s (llvmpipe paints the 1168x960 panel late); wait for ink, an empty buffer rightly casts no shadow
                .any(|s| s.namespace == namespace && s.client_pixels.as_ref().is_some_and(|c| c.pixels.chunks_exact(4).any(|q| q[3] != 0)))
            {
                break;
            }
        }
        pump(&mut socket, &mut state, Duration::from_millis(250));
        let popup = state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == namespace && s.client_pixels.is_some())
            .unwrap_or_else(|| panic!("{namespace} did not commit visible content"));
        let g = popup.geometry;
        let cb = popup.client_pixels.as_ref().unwrap();
        assert_eq!(
            (cb.width, cb.height),
            (
                (g.width as f64 * scale).round() as u32,
                (g.height as f64 * scale).round() as u32
            ),
            "{namespace}: native buffer must match the output scale {scale}"
        );
        // A fractional client uses buffer scale 1 plus a viewport destination;
        // its actual pixels-per-logical-pixel cannot be read from cb.scale alone.
        let p = |x: u32, y: u32| {
            pixel(
                &cb.pixels,
                cb.width,
                (x as f64 * scale).floor() as u32,
                (y as f64 * scale).floor() as u32,
            )
        };
        assert_eq!(p(0, 0)[3], 0, "{namespace}: no square perimeter corner");
        assert!(
            p(2, 2)[3] < 32,
            "{namespace}: circular corner, not the old squared quadratic curve"
        );
        let over = |p: [u8; 4]| {
            [p[0], p[1], p[2]].map(|c| (c as u32 + 64 * (255 - p[3] as u32) / 255).min(255) as u8)
        };
        let body = over(p(8, 8));
        // BL3794: the perimeter is ONE uniform 1 px edge_definition line (depth-text-glass section 3: 0.10 dark / 0.14 light of the text colour);
        // the three sides are the same within 6 levels, and the line stays within the token's budget of the body (not a second ring)
        let edges: Vec<[u8; 3]> = [p(g.width / 2, 1), p(1, g.height / 2), p(g.width / 2, g.height - 2)].into_iter().map(over).collect();
        let budget = (sankasi_ui::theme::tokens()["material"]["popover"]["edge_definition"]["light"].as_f64().unwrap() * 255.0).ceil() as u8 + 8;
        // at a fractional scale the 1 px line straddles two physical rows and each side lands on a different split of them (measured 12 levels apart
        // between top and bottom at 1.25 and 1.5, the chrome painter itself is uniform to 4 alpha levels): 14 there, 6 at whole scales
        let uniform = if scale.fract() == 0.0 { 6 } else { 14 };
        for edge in &edges {
            assert!((0..3).all(|c| edge[c].abs_diff(body[c]) <= budget), "{namespace}: perimeter line {edge:?} versus {body:?} exceeds the edge_definition budget {budget}");
            assert!((0..3).all(|c| edge[c].abs_diff(edges[0][c]) <= uniform), "{namespace}: the perimeter line is not uniform: {edges:?}");
        }
        // Exercise the real shadow rasterizer with this native panel's own geometry.
        let (sw, sh) = (g.width + 120, g.height + 260);
        let mut shadow = [224u8, 224, 224, 255].repeat((sw * sh) as usize);
        sankasi_compositor::windows::motion::draw_shadow(
            &mut shadow,
            sw,
            sh,
            sankasi_compositor::windows::motion::FRect {
                x: 60.0,
                y: 60.0,
                w: g.width as f64,
                h: g.height as f64,
            },
            sankasi_compositor::windows::motion::ShadowStyle {
                layers: shell::layer_shadow_for(popup.kind, namespace, true).unwrap(),
                radius: shell::layer_corner_radius(popup.kind, namespace),
            },
            shell::SsdLook::for_state(&state).shadow_tint,
            1,
            1.0,
        );
        let cut_in = (shell::layer_corner_radius(popup.kind, namespace) * 0.4).ceil() as u32;
        assert!(
            pixel(&shadow, sw, 60, 60)[0] < 224,
            "{namespace}: shadow must follow outside the rounded cutout"
        );
        assert_eq!(
            pixel(&shadow, sw, 60 + cut_in, 60 + cut_in),
            [224, 224, 224, 255],
            "{namespace}: contact shadow must not bleed under the filled circular corner"
        );
        let darkness = |y| 224 - pixel(&shadow, sw, 60 + g.width / 2, y)[0] as i32;
        assert!(
            darkness(61 + g.height) > darkness(84 + g.height) && darkness(84 + g.height) > 0,
            "{namespace}: distinct contact and ambient falloff"
        );
        assert_eq!(darkness(60 + g.height + 160), 0, "no distant shadow glow");
        let frame = shell::capture_screenshot(&state).unwrap();
        let bottom = ((g.y as f64 + g.height as f64) * scale).round() as u32;
        let cx = ((g.x as f64 + g.width as f64 / 2.0) * scale).round() as u32;
        let below = bottom + (2.0 * scale).round() as u32;
        assert!(
            below < height,
            "{namespace}: contact probe must stay inside the output"
        );
        let contact =
            pixel(&before, 1920, cx, below)[0] as i32 - pixel(&frame, 1920, cx, below)[0] as i32;
        assert!(
            contact > 4,
            "{namespace}: actual scene lacks contact elevation ({contact})"
        );
        let ambient_y = bottom
            + (if namespace == "sankasi-launcher" {
                32.0
            } else {
                12.0
            } * scale)
                .round() as u32;
        let ambient = pixel(&before, 1920, cx, ambient_y)[0] as i32
            - pixel(&frame, 1920, cx, ambient_y)[0] as i32;
        assert!(
            ambient > 0 && contact > ambient,
            "{namespace}: actual CPU scene must retain distinct ambient shadow {contact}/{ambient}"
        );
        eprintln!("{namespace} {scale}x native CPU contact={contact}, ambient={ambient}");
        std::fs::write(evidence.join(format!("{button}-cpu.json")), serde_json::to_vec_pretty(&serde_json::json!({
            "namespace":namespace,"scale":scale,"bounds":{"x":g.x,"y":g.y,"w":g.width,"h":g.height},
            "contact":contact,"ambient":ambient,"contact_y":below,"ambient_y":ambient_y,"sample_x":cx
        })).unwrap()).unwrap();
        image::save_buffer(
            evidence.join(format!("{button}.png")),
            &frame,
            1920,
            height,
            image::ColorType::Rgba8,
        )
        .unwrap();
        if let Some(gpu) = gpu.as_mut() {
            for (phase, reduced) in [false, true, false].into_iter().enumerate() {
                state.display_modes.reduced_transparency = reduced;
                let cpu = shell::capture_screenshot(&state).unwrap();
                let previous_layered = gpu.layered_frames;
                gpu.frame(&state, true, 0).unwrap();
                assert_eq!(
                    gpu.layered_frames,
                    previous_layered + 1,
                    "every evidence frame must exercise the real layered GL renderer"
                );
                let rendered = gpu.read_offscreen().unwrap();
                let baseline = gpu_before.as_ref().unwrap();
                let ambient_y = bottom
                    + (if namespace == "sankasi-launcher" {
                        32.0
                    } else {
                        12.0
                    } * scale)
                        .round() as u32;
                let far_y = bottom + (160.0 * scale).round() as u32;
                assert!(far_y < height, "shadow probes must stay on the output");
                let gpu_darkness = |y| {
                    pixel(baseline, 1920, cx, y)[0] as i32 - pixel(&rendered, 1920, cx, y)[0] as i32
                };
                let contact = gpu_darkness(below);
                let ambient = gpu_darkness(ambient_y);
                std::fs::write(evidence.join(format!("{button}-gpu-phase-{phase}.json")), serde_json::to_vec_pretty(&serde_json::json!({
                    "namespace":namespace,"scale":scale,"reduced_transparency":reduced,
                    "contact":contact,"ambient":ambient,"contact_y":below,"ambient_y":ambient_y,"sample_x":cx
                })).unwrap()).unwrap();
                let cpu_contact = pixel(&before, 1920, cx, below)[0] as i32
                    - pixel(&cpu, 1920, cx, below)[0] as i32;
                if reduced {
                    assert_eq!(
                        cpu_contact, 0,
                        "{namespace}: solid accessibility mode must not restore CPU layer shadows"
                    );
                    assert!(contact.abs() <= 1 && ambient.abs() <= 1,
                        "{namespace}: solid accessibility mode must clear GPU shadow ghosts: {contact}/{ambient}");
                } else {
                    assert!(
                        cpu_contact > 4,
                        "{namespace}: CPU must retain contact elevation in glass mode"
                    );
                    assert!(
                        contact > 4,
                        "{namespace}: GPU lost contact elevation in glass phase {phase}: {contact}"
                    );
                    assert!(contact > ambient && ambient > 0, "{namespace}: GPU must retain distinct contact and ambient layers in glass phase {phase}: {contact}/{ambient}");
                }
                assert!(
                    gpu_darkness(far_y).abs() <= 1,
                    "{namespace}: GPU must not leave a distant shadow glow"
                );
                image::save_buffer(
                    evidence.join(format!("{button}-gpu-phase-{phase}-reduced-{reduced}.png")),
                    &rendered,
                    1920,
                    height,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            state.display_modes.reduced_transparency = false;
        }
        click(&mut socket, &state);
        pump(&mut socket, &mut state, Duration::from_millis(250));
    }
    eprintln!("BL1222 real-popover screenshots: {}", evidence.display());
}
