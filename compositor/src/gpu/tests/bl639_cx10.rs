use super::*;

#[test]
#[serial_test::serial(gpu)]
fn bl639_live_theme_switch_updates_resident_gpu_border_slices() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback). With the acrylic a dark window has no ring slices at all: its
    // perimeter is the acrylic rim, white over its own pixels (BL4438; bl4438_the_active_window_perimeter_with_the_acrylic_...)
    crate::window_acrylic::set_enabled_for_test(false);
    let mut s = no_launcher();
    add_window(&mut s, 7, (120, 80), (260, 160), true);
    s.display_modes.reduced_transparency = true;
    s.windows_dark = true;
    let mut g = gpu(1280, 720).expect("BL639 requires measured headless EGL pixels");
    let mut previous = None;
    for theme in ["obsidian-black", "sankasi-v1", "obsidian-black", "sankasi-v1"] {
        s.active_theme.id = theme.into();
        let look = crate::shell::SsdLook::for_state(&s);
        g.frame(&s, true, 0).unwrap();
        assert!(
            g.deco_mode,
            "exercise the GPU ring slices rather than CPU decoration fallback"
        );
        assert!(
            g.layered_frames > 0,
            "exercise the existing GPU decoration path"
        );
        let frame = g.read_offscreen().unwrap();
        let cpu = capture_screenshot(&s).unwrap();
        // The opaque straight part of the left border, outside the client's pixels.
        let at = ((140 * 2) * 1280 + (120 - 1) * 2) * 4;
        let got: [u8; 3] = frame[at..at + 3].try_into().unwrap();
        for c in 0..3 {
            // BL4139: on dark the active border is the token at 35 % over what lies under it, so the check against the bare token is the CPU frame's (below) and the refresh after a theme switch
            let _ = &look;
            assert!(
                got[c].abs_diff(cpu[at + c]) <= 1,
                "{theme}: CPU/GPU border mismatch"
            );
        }
        if let Some(previous) = previous {
            assert_ne!(
                got, previous,
                "theme change must refresh the resident border slices"
            );
        }
        previous = Some(got);
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl639_gpu_frost_suppresses_sharp_client_detail_at_the_bar_material_opacity() {
    use crate::state::{ShellSurfaceId, WindowId};
    for gpu_decorations in [true, false] {
        for dark in [true, false] {
            for scale in [1, 2] {
                let (mut s, _) =
                    crate::shell::bl639_tests::scene(dark, scale, [128, 128, 128, 255]);
                s.active_theme.colours.glass_opacity =
                    crate::shell::glass::material_mode_num("bar", "tint_alpha", dark).unwrap()
                        as f64;
                let (w, h) = s.output.physical_size;
                let mut g = gpu(w, h).expect("BL639 requires actual EGL frost pixels");
                g.gpu_deco = gpu_decorations;
                g.frame(&s, true, 0).unwrap();
                assert_eq!(g.deco_mode, gpu_decorations);
                let uniform = g.read_offscreen().unwrap();
                let mut detail = vec![0; (w * h * 4) as usize];
                for y in 0..h {
                    for x in 0..w {
                        let v = if ((x / scale) / 4 + (y / scale) / 4) % 2 == 0 {
                            0
                        } else {
                            255
                        };
                        let at = ((y * w + x) * 4) as usize;
                        detail[at..at + 4].copy_from_slice(&[v, v, v, 255]);
                    }
                }
                crate::layer_shell::set_layer_buffer(
                    &mut s,
                    ShellSurfaceId(991),
                    ClientBufferPixels {
                        width: w,
                        height: h,
                        scale,
                        pixels: detail,
                    },
                );
                g.frame(&s, true, 0).unwrap();
                assert_eq!(g.deco_mode, gpu_decorations);
                let detail = g.read_offscreen().unwrap();
                let cpu = capture_screenshot(&s).unwrap();
                let bar = crate::ssd::titlebar_rect(&s.windows[&WindowId(639)]);
                for y in bar.y + 10..bar.y + 18 {
                    for x in bar.x + 150..bar.x + 350 {
                        let at = (((y as u32 * scale) * w + x as u32 * scale) * 4) as usize;
                        for c in 0..3 {
                            assert!(detail[at+c].abs_diff(uniform[at+c]) <= 3, "dark={dark} scale={scale} ({x},{y}): sharp detail leaked into GPU frost: uniform {}, checker {}", uniform[at+c], detail[at+c]);
                            assert!(
                                detail[at + c].abs_diff(cpu[at + c]) <= 3,
                                "dark={dark} scale={scale}: CPU/GPU frost coverage differs"
                            );
                        }
                    }
                }
            }
        }
    }
}
