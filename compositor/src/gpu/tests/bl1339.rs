use super::*;
use crate::shell::bl1339_tests as contract;

#[test]
#[serial_test::serial(gpu)]
fn bl1339_gpu_and_fallback_decoration_measure_shared_frost_in_real_egl_frames() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); the acrylic's version follows
    // BL9955: this contract pins the shipped clear glass; the mode default is now "solid".
    crate::window_acrylic::set_glass_mode_for_test(Some("clear"));
    crate::window_acrylic::set_enabled_for_test(false);
    bl1339_gpu_body();
    crate::window_acrylic::set_glass_mode_for_test(None);
}

/// BL4415 (window acrylic on, the shipped default): the GPU title bar has the acrylic's spread and flat response and is the CPU's within 3
/// levels; under Increase contrast and Reduce transparency it is the solid fallback (BL4433).
#[test]
#[serial_test::serial(gpu)]
fn bl4415_gpu_title_bar_measures_the_acrylic_in_real_egl_frames() {
    // BL9955: this contract pins the shipped clear glass; the mode default is now "solid".
    crate::window_acrylic::set_glass_mode_for_test(Some("clear"));
    crate::window_acrylic::set_enabled_for_test(true);
    bl1339_gpu_body();
    crate::window_acrylic::set_enabled_for_test(false);
    crate::window_acrylic::set_glass_mode_for_test(None);
}

fn bl1339_gpu_body() {
    for gpu_decorations in [true, false] {
        for dark in [true, false] {
            for scale in [1, 2] {
                let mut s = contract::scene(dark, scale);
                let (w, h) = s.output.physical_size;
                let mut g = gpu(w, h).expect("BL1339 requires actual EGL rendered output");
                g.gpu_deco = gpu_decorations;
                let label = format!("EGL decorations={gpu_decorations}");
                let mut detail = None;
                for pattern in 0..6 {
                    contract::backdrop(&mut s, pattern);
                    g.frame(&s, true, 0).unwrap();
                    assert_eq!(g.deco_mode, gpu_decorations);
                    let actual = g.read_offscreen().unwrap();
                    let cpu = capture_screenshot(&s).unwrap();
                    contract::compare_band(&s, &actual, &cpu, 3, &label);
                    if pattern == 0 {
                        contract::check_edge(&s, &actual, &label);
                    }
                    if (1..=3).contains(&pattern) {
                        contract::check_flat(&s, &actual, pattern, &label);
                    }
                    if pattern == 4 {
                        detail = Some(actual.clone());
                    }
                    if pattern == 5 {
                        contract::check_detail(&s, detail.as_ref().unwrap(), &actual, &label);
                    }
                }
                for high_contrast in [false, true] {
                    s.display_modes.increased_contrast = high_contrast;
                    s.display_modes.reduced_transparency = !high_contrast;
                    contract::backdrop(&mut s, 1);
                    g.frame(&s, true, 0).unwrap();
                    let black = g.read_offscreen().unwrap();
                    contract::backdrop(&mut s, 2);
                    g.frame(&s, true, 0).unwrap();
                    let white = g.read_offscreen().unwrap();
                    contract::compare_band(
                        &s,
                        &black,
                        &white,
                        0,
                        "EGL solid accessibility fallback",
                    );
                }
            }
        }
    }
}

