//! Measure effective frosting and tint from actual composed bar, popup and SSD pixels.
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId,
};

pub(crate) fn scene(dark: bool, scale: u32) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (640 * scale, 400 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    state.windows_dark = dark;
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    state.display_modes.reduced_motion = true;
    state.display_modes.reduced_transparency = false;
    state.cursor_position = (-100.0, -100.0);
    let theme = sankasi_ui::theme::platform_default_theme(dark);
    let tokens = sankasi_ui::theme::tokens();
    let base = &tokens["theme"][theme]["base"];
    state.active_theme.colours.surface = base["window"].as_str().unwrap().into();
    state.active_theme.colours.on_surface = base["text_primary"].as_str().unwrap().into();
    state.active_theme.colours.glass_opacity = tokens["material"]["chrome"]["tint_alpha"]
        [if dark { "dark" } else { "light" }]
    .as_f64()
    .unwrap();
    let mut wallpaper = Vec::new();
    for _y in 0..400 * scale {
        for x in 0..640 * scale {
            // BL4477: light midtones lie above the Daylight luminance floor (.47) once 38% of the backdrop shows through, so the step is
            // measured, not floored; dark keeps 56/88 under the Azure cap
            let base = if dark { 56i32 } else { 136 };
            let low = if x < 320 * scale { base } else { base + 32 };
            let detail = if (x / (4 * scale)) % 2 == 0 { -8 } else { 8 };
            let v = (low + detail) as u8;
            wallpaper.extend_from_slice(&[v, v, v, 255]);
        }
    }
    for (id, kind, ns, area, pixels) in [
        (
            98400,
            ShellKind::DesktopSurface,
            "bl984-wallpaper",
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 400,
            },
            wallpaper,
        ),
        (
            98401,
            ShellKind::TopBar,
            "sankasi-top-bar",
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 28,
            },
            tint(base, "titlebar", dark, scale, 640, 28),
        ),
        (
            98402,
            ShellKind::Launcher,
            "sankasi-volume",
            Rect {
                x: 80,
                y: 60,
                width: 480,
                height: 80,
            },
            tint(base, "overlay", dark, scale, 480, 80),
        ),
    ] {
        crate::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(id),
            kind,
            area,
            match kind {
                ShellKind::DesktopSurface => 1,
                ShellKind::TopBar => 20,
                _ => 50,
            },
            0,
            None,
            ns.into(),
        );
        crate::layer_shell::set_layer_buffer(
            &mut state,
            ShellSurfaceId(id),
            ClientBufferPixels {
                width: area.width * scale,
                height: area.height * scale,
                scale,
                pixels,
            },
        );
    }
    let id = WindowId(98403);
    let geometry = Rect {
        x: 40,
        y: 238,
        width: 560,
        height: 120,
    };
    crate::windows::add_window(
        &mut state,
        id,
        "Measured SSD".into(),
        geometry,
        "bl984".into(),
    );
    crate::windows::set_focus(&mut state, Some(id));
    let window = state.windows.get_mut(&id).unwrap();
    window.geometry = geometry;
    window.chrome = true;
    window.maximized = false;
    window.focus_t = None;
    window.focus_from = None;
    window.client_pixels = Some(ClientBufferPixels {
        width: 560 * scale,
        height: 120 * scale,
        scale,
        pixels: [30u8, 40, 50, 255].repeat((560 * 120 * scale * scale) as usize),
    });
    state.motion.active.clear();
    state.motion.ghosts.clear();
    state
}

fn tint(base: &serde_json::Value, role: &str, dark: bool, scale: u32, w: u32, h: u32) -> Vec<u8> {
    let hex = base[role].as_str().unwrap().trim_start_matches('#');
    let a =
        (super::glass::material_mode_num("bar", "tint_alpha", dark).unwrap() * 255.0).round() as u8;
    let rgb: [u8; 3] =
        std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap());
    let p = [
        (rgb[0] as u32 * a as u32 / 255) as u8,
        (rgb[1] as u32 * a as u32 / 255) as u8,
        (rgb[2] as u32 * a as u32 / 255) as u8,
        a,
    ];
    p.repeat((w * h * scale * scale) as usize)
}

fn profile(frame: &[u8], width: u32, y: u32, scale: u32) -> Vec<f64> {
    (180 * scale..460 * scale)
        .map(|x| {
            (y * scale - 2..=y * scale + 2)
                .map(|py| frame[((py * width + x) * 4) as usize] as f64)
                .sum::<f64>()
                / 5.0
        })
        .collect()
}

fn transition_width(profile: &[f64], scale: u32) -> f64 {
    let n = 16 * scale as usize;
    let left = profile[..n].iter().sum::<f64>() / n as f64;
    let right = profile[profile.len() - n..].iter().sum::<f64>() / n as f64;
    assert!(
        right - left >= 2.5,
        "opaque material cannot prove blur: plateau delta={}",
        right - left
    );
    let low = left + (right - left) * 0.2;
    let high = left + (right - left) * 0.8;
    let x0 = profile.iter().position(|v| *v >= low).unwrap();
    let x1 = profile.iter().position(|v| *v >= high).unwrap();
    (x1 - x0) as f64 / scale as f64
}

