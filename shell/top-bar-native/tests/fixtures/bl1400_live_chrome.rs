//! BL1400: real native bar commits, wallpaper, CPU screenshot and layered EGL.
use super::*;
use sankasi_compositor::shell::glass;

fn wallpaper(s: &mut CompositorState, pixels: Vec<u8>) {
    sankasi_compositor::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(122000),
        ClientBufferPixels {
            width: 1280,
            height: 720,
            scale: 1,
            pixels,
        },
    );
}
fn frame(s: &CompositorState, g: &mut GpuCompositor) -> [Vec<u8>; 2] {
    let cpu = capture_screenshot(s).unwrap();
    g.frame(s, true, 0).unwrap();
    [cpu, g.read_offscreen().unwrap()]
}

#[test]
fn bl1400_live_bar_transmits_wallpaper_with_exact_chrome_opacity_and_16px_blur() {
    let _lock = LIVE_SCENE_LOCK.lock().unwrap();
    for dark in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let _env = Environment(
            [
                "HOME",
                "XDG_CONFIG_HOME",
                "XDG_RUNTIME_DIR",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|k| (k, sankasi_env::var_os(k)))
            .collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        let config_dir = root.path().join(".config/sankasi");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(
            config_dir.join("desktop.json"),
            serde_json::json!({
                "theme_mode": if dark {"dark"} else {"light"},
                "theme": {"reduce_motion":false, "reduce_transparency":false}
            })
            .to_string(),
        )
        .unwrap();
        let cfg = OutputConfig {
            physical_size: (1280, 720),
            scale: 1.,
            ..Default::default()
        };
        let mut s = CompositorState::new(cfg.clone());
        s.windows_dark = dark;
        s.active_theme.variant = if dark { "dark" } else { "light" }.into();
        s.active_theme.motion.reduce_motion = false;
        s.display_modes.reduced_transparency = false;
        s.cursor_position = (1270., 710.);
        sankasi_compositor::layer_shell::register_layer_surface(
            &mut s,
            ShellSurfaceId(122000),
            ShellKind::DesktopSurface,
            Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            },
            0,
            0,
            None,
            "bl1400-wallpaper".into(),
        );
        background(&mut s, [32, 32, 32, 255]);
        let mut socket = WaylandSocket::bind_with_output(&cfg).unwrap();
        // Private fixture server only: authorize the uninstalled real bar binary.
        socket.shell_filter_off_for_tests();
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
        let deadline = Instant::now() + Duration::from_secs(30);
        let id = loop {
            pump(&mut socket, &mut s);
            if let Some(bar) = s
                .shell_surfaces
                .values()
                .find(|bar| bar.kind == ShellKind::TopBar && bar.client_pixels.is_some())
            {
                break bar.id;
            }
            assert!(
                Instant::now() < deadline && child.0.try_wait().unwrap().is_none(),
                "real bar did not commit: {}",
                std::fs::read_to_string(&log).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        let cb = s.shell_surfaces[&id]
            .client_pixels
            .as_ref()
            .unwrap()
            .clone();
        assert_eq!((cb.width, cb.height, cb.scale), (1280, 28, 1));
        // Select the modal painted material, excluding glyphs/ring/hairline.
        // An opaque regression must be sampled and fail, rather than time out
        // while waiting for a preselected translucent alpha value.
        let mut histogram = std::collections::HashMap::<[u8; 4], usize>::new();
        for y in 4..24 {
            for x in 32..1248 {
                let i = ((y * 1280 + x) * 4) as usize;
                *histogram
                    .entry(cb.pixels[i..i + 4].try_into().unwrap())
                    .or_default() += 1;
            }
        }
        let (body, count) = histogram.into_iter().max_by_key(|(_, n)| *n).unwrap();
        assert!(
            count > 10000,
            "require a broad actual material body, got {count}"
        );
        let alpha = if dark { 0.72 } else { 0.78 }; // depth-text-glass.md 4.1: the chrome material
        assert!(
            (body[3] as f64 / 255. - alpha).abs() < 0.004,
            "committed chrome opacity: dark={dark}, body={body:?}"
        );
        let samples: Vec<_> = (6..22)
            .flat_map(|y| (80..1200).map(move |x| ((y * 1280 + x) * 4) as usize))
            .filter(|i| cb.pixels[*i..*i + 4] == body)
            .collect();
        assert!(samples.len() > 8000);
        let mut g = gpu();
        let mut uniform = Vec::new();
        for v in [32, 224] {
            background(&mut s, [v, v, v, 255]);
            uniform.push(frame(&s, &mut g));
        }
        for renderer in 0..2 {
            for c in 0..3 {
                let delta = samples
                    .iter()
                    .map(|i| {
                        uniform[1][renderer][*i + c] as f64 - uniform[0][renderer][*i + c] as f64
                    })
                    .sum::<f64>()
                    / samples.len() as f64;
                let measured = 1. - delta / 192.;
                assert!((measured-alpha).abs()<0.012,
                "opaque fallback or incorrect tint: dark={dark} renderer={renderer} measured={measured}");
                eprintln!("BL1400 dark={dark} renderer={renderer} channel={c}: measured opacity {measured:.4}, backdrop delta {delta:.2}");
            }
        }
        // Fine stripes plus broad edges expose missing blur and wrong radii.
        let pixels: Vec<u8> = (0..720)
            .flat_map(|_| {
                (0..1280).flat_map(|x| {
                    let v = if x < 400 {
                        if x / 4 % 2 == 0 {
                            32
                        } else {
                            224
                        }
                    } else if x / 96 % 2 == 0 {
                        32
                    } else {
                        224
                    };
                    [v, v, v, 255]
                })
            })
            .collect();
        wallpaper(&mut s, pixels.clone());
        let before = g.blurs;
        let rendered = frame(&s, &mut g);
        assert!(
            g.layered_frames > 0 && g.blurs > before,
            "actual layered GPU blur pass required"
        );
        let rect = Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 28,
        };
        let (_, correct) = glass::blurred_region(&pixels, 1280, 720, rect, 16);
        let (_, wrong) = glass::blurred_region(&pixels, 1280, 720, rect, 36);
        for renderer in 0..2 {
            let mut errors = [0.; 3];
            for i in &samples {
                for c in 0..3 {
                    for (j, backdrop) in [&correct, &wrong, &pixels].into_iter().enumerate() {
                        let expected =
                            body[c] as f64 + backdrop[*i + c] as f64 * (1. - body[3] as f64 / 255.);
                        errors[j] += (rendered[renderer][*i + c] as f64 - expected).powi(2);
                    }
                }
            }
            assert!(
                errors[0] / ((samples.len() * 3) as f64) < 9., // 3 plus the chrome grain's variance (peak 3.2 levels, about 3.4)
                "real frame must match chrome source-over: {errors:?}"
            );
            assert!(errors[0]<errors[1]*0.2 && errors[0]<errors[2]*0.2,
                "must measure 16px blur, not 36px or raw wallpaper: dark={dark} renderer={renderer} errors={errors:?}");
        }
        save_evidence(dark, "pattern", &rendered[1]);
        // Also sample the wallpaper shipped with the desktop, rather than
        // relying solely on a diagnostic pattern for visual evidence.
        let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!(
            "../../../../compositor/assets/wallpapers/aurora.png"
        )))
        .read_info()
        .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert!(matches!(
            info.color_type,
            png::ColorType::Rgb | png::ColorType::Rgba
        ));
        let channels = info.color_type.samples();
        let mut aurora = Vec::with_capacity(1280 * 720 * 4);
        for y in 0..720 {
            for x in 0..1280 {
                let i = ((y as u64 * info.height as u64 / 720 * info.width as u64
                    + x as u64 * info.width as u64 / 1280) as usize)
                    * channels;
                aurora.extend_from_slice(&[decoded[i], decoded[i + 1], decoded[i + 2], 255]);
            }
        }
        let (_, frosted) = glass::blurred_region(&aurora, 1280, 720, rect, 16);
        wallpaper(&mut s, aurora);
        let actual = frame(&s, &mut g);
        for renderer in 0..2 {
            let mut transmitted = 0;
            for i in &samples {
                if (0..3).any(|c| actual[renderer][*i + c].abs_diff(body[c]) >= 2) {
                    transmitted += 1;
                }
                for c in 0..3 {
                    let expected =
                        body[c] as f64 + frosted[*i + c] as f64 * (1. - body[3] as f64 / 255.);
                    assert!((actual[renderer][*i+c] as f64 - expected).abs() <= 7., // 3 plus the chrome grain's peak (3.2 levels, depth-text-glass.md 4.2)
                        "default wallpaper must reach the chrome body: dark={dark} renderer={renderer}");
                }
            }
            assert!(
                transmitted * 100 > samples.len() * 95,
                "default wallpaper disappeared behind an opaque fallback: {transmitted}/{}",
                samples.len()
            );
        }
        save_evidence(dark, "aurora", &actual[1]);
        assert_eq!(
            s.shell_surfaces[&id].client_pixels.as_ref().unwrap().pixels,
            cb.pixels,
            "wallpaper-only updates must work with an unchanged real client commit"
        );
    }
}

fn save_evidence(dark: bool, backdrop: &str, pixels: &[u8]) {
    let file = std::fs::File::create(format!(
        "/tmp/pc1-cx6-bl1400-{}-{backdrop}.png",
        if dark { "dark" } else { "light" }
    ))
    .unwrap();
    let mut encoder = png::Encoder::new(file, 1280, 720);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(pixels)
        .unwrap();
}
