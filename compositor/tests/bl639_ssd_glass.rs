//! Actual SSD pixels, per-output glass settings and solid accessibility fallbacks.
use sankasi_compositor::{
    shell::{self, SsdLook},
    state::{CompositorState, OutputConfig, OutputId, OutputInfo, Rect, WindowId},
    windows,
};
fn state(scale: u32, dark: bool, focused: bool) -> CompositorState {
    let primary = OutputConfig {
        name: "left".into(),
        physical_size: (640 * scale, 480 * scale),
        scale: scale as f64,
        ..Default::default()
    };
    let mut s = CompositorState::new(primary.clone());
    s.outputs.push(OutputInfo {
        id: OutputId(9),
        config: OutputConfig {
            name: "right".into(),
            ..primary
        },
        position: (640, 0),
        active: true,
        primary: false,
    });
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.active_theme.colours.glass_opacity =
        shell::glass::material_mode_num("chrome", "tint_alpha", dark).unwrap() as f64;
    s.glass_blur_radius_per_output.insert("left".into(), 40.0);
    s.glass_blur_radius_per_output.insert("right".into(), 96.0);
    windows::add_window(
        &mut s,
        WindowId(639),
        String::new(),
        Rect {
            x: 720,
            y: 120,
            width: 400,
            height: 220,
        },
        String::new(),
    );
    let w = s.windows.get_mut(&WindowId(639)).unwrap();
    w.geometry = Rect {
        x: 720,
        y: 120,
        width: 400,
        height: 220,
    };
    w.chrome = true;
    // Isolate material response from the independent elevation shadow.
    w.maximized = true;
    w.focused = focused;
    w.focus_t = None;
    s.motion.active.clear();
    s
}
fn backdrop(scale: u32) -> Vec<u8> {
    (0..480 * scale)
        .flat_map(|_| {
            (0..640 * scale).flat_map(|x| {
                let c = if (x / (96 * scale)) % 2 == 0 { 16 } else { 240 };
                [c, c, c, 255]
            })
        })
        .collect()
}
fn frame(s: &CompositorState, scale: u32, mut pixels: Vec<u8>) -> Vec<u8> {
    let look = SsdLook::for_state(s);
    let w = &s.windows[&WindowId(639)];
    shell::draw_window_edge(
        &mut pixels,
        640 * scale,
        480 * scale,
        w,
        scale,
        (0, 0),
        &look,
    );
    shell::draw_ssd(&mut pixels, 640 * scale, 480 * scale, w, scale, &look);
    pixels
}
fn variation(s: &CompositorState, pixels: &[u8], scale: u32) -> u64 {
    let r = sankasi_compositor::ssd::titlebar_rect(&s.windows[&WindowId(639)]);
    let y = (r.y as u32 + 5) * scale;
    let values: Vec<_> = (r.x as u32 + 140..r.x as u32 + r.width - 40)
        .map(|x| pixels[((y * 640 * scale + x * scale) * 4) as usize] as i64)
        .collect();
    // Measure visible blur directly. Shape coverage is independent of tint
    // opacity, so no radius-independent sharp residual may be subtracted.
    let mean = values.iter().sum::<i64>() / values.len() as i64;
    values.iter().map(|v| (v - mean).unsigned_abs()).sum()
}
#[test]
#[serial_test::serial]
fn bl639_current_output_override_changes_real_titlebar_blur_in_both_modes_and_scales() {
    for scale in [1, 2] {
        for dark in [true, false] {
            for focused in [true, false] {
                let mut s = state(scale, dark, focused);
                // Make radius changes measurable even after light-mode luma
                // adaptation and 8-bit quantization. Default chrome tint is
                // independently checked by the full composition oracle below.
                s.active_theme.colours.glass_opacity = 0.5;
                let view = s.enter_output_view(1).unwrap();
                assert_eq!(
                    SsdLook::for_state(&s).blur_radius,
                    96,
                    "the secondary SSD must use the same live output override as shell glass"
                );
                let wide = frame(&s, scale, backdrop(scale));
                let wide_variation = variation(&s, &wide, scale);
                s.glass_blur_radius_per_output.insert("right".into(), 40.0);
                assert_eq!(SsdLook::for_state(&s).blur_radius, 40);
                let narrow = frame(&s, scale, backdrop(scale));
                let narrow_variation = variation(&s, &narrow, scale);
                assert!(narrow_variation>wide_variation*2,"scale={scale} dark={dark} focused={focused}: configured blur must suppress backdrop detail ({wide_variation} vs {narrow_variation})");
                s.leave_output_view(view);
            }
        }
    }
}
#[test]
#[serial_test::serial]
fn bl639_real_titlebar_transmits_backdrop_and_solid_fallbacks_remove_that_transmission() {
    for scale in [1, 2] {
        for dark in [true, false] {
            for focused in [true, false] {
                let mut s = state(scale, dark, focused);
                let view = s.enter_output_view(1).unwrap();
                let at = |pixels: &[u8]| {
                    let r = sankasi_compositor::ssd::titlebar_rect(&s.windows[&WindowId(639)]);
                    let i = ((((r.y as u32 + 5) * scale) * 640 * scale
                        + (r.x as u32 + 200) * scale)
                        * 4) as usize;
                    pixels[i..i + 3].to_vec()
                };
                let black = frame(
                    &s,
                    scale,
                    [16u8, 16, 16, 255].repeat((640 * 480 * scale * scale) as usize),
                );
                let white = frame(
                    &s,
                    scale,
                    [240u8, 240, 240, 255].repeat((640 * 480 * scale * scale) as usize),
                );
                // The merged neutral frost intentionally adapts luminance. Compare
                // against the material and actual sharp overlay, rather than an
                // arbitrary pre-adaptation response threshold.
                let look = SsdLook::for_state(&s);
                let mut sharp = vec![0; (640 * 480 * scale * scale * 4) as usize];
                shell::draw_ssd_unfrosted_at(
                    &mut sharp,
                    640 * scale,
                    480 * scale,
                    &s.windows[&WindowId(639)],
                    scale,
                    (0, 0),
                    &look,
                );
                let r = sankasi_compositor::ssd::titlebar_rect(&s.windows[&WindowId(639)]);
                let i = ((((r.y as u32 + 5) * scale) * 640 * scale + (r.x as u32 + 200) * scale)
                    * 4) as usize;
                for (value, actual) in [(16u8, &black), (240u8, &white)] {
                    // BL2541 (depth-text-glass-rev1.md 2.1, 4.1): the title bar's backdrop takes its own row: saturation 0.65 (a grey is
                    // unchanged), the material's grain, no lift toward white and no luminance adaptation
                    let material = [value, value, value, 255];
                    for c in 0..3 {
                        let a = sharp[i + 3] as u32;
                        let under = material[c] as u32;
                        let expected = sharp[i + c] as u32 + (under * (255 - a) + 127) / 255;
                        assert!(
                            (actual[i + c] as i32 - expected as i32).abs() <= 4, // the grain: 0.010 of full scale, about 2.6 levels peak
                            "SSD must compose the title bar's own material (rev1 row `bar`) at the configured tint"
                        );
                    }
                }
                assert!(
                    at(&white).iter().zip(at(&black)).all(|(a, b)| *a > b),
                    "neutral frost must preserve actual backdrop transmission"
                );

                for high_contrast in [false, true] {
                    s.display_modes.reduced_transparency = !high_contrast;
                    s.display_modes.increased_contrast = high_contrast;
                    let look = SsdLook::for_state(&s);
                    assert_eq!((look.bar_alpha, look.blur_radius), (255, 0));
                    let a = frame(
                        &s,
                        scale,
                        [16u8, 16, 16, 255].repeat((640 * 480 * scale * scale) as usize),
                    );
                    let b = frame(
                        &s,
                        scale,
                        [240u8, 240, 240, 255].repeat((640 * 480 * scale * scale) as usize),
                    );
                    let r = sankasi_compositor::ssd::titlebar_rect(&s.windows[&WindowId(639)]);
                    let i = ((((r.y as u32 + 5) * scale) * 640 * scale
                        + (r.x as u32 + 200) * scale)
                        * 4) as usize;
                    assert_eq!(
                        &a[i..i + 4],
                        &b[i..i + 4],
                        "solid chrome cannot depend on backdrop"
                    );
                }
                s.leave_output_view(view);
            }
        }
    }
}

