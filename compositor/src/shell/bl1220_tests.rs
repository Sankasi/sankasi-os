//! BL1220: measure the composed glass, not just blur kernels or alpha tokens.
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId,
};

pub(crate) struct Scene {
    pub state: CompositorState,
    pub scale: u32,
    pub dark: bool,
    pub glyphs: Vec<(u32, u32, [u8; 3])>,
}

fn rgb(role: &str, dark: bool) -> [u8; 3] {
    let name = sankasi_ui::theme::platform_default_theme(dark);
    let value = sankasi_ui::theme::tokens()["theme"][name]["base"][role]
        .as_str()
        .unwrap();
    let hex = value.trim_start_matches('#');
    std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
}

pub(crate) fn scene(dark: bool, scale: u32) -> Scene {
    let (w, h) = (960 * scale, 640 * scale);
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (w, h),
        scale: scale as f64,
        ..Default::default()
    });
    state.windows_dark = dark;
    state.active_theme = crate::theme::Theme::default();
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    let color = |role: &str| {
        let c = rgb(role, dark);
        format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
    };
    state.active_theme.colours.surface = color("window");
    state.active_theme.colours.on_surface = color("text_primary");
    state.cursor_position = (950.0, 630.0);
    state.display_modes.reduced_transparency = false;
    // These tests measure glass, not motion: layer clients must show their steady buffer, not the enter motion of the first frame.
    state.display_modes.reduced_motion = true;
    // A broad dark/bright wallpaper with fine 4 px detail. Both its low-frequency
    // transmission and its high-frequency suppression must survive composition.
    let mut wallpaper = Vec::with_capacity((w * h * 4) as usize);
    for _y in 0..h {
        for x in 0..w {
            let detail = if (x / (4 * scale)) % 2 == 0 { 0 } else { 16 };
            let v = if x < w / 2 { detail } else { 239 + detail };
            wallpaper.extend_from_slice(&[v, v, v, 255]);
        }
    }
    crate::layer_shell::register_layer_surface(
        &mut state,
        ShellSurfaceId(12200),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: 960,
            height: 640,
        },
        1,
        0,
        None,
        "bl1220-wallpaper".into(),
    );
    let cached = std::sync::Arc::new(wallpaper.clone());
    crate::layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(12200),
        ClientBufferPixels {
            width: w,
            height: h,
            scale,
            pixels: wallpaper,
        },
    );
    // BL5581: the frost samples the wallpaper cache (BL5151: an empty one gives the uniform fallback fill); injected after the layer is set,
    // because registering the wallpaper layer advances the wallpaper generation and a cache entry of an older generation is a miss
    crate::shell::backdrop_cache::inject_for_test(w, h, cached);
    let mut glyphs = Vec::new();
    for (id, kind, ns, r, material, role) in [
        (
            12201,
            ShellKind::TopBar,
            "sankasi-top-bar",
            Rect {
                x: 0,
                y: 0,
                width: 960,
                height: 28,
            },
            // BL1316: the permanent bar is material.chrome (its own tint alpha and 16 px frost), not the popovers' bar material
            "chrome",
            "titlebar",
        ),
        (
            12202,
            ShellKind::Launcher,
            "sankasi-volume",
            Rect {
                x: 160,
                y: 56,
                width: 640,
                height: 128,
            },
            "popover",
            "overlay",
        ),
    ] {
        let (cw, ch) = (r.width * scale, r.height * scale);
        let a = (super::glass::material_mode_num(material, "tint_alpha", dark).unwrap() * 255.0)
            .round() as u8;
        let tint = rgb(role, dark);
        let p = [
            ((tint[0] as u32 * a as u32 + 127) / 255) as u8,
            ((tint[1] as u32 * a as u32 + 127) / 255) as u8,
            ((tint[2] as u32 * a as u32 + 127) / 255) as u8,
            a,
        ];
        let mut pixels = p.repeat((cw * ch) as usize);
        let fg = rgb("text_primary", dark);
        super::draw_aa_text(
            &mut pixels,
            cw,
            ch,
            16 * scale,
            5 * scale,
            "Frosted glass",
            [fg[0], fg[1], fg[2], 255],
            &super::inter_font(),
            13.0 * scale as f32,
        );
        for y in 0..ch {
            for x in 0..cw {
                let i = ((y * cw + x) * 4) as usize;
                if pixels[i + 3] == 255 {
                    glyphs.push((
                        r.x as u32 * scale + x,
                        r.y as u32 * scale + y,
                        [pixels[i], pixels[i + 1], pixels[i + 2]],
                    ));
                }
            }
        }
        crate::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(id),
            kind,
            r,
            if kind == ShellKind::TopBar { 20 } else { 50 },
            0,
            None,
            ns.into(),
        );
        crate::layer_shell::set_layer_buffer(
            &mut state,
            ShellSurfaceId(id),
            ClientBufferPixels {
                width: cw,
                height: ch,
                scale,
                pixels,
            },
        );
    }
    for id in [12203, 12204] {
        let id = WindowId(id);
        crate::windows::add_window(
            &mut state,
            id,
            "Notes".into(),
            Rect {
                x: 80,
                y: 470,
                width: 320,
                height: 120,
            },
            String::new(),
        );
        state.windows.get_mut(&id).unwrap().minimized = true;
    }
    state.motion.active.clear();
    state.switcher = Some(crate::state::Switcher {
        order: vec![WindowId(12203), WindowId(12204)],
        index: 0,
        from: 0,
        moved: None,
        same_app: false,
        // the scrim fades in over 140 ms from here on the CPU and the GPU frame, and the two frames are drawn at different times: this scene
        // measures glass, not the scrim, so it opens the switcher where its scrim has not begun (BL2591)
        opened: std::time::Instant::now() + std::time::Duration::from_secs(3600),
        // BL2749: peek starts inactive.
        peek_hover: None,
        peek_active: false,
    });
    let (r, pixels, cw, ch) = super::switcher::panel_image(&state, w, h, scale).unwrap();
    let switcher_start = glyphs.len();
    let fg = rgb("text_primary", dark);
    for y in 0..ch {
        for x in 0..cw {
            let i = ((y * cw + x) * 4) as usize;
            if pixels[i + 3] == 255 && pixels[i..i + 3] == fg {
                glyphs.push((
                    r.x as u32 + x,
                    r.y as u32 + y,
                    [pixels[i], pixels[i + 1], pixels[i + 2]],
                ));
            }
        }
    }
    assert!(
        glyphs.len() - switcher_start >= 4,
        "measure real switcher primary-text cores, not icons or translucent captions"
    );
    Scene {
        state,
        scale,
        dark,
        glyphs,
    }
}