pub(crate) fn assert_frame(
    state: &CompositorState,
    frame: &[u8],
    dark: bool,
    scale: u32,
    renderer: &str,
) {
    let (width, height) = state.output.physical_size;
    assert!(
        super::glass::bar_blur_radius() >= 8,
        "the actual shell material must request radius >=8"
    );
    assert!(
        super::SsdLook::for_state(state).blur_radius >= 8,
        "the actual SSD material must request radius >=8"
    );
    assert_eq!(frame.len(), (width * height * 4) as usize);
    // BL4415: with the window acrylic (docs/design/window-acrylic/spec.md "Thick frost") the title bar is the acrylic pane: what lies behind
    // makes `wallpaper` of it (18%), the tint the rest (82%), then the 2% lift toward white; its tint as measured here is 1 - wallpaper
    let acrylic = crate::window_acrylic::enabled().then(|| crate::window_acrylic::active_tokens(dark));
    for (name, y, alpha, lift) in [
        // BL4201: the top bar is material.chrome (dark tint 0.52, light 0.70) and the bar's popovers material.popover (0.54 / 0.74)
        ("bar", 14, crate::shell::glass::material_mode_num("chrome", "tint_alpha", dark).unwrap() as f64, 0.05),
        ("popover", 100, crate::shell::glass::material_mode_num("popover", "tint_alpha", dark).unwrap() as f64, 0.05),
        (
            "ssd",
            // BL3542: a row of the title bar under its caption: the caption's strokes (rows 215 to 224, x 444 to 460, since the title text
            // moved right of the window controls) lie in the right plateau of the profile and made the measured tint read 0.38; the bar
            // spans rows 211 to 237
            230,
            acrylic.map_or(super::SsdLook::for_state(state).bar_alpha as f64 / 255.0, |t| 1.0 - t.wallpaper as f64),
            acrylic.map_or(0.05, |t| t.lift as f64),
        ),
    ] {
        let values = profile(frame, width, y, scale);
        let spread = transition_width(&values, scale);
        assert!(spread >= 16.0, "{renderer} {name} dark={dark} scale={scale}: measured 20–80% transition {spread}px cannot prove radius >=8px");
        let n = 16 * scale as usize;
        let left = values[..n].iter().sum::<f64>() / n as f64;
        let right = values[values.len() - n..].iter().sum::<f64>() / n as f64;
        // Neutral midtones avoid luminance limiting. The documented 5% lift
        // makes a 32/255 wallpaper step transmit 30.4/255 before the tint.
        let measured_alpha = 1.0 - (right - left) / (32.0 * (1.0 - lift));
        assert!((measured_alpha - alpha).abs() <= 0.065,
            "{renderer} {name} dark={dark} scale={scale}: measured tint {measured_alpha}, expected {alpha}");
        let detail = values
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0.0, f64::max);
        assert!(
            detail <= 4.5,
            "{renderer} {name}: 4px detail must be suppressed, max adjacent jump={detail}"
        );
        eprintln!("BL984 {renderer} {name} dark={dark} scale={scale}: transition={spread:0.1}px alpha={measured_alpha:0.3} detail={detail:0.2}");
    }
    let dir = std::env::temp_dir().join("bl984-composed-dev");
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(
        dir.join(format!("{renderer}-dark{dark}-{scale}.png")),
        frame,
        width,
        height,
        image::ColorType::Rgba8,
    )
    .unwrap();
}

/// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome's title bar tint is the bar material's.
#[test]
fn bl984_composed_materials_measure_blur_spread_tint_and_detail() {
    crate::window_acrylic::set_enabled_for_test(false);
    bl984_composed_body();
}

/// BL4415 (window acrylic on, the shipped default): the title bar's tint is the acrylic's 1 - wallpaper (0.82), its blur the acrylic's wide one.
#[test]
fn bl4415_composed_materials_measure_the_acrylic_title_bar() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl984_composed_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl984_composed_body() {
    let _home = crate::home_guard();
    for dark in [true, false] {
        for scale in [1, 2] {
            let state = scene(dark, scale);
            let frame = super::capture_screenshot(&state).unwrap();
            assert_frame(&state, &frame, dark, scale, "cpu");
        }
    }
}

#[test]
fn bl984_sharp_and_opaque_profiles_cannot_satisfy_the_measurement() {
    let sharp: Vec<_> = (0..280)
        .map(|x| if x < 140 { 20.0 } else { 40.0 })
        .collect();
    assert_eq!(transition_width(&sharp, 1), 0.0);
    assert!(std::panic::catch_unwind(|| transition_width(&vec![20.0; 280], 1)).is_err());
}

#[test]
fn bl984_measured_spread_rejects_a_real_under_eight_pixel_blur() {
    let pixels: Vec<u8> = (0..400)
        .flat_map(|_| {
            (0..640).flat_map(|x| {
                let v = if x < 320 { 56u8 } else { 88u8 };
                [v, v, v, 255]
            })
        })
        .collect();
    let area = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 400,
    };
    let (_, too_sharp) = super::glass::blurred_region(&pixels, 640, 400, area, 4);
    let spread = transition_width(&profile(&too_sharp, 640, 200, 1), 1);
    assert!(
        spread < 16.0,
        "the composed-profile threshold must reject a real radius-four blur, spread={spread}"
    );
}