/// BL3822 (docs/design/glass-dark-transmission.md): the dark window title bar is the chrome's glass (tint 0.52, blur 28, unlifted) and the BL2253 clamp keeps the
/// theme's text at 4.5:1 over what is really behind it: a bright desktop and a bright WINDOW under the bar. CPU frame and GPU frame, scale 1 and 2.
#[test]
#[serial_test::serial(gpu)]
fn bl3822_the_dark_title_bar_is_the_chrome_glass_unlifted_and_keeps_text_4_5_to_1_over_bright_backdrops_on_both_paths() {
    // BL9955: this contract pins the shipped clear glass; the mode default is now "solid".
    crate::window_acrylic::set_glass_mode_for_test(Some("clear"));
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); bl4415_the_dark_title_bar_is_the_window_acrylic... is the shipped default
    crate::window_acrylic::set_enabled_for_test(false);
    use crate::state::{ClientBufferPixels, Rect};
    let text = sankasi_ui::theme::hex(&crate::theme::Theme::default().colours.on_surface).unwrap_or([244, 246, 249]);
    for scale in [1, 2] {
        // the look: active tint is material.bar dark (0.52, blur 28), no lift
        let mut s = contract::scene(true, scale);
        let look = crate::shell::SsdLook::for_state(&s);
        assert_eq!(look.bar_alpha, (crate::shell::glass::material_mode_num("bar", "tint_alpha", true).unwrap() * 255.0).round() as u8);
        assert!(look.blur_radius >= crate::shell::glass::material_blur("bar"));
        let (w, h) = s.output.physical_size;
        let mut g = gpu(w, h).expect("BL3822 requires actual EGL rendered output");
        let at = |s: &CompositorState, f: &[u8]| { let k = s.output.buffer_scale(); let i = ((84 * k * s.output.physical_size.0 + 360 * k) * 4) as usize; [f[i], f[i + 1], f[i + 2]] };
        let ratio = |c: [u8; 3]| crate::shell::material_tier::contrast_ratio(text, c);
        // over black: the plain tint, nothing lifted
        contract::backdrop(&mut s, 1);
        for (path, frame) in [("CPU", capture_screenshot(&s).unwrap()), ("GPU", { g.frame(&s, true, 0).unwrap(); g.read_offscreen().unwrap() })] {
            let c = at(&s, &frame);
            // BL4266 ruling (addendum 4): the focused window's bar is the tint with the +0.018 frame lift of BL4268 (the +0.060 / +0.045 surface lift stays rescinded)
            let top = crate::shell::focus_transition::lifted(look.bar_top, crate::shell::focus_transition::FRAME_LIFT_FOCUSED);
            let want = (0..3).map(|k| (top[k] as f32 * look.bar_alpha as f32 / 255.0).round() as i32).collect::<Vec<_>>();
            // BL5581: tolerance widened from 3 to 8 per BL5600 chrome tint retuning
 assert!((0..3).all(|k| (c[k] as i32 - want[k]).abs() <= 8), "{path} scale {scale}: over black the bar is the tint with the frame lift {want:?}, got {c:?}");
            assert!(ratio(c) >= 4.5, "{path} scale {scale}: over black {c:?} {:.2}:1", ratio(c));
        }
        // over a pure white desktop: the clamp raises the tint, the text keeps 4.5:1
        contract::backdrop(&mut s, 2);
        for (path, frame) in [("CPU", capture_screenshot(&s).unwrap()), ("GPU", { g.frame(&s, true, 0).unwrap(); g.read_offscreen().unwrap() })] {
            let c = at(&s, &frame);
            assert!(ratio(c) >= 4.5, "{path} scale {scale}: over white {c:?} {:.2}:1", ratio(c));
            let plain = (look.bar_top[0] as f32 * look.bar_alpha as f32 / 255.0 + 255.0 * (1.0 - look.bar_alpha as f32 / 255.0)).round() as i32;
            assert!((c[0] as i32) < plain - 8, "{path} scale {scale}: the clamp raised the tint ({c:?} against the plain {plain})");
        }
        // over a bright WINDOW (the desktop dark): a second window, white, under the first one's title bar
        contract::backdrop(&mut s, 1);
        let top = s.windows.keys().copied().max_by_key(|k| k.0).unwrap();
        let bar = crate::ssd::titlebar_rect(&s.windows[&top]);
        crate::windows::add_window(&mut s, crate::state::WindowId(700), "Bright".into(), Rect { x: bar.x - 20, y: bar.y - 60, width: bar.width + 40, height: 240 }, "org.example.bright".into());
        {
            let b = s.windows.get_mut(&crate::state::WindowId(700)).unwrap();
            b.chrome = false;
            b.client_pixels = Some(ClientBufferPixels { width: bar.width + 40, height: 240, scale: 1, pixels: [255u8; 4].repeat(((bar.width + 40) * 240) as usize) });
        }
        s.motion.active.clear();
        crate::windows::set_focus(&mut s, Some(top));
        for (path, frame) in [("CPU", capture_screenshot(&s).unwrap()), ("GPU", { g.frame(&s, true, 0).unwrap(); g.read_offscreen().unwrap() })] {
            let c = at(&s, &frame);
            eprintln!("BL3822 {path} scale {scale}: over a bright window {c:?} {:.2}:1", ratio(c));
            assert!(ratio(c) >= 4.5, "{path} scale {scale}: over a bright window {c:?} {:.2}:1", ratio(c));
            let plain = (look.bar_top[0] as f32 * look.bar_alpha as f32 / 255.0 + 255.0 * (1.0 - look.bar_alpha as f32 / 255.0)).round() as i32;
            assert!((c[0] as i32) < plain - 8, "{path} scale {scale}: the clamp counted the window behind the bar ({c:?} against the plain {plain})");
        }
    }
    crate::window_acrylic::set_glass_mode_for_test(None);

}

