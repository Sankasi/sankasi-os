//! Theme shadow tint -> e4 layers -> actual CPU and surfaceless GPU pixels.
use super::*;
use crate::windows::motion;

struct Home {
    old: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _dir: tempfile::TempDir,
}
impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let old = ["HOME", "XDG_CONFIG_HOME"]
            .into_iter()
            .map(|key| (key, std::env::var_os(key)))
            .collect();
        std::env::set_var("HOME", dir.path());
        std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
        Self { old, _dir: dir }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        for (key, value) in &self.old {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}

#[test]
fn bl1336_named_shadow_tokens_and_window_layers_are_clean_and_consistent() {
    let tokens = sankasi_ui::theme::tokens();
    let mut themes: Vec<_> = tokens["theme"].as_object().unwrap().iter().collect();
    for direction in tokens["directions"].as_object().unwrap().values() {
        if let Some(mirrors) = direction["theme"].as_object() {
            themes.extend(mirrors.iter());
        }
    }
    for (name, value) in themes {
        let tint = sankasi_ui::theme::hex(value["base"]["shadow"].as_str().unwrap()).unwrap();
        assert_ne!(tint, [0, 0, 0], "{name} shadow must be tinted");
        assert_eq!(
            value["base"]["shadow"], value["chrome"]["shadow_tint"],
            "{name} legacy alias must agree"
        );
        // BL4257: an inactive window is e1 (tokens elevation.surface.window_inactive)
        for (active, level) in [(true, "4"), (false, "1")] {
            let parsed = sankasi_ui::theme::chrome_window_shadow(name, active);
            let expected = tokens["elevation"]["levels"][level].as_array().unwrap();
            // BL2226: two layers per level, the alpha of the theme's own look: `a` dark, `a_light` light
            let akey = if sankasi_ui::theme::theme_is_dark(name) { "a" } else { "a_light" };
            assert_eq!(
                parsed.layers.len(),
                2,
                "{name} must use exactly two elevation layers (BL2226)"
            );
            for (actual, want) in parsed.layers.iter().zip(expected) {
                // BL4082: the dark themes use y_dark / blur_dark where the level has them
                let dark_theme = sankasi_ui::theme::theme_is_dark(name);
                let geo = |k: &str| if dark_theme { want[&format!("{k}_dark")].as_f64().or(want[k].as_f64()) } else { want[k].as_f64() }.unwrap() as f32;
                assert_eq!(actual.y, geo("y"));
                assert_eq!(actual.blur, geo("blur"));
                assert_eq!(actual.a, want[akey].as_f64().unwrap() as f32);
            }
            // The CSS mirror and elevation arrays must not carry old heavier or
            // black stacks even though native parsing uses the canonical scale.
            let css = value["chrome"][if active {
                "shadow_active"
            } else {
                "shadow_inactive"
            }]
            .as_str()
            .unwrap();
            let colour = format!("rgba({},{},{},", tint[0], tint[1], tint[2]);
            let shadows: Vec<_> = css
                .split("),")
                .filter(|part| {
                    let head = part.split("rgba(").next().unwrap();
                    let geo: Vec<f32> = head
                        .split_whitespace()
                        .filter_map(|n| n.trim_end_matches("px").parse().ok())
                        .collect();
                    !(geo.len() >= 4 && geo[3] > 0.0) // separate 1px perimeter ring
                })
                .collect();
            assert_eq!(
                shadows.len(),
                2,
                "{name} {level} must have exactly two shadow layers (BL2226)"
            );
            assert!(
                shadows.iter().all(|part| part.contains(&colour)),
                "{name} {level} every shadow layer must use its theme tint"
            );
            for (part, want) in shadows.iter().zip(expected) {
                let (head, rgba) = part.split_once("rgba(").unwrap();
                let geometry: Vec<f64> = head
                    .split_whitespace()
                    .map(|n| n.trim_end_matches("px").parse().unwrap())
                    .collect();
                assert_eq!(
                    geometry,
                    vec![
                        0.0,
                        want["y"].as_f64().unwrap(),
                        want["blur"].as_f64().unwrap()
                    ],
                    "{name} {level} CSS geometry"
                );
                let rgba: Vec<f64> = rgba
                    .trim_end_matches(')')
                    .split(',')
                    .map(|n| n.trim().parse().unwrap())
                    .collect();
                assert_eq!(
                    rgba[3],
                    want[akey].as_f64().unwrap(),
                    "{name} {level} CSS opacity must not retain old heavier layers"
                );
            }
            for (a, b) in value["shadow"][level]
                .as_array()
                .unwrap()
                .iter()
                .zip(tokens["elevation"]["levels"][level].as_array().unwrap())
            {
                for key in ["y", "blur"] {
                    // BL4082: the dark themes' arrays carry the dark-tuned geometry (y_dark / blur_dark) where the level has it
                    let want = if sankasi_ui::theme::theme_is_dark(name) { b.get(&format!("{key}_dark")).unwrap_or(&b[key]) } else { &b[key] };
                    assert_eq!(&a[key], want, "{name} {level} {key}");
                }
                assert_eq!(a["a"], b[akey], "{name} {level} alpha");
                assert_eq!(a["color"], value["base"]["shadow"]);
            }
        }
    }
    for dark in [true, false] {
        let name = sankasi_ui::theme::platform_default_theme(dark);
        let theme = sankasi_ui::theme::Theme::named_in("crystal", &name);
        let look = crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), dark);
        assert_eq!(look.shadow_tint, theme.token("shadow").unwrap());
        let mut divergent = theme.clone();
        divergent.x.insert("shadow".into(), [12, 24, 36]);
        divergent.x.insert("ch_shadow_tint".into(), [0, 0, 0]);
        assert_eq!(
            crate::shell::ssd_paint::window_shadow_tint(&divergent),
            [12, 24, 36],
            "the role token must win over a stale chrome alias"
        );
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1336_actual_active_shadow_is_tinted_e4_on_cpu_and_gpu() {
    let _home = crate::home_guard();
    let _environment = Home::new();
    for dark in [true, false] {
        let (w, h) = (640u32, 480u32);
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (w, h),
            ..Default::default()
        });
        state.windows_dark = dark;
        state.cursor_position = (-100.0, -100.0);
        layer(
            &mut state,
            1,
            ShellKind::DesktopSurface,
            (0, 0, w, h),
            1,
            255,
            0,
        );
        for p in state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(1))
            .unwrap()
            .client_pixels
            .as_mut()
            .unwrap()
            .pixels
            .chunks_exact_mut(4)
        {
            p.copy_from_slice(&[240, 240, 240, 255]);
        }
        add_window(&mut state, 1336, (180, 130), (220, 160), true);
        let id = crate::state::WindowId(1336);
        for ws in state.windows.values_mut() {
            ws.focus_t = None;
            ws.focus_from = None;
        }
        state.motion.active.clear();
        state.motion.seen.insert(id);
        let look = crate::shell::SsdLook::for_state(&state);
        let ws = &state.windows[&id];
        // BL4438: the shadow is cast from the pane when the acrylic rim is the window's perimeter
        let frame = crate::window_acrylic::shadow_rect(ws, &crate::window_acrylic::window_look(look));
        assert!(motion::casts_window_shadow(ws));
        let style = motion::ShadowStyle {
            layers: look.shadow_active,
            radius: crate::ssd::window_radius(ws) as f64,
        };
        let mut expected = [240, 240, 240, 255].repeat((w * h) as usize);
        let mut black = expected.clone();
        motion::draw_shadow(
            &mut expected,
            w,
            h,
            frame.into(),
            style,
            look.shadow_tint,
            1,
            1.0,
        );
        motion::draw_shadow(&mut black, w, h, frame.into(), style, [0, 0, 0], 1, 1.0);
        let cpu = capture_screenshot(&state).unwrap();
        let mut gpu = gpu(w, h).expect("BL1336 requires real headless EGL");
        gpu.frame(&state, true, 0).unwrap();
        assert!(gpu.gpu_deco && gpu.scene.has_gpu_decoration());
        let actual = gpu.read_offscreen().unwrap();
        if let Some(dir) = std::env::var_os("BL1336_EVIDENCE_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mode = if dark { "dark" } else { "light" };
            image::save_buffer(
                dir.join(format!("{mode}-cpu.png")),
                &cpu,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
            image::save_buffer(
                dir.join(format!("{mode}-gpu.png")),
                &actual,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        // Compare GPU hue using the same GPU mask/rounding on a neutral ground.
        // A 2/3/4 tint can otherwise be smaller than CPU/GPU byte rounding.
        let mut gpu_shadow = |tint| {
            let gl = &gpu.ctx.gl;
            if let Target::Offscreen(target) = &gpu.target {
                unsafe {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fb));
                    gl.disable(glow::SCISSOR_TEST);
                    gl.disable(glow::BLEND);
                    gl.viewport(0, 0, w as i32, h as i32);
                    gl.color_mask(true, true, true, true);
                    gl.clear_color(240.0 / 255.0, 240.0 / 255.0, 240.0 / 255.0, 1.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                }
            }
            gpu.scene
                .draw_shadow_part(
                    gl,
                    frame,
                    style.radius as f32,
                    style.layers,
                    tint,
                    1,
                    Rect {
                        x: 0,
                        y: 0,
                        width: w,
                        height: h,
                    },
                    (w, h),
                    1.0,
                )
                .unwrap();
            gpu.read_offscreen().unwrap()
        };
        let gpu_expected = gpu_shadow(look.shadow_tint);
        let gpu_black = gpu_shadow([0, 0, 0]);
        assert_ne!(
            gpu_expected, gpu_black,
            "the actual shader must respond to tint"
        );
        let mut samples = 0;
        let (mut tinted_error, mut black_error, mut cpu_gpu_error) = (0u64, 0u64, 0u64);
        for y in 0..h {
            for x in 0..w {
                // Ignore the frame, its rounded corners and 1px perimeter ring.
                if x as i32 >= frame.x - 4
                    && (x as i32) < frame.x + frame.width as i32 + 4
                    && y as i32 >= frame.y - 4
                    && (y as i32) < frame.y + frame.height as i32 + 4
                {
                    continue;
                }
                let i = ((y * w + x) * 4) as usize;
                if expected[i..i + 3] == black[i..i + 3] {
                    continue;
                }
                samples += 1;
                for c in 0..3 {
                    assert!(
                        cpu[i + c].abs_diff(expected[i + c]) <= 1,
                        "CPU must use the theme's exact e4 tint at {x},{y}"
                    );
                    tinted_error += actual[i + c].abs_diff(gpu_expected[i + c]) as u64;
                    black_error += actual[i + c].abs_diff(gpu_black[i + c]) as u64;
                    cpu_gpu_error += actual[i + c].abs_diff(expected[i + c]) as u64;
                }
            }
        }
        assert!(
            samples > 100,
            "tint must visibly affect the rendered shadow"
        );
        assert!(tinted_error<black_error,"GPU must match tinted e4 better than black: dark={dark} samples={samples} tint={tinted_error} black={black_error}");
        assert!(
            tinted_error < samples * 3,
            "GPU window shadow must match the native e4 shader reference"
        );
        assert!(
            cpu_gpu_error < samples * 3 * 3,
            "GPU e4 must stay close to the CPU reference"
        );
        state.display_modes.reduced_transparency = true;
        let plain = capture_screenshot(&state).unwrap();
        let probe = (((frame.y + frame.height as i32 + 12) as u32 * w
            + (frame.x + frame.width as i32 / 2) as u32)
            * 4) as usize;
        assert_eq!(
            &plain[probe..probe + 3],
            &[240, 240, 240],
            "reduce transparency removes the shadow"
        );
    }
}
