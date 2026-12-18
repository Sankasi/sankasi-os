//! Compare decoration frost with an actual native shell-bar composition.
use super::*;
use crate::state::{
    ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId,
};

pub(crate) fn scene(dark: bool, scale: u32, background: [u8; 4]) -> (CompositorState, WindowId) {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (640 * scale, 360 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.cursor_position = (620.0, 340.0);
    s.display_modes.reduced_motion = true;
    let (w, h) = s.output.physical_size;
    crate::layer_shell::register_layer_surface(
        &mut s,
        ShellSurfaceId(991),
        ShellKind::DesktopSurface,
        Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 360,
        },
        0,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        ShellSurfaceId(991),
        ClientBufferPixels {
            width: w,
            height: h,
            scale,
            pixels: background.repeat((w * h) as usize),
        },
    );
    let id = WindowId(639);
    crate::windows::add_window(
        &mut s,
        id,
        String::new(),
        Rect {
            x: 80,
            y: 100,
            width: 480,
            height: 180,
        },
        String::new(),
    );
    let ws = s.windows.get_mut(&id).unwrap();
    ws.geometry = Rect {
        x: 80,
        y: 100,
        width: 480,
        height: 180,
    };
    ws.chrome = true;
    ws.maximized = true; // Remove the independent elevation shadow from the material comparison.
    ws.client_pixels = Some(ClientBufferPixels {
        width: 480,
        height: 180,
        scale: 1,
        pixels: [24, 92, 216, 255].repeat(480 * 180),
    });
    crate::windows::set_focus(&mut s, Some(id));
    s.motion.active.clear();
    s.motion.ghosts.clear();
    (s, id)
}

pub(crate) fn reference(s: &mut CompositorState, id: WindowId) -> Vec<u8> {
    let scale = s.output.buffer_scale();
    let look = SsdLook::for_state(s);
    let ws = &s.windows[&id];
    let bar = crate::ssd::titlebar_rect(ws);
    let (w, h) = (bar.width * scale, bar.height * scale);
    let mut pixels = vec![0; (w * h * 4) as usize];
    // Identical sharp chrome pixels, but composed by the native top-bar material.
    draw_ssd_unfrosted_at(&mut pixels, w, h, ws, scale, (bar.x, bar.y), &look);
    s.windows.clear();
    crate::layer_shell::register_layer_surface(
        s,
        ShellSurfaceId(992),
        ShellKind::TopBar,
        bar,
        100,
        0,
        None,
        String::new(),
    );
    crate::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(992),
        ClientBufferPixels {
            width: w,
            height: h,
            scale,
            pixels,
        },
    );
    capture_screenshot(s).unwrap()
}

pub(crate) fn compare(s: &CompositorState, actual: &[u8], expected: &[u8]) {
    let (width, _) = s.output.physical_size;
    let scale = s.output.buffer_scale();
    // Empty title area: no traffic-light glyphs, divider, rounded edge or text.
    for (x, y) in [
        (240, 80),
        (320, 84),
        (400, 88),
        (480, 92),
        (94, 86),
        (113, 86),
        (132, 86),
    ] {
        let i = (((y * scale) * width + x * scale) * 4) as usize;
        assert!((0..3).all(|c| actual[i+c].abs_diff(expected[i+c]) <= 24),
            "BL639 chrome must share the shell bar's neutral frost at {x},{y}: actual {:?}, native {:?}", &actual[i..i+3],&expected[i..i+3]);
    }
}

/// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome's title bar shares the shell bar's neutral frost.
#[test]
fn bl639_cpu_decoration_frost_matches_native_bar_over_bright_dark_and_saturated_backdrops() {
    crate::window_acrylic::set_enabled_for_test(false);
    for dark in [true, false] {
        for scale in [1, 2] {
            for backdrop in [[255, 255, 255, 255], [0, 0, 0, 255], [240, 24, 64, 255]] {
                let (mut s, id) = scene(dark, scale, backdrop);
                let actual = capture_screenshot(&s).unwrap();
                let native = reference(&mut s, id);
                compare(&s, &actual, &native);
            }
        }
    }
}

/// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome is opaque under Reduce transparency and Increase contrast.
#[test]
fn bl639_reduced_transparency_and_high_contrast_keep_decoration_pixels_opaque() {
    crate::window_acrylic::set_enabled_for_test(false);
    for high_contrast in [false, true] {
        let mut frames = Vec::new();
        for backdrop in [[255, 255, 255, 255], [0, 0, 0, 255]] {
            let (mut s, _) = scene(true, 1, backdrop);
            s.display_modes.reduced_transparency = !high_contrast;
            s.display_modes.increased_contrast = high_contrast;
            let look = SsdLook::for_state(&s);
            assert_eq!(look.bar_alpha, 255);
            assert_eq!(look.blur_radius, 0);
            frames.push(capture_screenshot(&s).unwrap());
        }
        for (x, y) in [(240, 80), (320, 84), (400, 88), (480, 92)] {
            let i = ((y * 640 + x) * 4) as usize;
            assert_eq!(
                &frames[0][i..i + 4],
                &frames[1][i..i + 4],
                "solid chrome must not depend on wallpaper"
            );
        }
    }
}

/// BL4415 (the shipped default, window acrylic on; docs/design/window-acrylic/spec.md: one pane for title bar and body, no frost of the bar's
/// own): over bright, dark and saturated backdrops, at both scales and in both looks, the empty title area is the window acrylic over the
/// (flat, so unblurred) backdrop: `window_acrylic::shade` with the cloud field and grain at that pixel.
#[ignore = "BL10072: no glass anywhere in windows (design review 17 Dec): this pins the withdrawn frost"]
#[test]
fn bl4415_the_title_bar_is_the_window_acrylic_over_bright_dark_and_saturated_backdrops() {
    crate::window_acrylic::set_enabled_for_test(true);
    for dark in [true, false] {
        for scale in [1, 2] {
            for backdrop in [[255u8, 255, 255, 255], [0, 0, 0, 255], [240, 24, 64, 255]] {
                let (s, _) = scene(dark, scale, backdrop);
                let (width, height) = s.output.physical_size;
                // BL5601 (owner rule BL5147): the window acrylic is made from the WALLPAPER only; this flat backdrop is that wallpaper
                crate::shell::backdrop_cache::inject_for_test(width, height, std::sync::Arc::new([backdrop[0], backdrop[1], backdrop[2], 255].repeat((width * height) as usize)));
                let actual = capture_screenshot(&s).unwrap();
                let t = crate::window_acrylic::active_tokens(dark);
                let cloud = crate::window_acrylic::cloud_field(width, height);
                for (x, y) in [(240u32, 80u32), (320, 84), (400, 88), (480, 92)] {
                    let (px, py) = (x * scale, y * scale);
                    let i = ((py * width + px) * 4) as usize;
                    let want = crate::window_acrylic::shade(
                        [backdrop[0], backdrop[1], backdrop[2]],
                        crate::window_acrylic::cloud_at(&cloud, px as f32, py as f32, width, height),
                        crate::window_acrylic::grain(px as i32, py as i32),
                        &t,
                        0.0,
                    );
                    assert!(
                        (0..3).all(|c| actual[i + c].abs_diff(want[c]) <= 4),
                        "dark={dark} scale={scale} backdrop {backdrop:?} at {x},{y}: {:?}, the acrylic {want:?}",
                        &actual[i..i + 3]
                    );
                }
            }
        }
    }
    crate::window_acrylic::set_enabled_for_test(false);
}

/// BL4433 (window acrylic on): Reduce transparency and Increase contrast both give the opaque fallback (`window_acrylic::solid`: the tint
/// lifted 10% toward white): the title bar is the same flat colour over a white and a black desktop, in both looks and at both scales.
#[test]
fn bl4433_reduce_transparency_and_increase_contrast_make_the_acrylic_solid() {
    crate::window_acrylic::set_enabled_for_test(true);
    for dark in [true, false] {
        let want = crate::window_acrylic::solid(&crate::window_acrylic::active_tokens(dark));
        for scale in [1, 2] {
            for high_contrast in [false, true] {
                for backdrop in [[255u8, 255, 255, 255], [0, 0, 0, 255]] {
                    let (mut s, _) = scene(dark, scale, backdrop);
                    s.display_modes.reduced_transparency = !high_contrast;
                    s.display_modes.increased_contrast = high_contrast;
                    let frame = capture_screenshot(&s).unwrap();
                    let (width, _) = s.output.physical_size;
                    for (x, y) in [(240u32, 80u32), (320, 84), (400, 88), (480, 92)] {
                        let i = (((y * scale) * width + x * scale) * 4) as usize;
                        assert!(
                            (0..3).all(|c| frame[i + c].abs_diff(want[c]) <= 1) && frame[i + 3] == 255,
                            "dark={dark} scale={scale} high_contrast={high_contrast} backdrop {backdrop:?} at {x},{y}: {:?}, the solid fallback {want:?}",
                            &frame[i..i + 4]
                        );
                    }
                }
            }
        }
    }
    crate::window_acrylic::set_enabled_for_test(false);
}