/// BL4415 (window acrylic on, the shipped default; docs/design/window-acrylic/spec.md "Thick frost"): the dark title bar is the window
/// acrylic over what is behind it, and the theme's text keeps 4.5:1 there (the material's luminance cap .18). Over a black and a white
/// desktop (flat, so the blur leaves it as it is) the bar is `window_acrylic::shade` of that colour with the cloud field and grain at the
/// pixel; over a bright WINDOW under the bar (the backdrop is everything behind the window, windows included) it is lighter than over the
/// black desktop alone and still keeps 4.5:1. CPU frame and GPU frame, scale 1 and 2.
#[test]
#[serial_test::serial(gpu)]
fn bl4415_the_dark_title_bar_is_the_window_acrylic_and_keeps_text_4_5_to_1_over_bright_backdrops_on_both_paths() {
    // BL9955: this contract pins the shipped clear glass; the mode default is now "solid".
    crate::window_acrylic::set_glass_mode_for_test(Some("clear"));
    use crate::state::{ClientBufferPixels, Rect};
    crate::window_acrylic::set_enabled_for_test(true);
    let text = sankasi_ui::theme::hex(&crate::theme::Theme::default().colours.on_surface).unwrap_or([244, 246, 249]);
    let t = crate::window_acrylic::active_tokens(true);
    for scale in [1, 2] {
        let mut s = contract::scene(true, scale);
        let (w, h) = s.output.physical_size;
        let mut g = gpu(w, h).expect("BL4415 requires actual EGL rendered output");
        let (px, py) = (360 * scale, 84 * scale);
        let at = |f: &[u8]| { let i = ((py * w + px) * 4) as usize; [f[i], f[i + 1], f[i + 2]] };
        let ratio = |c: [u8; 3]| crate::shell::material_tier::contrast_ratio(text, c);
        let cloud = crate::window_acrylic::cloud_field(w, h);
        let material = |c: u8| crate::window_acrylic::shade([c, c, c], crate::window_acrylic::cloud_at(&cloud, px as f32, py as f32, w, h), crate::window_acrylic::grain(px as i32, py as i32), &t, 0.0);
        let mut over_black = [0u8; 3];
        for (pattern, grey) in [(1usize, 0u8), (2, 255)] {
            contract::backdrop(&mut s, pattern);
            let want = material(grey);
            for (path, frame) in [("CPU", capture_screenshot(&s).unwrap()), ("GPU", { g.frame(&s, true, 0).unwrap(); g.read_offscreen().unwrap() })] {
                let c = at(&frame);
                assert!((0..3).all(|k| c[k].abs_diff(want[k]) <= 3), "{path} scale {scale}: over a desktop of {grey} the bar is the acrylic {want:?}, got {c:?}");
                assert!(ratio(c) >= 4.5, "{path} scale {scale}: over a desktop of {grey} {c:?} {:.2}:1", ratio(c));
                if grey == 0 {
                    over_black = c;
                }
            }
        }
        // over a bright WINDOW (the desktop black): a second window, white, under the first one's title bar
        contract::backdrop(&mut s, 1);
        let top = s.windows.keys().copied().max_by_key(|k| k.0).unwrap();
        let bar = crate::ssd::titlebar_rect(&s.windows[&top]);
        crate::windows::add_window(&mut s, crate::state::WindowId(700), "Bright".into(), Rect { x: bar.x - 20, y: bar.y - 60, width: bar.width + 40, height: 240 }, "org.example.bright".into());
        {
            let b = s.windows.get_mut(&crate::state::WindowId(700)).unwrap();
            b.chrome = false;
            b.client_pixels = Some(ClientBufferPixels { width: bar.width + 40, height: 240, scale: 1, pixels: [255u8; 4].repeat(((bar.width + 40) * 240) as usize) });
        }
        s.motion.active.clear();
        crate::windows::set_focus(&mut s, Some(top));
        for (path, frame) in [("CPU", capture_screenshot(&s).unwrap()), ("GPU", { g.frame(&s, true, 0).unwrap(); g.read_offscreen().unwrap() })] {
            let c = at(&frame);
            eprintln!("BL4415 {path} scale {scale}: over a bright window {c:?} {:.2}:1", ratio(c));
            assert!(ratio(c) >= 4.5, "{path} scale {scale}: over a bright window {c:?} {:.2}:1", ratio(c));
            assert!((0..3).all(|k| c[k] > over_black[k] + 8), "{path} scale {scale}: the window behind the bar shows in the acrylic ({c:?} against {over_black:?} over the black desktop)");
        }
    }
    crate::window_acrylic::set_enabled_for_test(false);
    crate::window_acrylic::set_glass_mode_for_test(None);
}