#[test]
#[serial_test::serial]
fn bl639_startup_and_live_config_use_the_same_view_material_as_the_shell() {
    use std::time::{Duration, Instant};
    struct Env(Option<std::ffi::OsString>);
    impl Drop for Env {
        fn drop(&mut self) {
            if let Some(old) = &self.0 {
                std::env::set_var("XDG_CONFIG_HOME", old)
            } else {
                std::env::remove_var("XDG_CONFIG_HOME")
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    let _env = Env(std::env::var_os("XDG_CONFIG_HOME"));
    std::env::set_var("XDG_CONFIG_HOME", root.path());
    let path = root.path().join("sankasi/desktop.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"glass_blur_radius_per_output":{"left":40,"right":72},"allow_user_screencopy":true}"#,
    )
    .unwrap();
    let mut s = state(1, true, true);
    s.load_platform_settings();
    assert_eq!(
        s.glass_blur_radius_per_output["right"], 72.0,
        "startup must initialize the live material map"
    );
    let view = s.enter_output_view(1).unwrap();
    assert_eq!(SsdLook::for_state(&s).blur_radius, 72);
    assert_eq!(
        SsdLook::for_state(&s).blur_radius,
        shell::glass_blur_radius_for_output(&s)
    );
    let mut watch = sankasi_compositor::config::platform_files::LiveDesktop::new();
    std::fs::write(
        &path,
        r#"{"glass_blur_radius_per_output":{"left":40,"right":48},"allow_user_screencopy":true}"#,
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(cfg) = watch.poll() {
            s.glass_blur_radius_per_output = cfg.glass_blur_radius_per_output;
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(SsdLook::for_state(&s).blur_radius, 48);
    assert_eq!(
        SsdLook::for_state(&s).blur_radius,
        shell::glass_blur_radius_for_output(&s)
    );
    s.leave_output_view(view);
    assert_eq!(SsdLook::for_state(&s).blur_radius, 40);
}