pub(crate) fn assert_frame(scene: &Scene, frame: &[u8], renderer: &str) {
    let s = scene.scale;
    let (w, h) = scene.state.output.physical_size;
    let dir = std::env::temp_dir().join("sankasi-bl1220");
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(
        dir.join(format!(
            "{renderer}-{}-s{s}.png",
            if scene.dark { "dark" } else { "light" }
        )),
        frame,
        w,
        h,
        image::ColorType::Rgba8,
    )
    .unwrap();
    let pixel = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2]]
    };
    let panel = super::switcher::panel_rect(&scene.state, w, h, s).unwrap();
    for (name, left, right, y, minimum) in [
        ("bar", 80 * s, 880 * s, 24 * s, 14),
        ("popover", 220 * s, 740 * s, 152 * s, 14),
        (
            "switcher",
            panel.x as u32 + 30 * s,
            panel.x as u32 + panel.width - 30 * s,
            panel.y as u32 + 10 * s,
            // the switcher at tint 0.64 over saturation 0.85 (depth-text-glass.md 4.1): the wallpaper step shows by at least 40
            40,
        ),
    ] {
        let transmitted = pixel(right, y)[0] as i32 - pixel(left, y)[0] as i32;
        let edge = ((w / 2 - 24 * s)..(w / 2 + 24 * s))
            .map(|x| pixel(x, y)[0].abs_diff(pixel(x + 1, y)[0]))
            .max()
            .unwrap();
        eprintln!("BL1220 {renderer} dark={} scale={s} {name}: transmission {transmitted}, blurred edge step {edge}", scene.dark);
        assert!(transmitted >= minimum, "{renderer} {name}: wallpaper transmission is visible, got {transmitted}, need {minimum}");
        assert!(
            // depth-text-glass.md 4.1: the bar tints at 0.72, so more of the backdrop shows; a sharp edge would step by ~60
            edge <= 8,
            "{renderer} {name}: backdrop detail must be blurred, edge step {edge}"
        );
        if name != "switcher" {
            for x in [left, right] {
                // BL9003: the tint raise is capped and the glass tint is lighter; the shell's text shadow is under every glyph edge
                let contrast = crate::shell::glass::contrast_under_shadow(rgb("text_primary", scene.dark), pixel(x, y));
                assert!(
                    contrast >= 4.5,
                    "{renderer} {name}: small foreground text keeps 4.5:1 contrast, got {contrast}"
                );
            }
        }
    }
    // Switcher text lives in its title rows, not in the translucent panel
    // padding sampled above for transmission. Measure both cards' title backing.
    let (_, cards, _) = super::switcher::layout(2, 0, 960, 640);
    for card in cards {
        let bg = pixel(
            (card.x as u32 + card.width - 24) * s,
            (card.y as u32 + card.height - 24) * s,
        );
        // BL9003: the text shadow is under the title's glyph edge
        let contrast = crate::shell::glass::contrast_under_shadow(rgb("text_primary", scene.dark), bg);
        assert!(
            contrast >= 7.0,
            "{renderer} switcher title: 7:1 text contrast, got {contrast}"
        );
    }
    assert!(
        scene.glyphs.len() >= 4,
        "the fixture must render real foreground glyph cores"
    );
    for &(x, y, expected) in &scene.glyphs {
        let actual = pixel(x, y);
        assert!(
            (0..3).all(|c| actual[c].abs_diff(expected[c]) <= 2),
            "{renderer}: foreground glyph at {x},{y} must stay sharp: {actual:?} vs {expected:?}"
        );
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl1220_cpu_shell_glass_transmits_wallpaper_blurs_detail_and_keeps_text_sharp() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let scene = scene(dark, scale);
            let frame = super::capture_screenshot(&scene.state).unwrap();
            assert_frame(&scene, &frame, "cpu");
        }
    }
}
