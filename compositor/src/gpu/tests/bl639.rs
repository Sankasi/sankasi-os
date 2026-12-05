use super::*;

#[test]
#[serial_test::serial(gpu)]
fn bl639_gpu_decoration_uses_native_bar_frost_and_matches_cpu() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); the acrylic's version follows
    crate::window_acrylic::set_enabled_for_test(false);
    for dark in [true, false] {
        for scale in [1, 2] {
            for backdrop in [[255, 255, 255, 255], [0, 0, 0, 255], [240, 24, 64, 255]] {
                let (mut s, id) = crate::shell::bl639_tests::scene(dark, scale, backdrop);
                let (w, h) = s.output.physical_size;
                let mut g = gpu(w, h).expect("BL639 requires real surfaceless EGL composition");
                g.frame(&s, true, 0).unwrap();
                let actual = g.read_offscreen().unwrap();
                let cpu = capture_screenshot(&s).unwrap();
                crate::shell::bl639_tests::compare(&s, &actual, &cpu);
                let native = crate::shell::bl639_tests::reference(&mut s, id);
                crate::shell::bl639_tests::compare(&s, &actual, &native);
            }
        }
    }
}

/// BL4415 (window acrylic on, the shipped default): the GPU title bar is the window acrylic over the backdrop, as the CPU's
/// (bl4415_the_title_bar_is_the_window_acrylic_over_bright_dark_and_saturated_backdrops): GPU and CPU frames agree within 4 levels there.
#[test]
#[serial_test::serial(gpu)]
fn bl4415_the_gpu_title_bar_is_the_window_acrylic_and_matches_the_cpu() {
    crate::window_acrylic::set_enabled_for_test(true);
    for dark in [true, false] {
        for scale in [1, 2] {
            for backdrop in [[255, 255, 255, 255], [0, 0, 0, 255], [240, 24, 64, 255]] {
                let (s, _) = crate::shell::bl639_tests::scene(dark, scale, backdrop);
                let (w, h) = s.output.physical_size;
                let mut g = gpu(w, h).expect("BL639 requires real surfaceless EGL composition");
                g.frame(&s, true, 0).unwrap();
                let actual = g.read_offscreen().unwrap();
                let cpu = capture_screenshot(&s).unwrap();
                for (x, y) in [(240u32, 80u32), (320, 84), (400, 88), (480, 92)] {
                    let i = (((y * scale) * w + x * scale) * 4) as usize;
                    assert!((0..3).all(|c| actual[i + c].abs_diff(cpu[i + c]) <= 4), "dark={dark} scale={scale} {backdrop:?} at {x},{y}: GPU {:?} CPU {:?}", &actual[i..i + 3], &cpu[i..i + 3]);
                }
            }
        }
    }
    crate::window_acrylic::set_enabled_for_test(false);
}
