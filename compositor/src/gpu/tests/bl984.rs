use super::*;

#[test]
#[serial_test::serial(gpu)]
fn bl984_gpu_composed_materials_measure_blur_spread_tint_and_detail() {
    // BL4415: the earlier chrome (the SANKASI_WINDOW_ACRYLIC=0 rollback); the acrylic's version follows
    crate::window_acrylic::set_enabled_for_test(false);
    bl984_gpu_body();
}

/// BL4415 (window acrylic on, the shipped default): the GPU title bar's tint is the acrylic's 1 - wallpaper (0.82), and the GPU frame is the CPU's.
#[test]
#[serial_test::serial(gpu)]
fn bl4415_gpu_composed_materials_measure_the_acrylic_title_bar() {
    crate::window_acrylic::set_enabled_for_test(true);
    bl984_gpu_body();
    crate::window_acrylic::set_enabled_for_test(false);
}

fn bl984_gpu_body() {
    let _home = crate::home_guard();
    for dark in [true, false] {
        for scale in [1, 2] {
            let state = crate::shell::bl984_composed_tests::scene(dark, scale);
            let (w, h) = state.output.physical_size;
            let mut gpu =
                gpu(w, h).expect("BL984 requires surfaceless EGL, not a skipped GPU test");
            gpu.frame(&state, true, 0).unwrap();
            let frame = gpu.read_offscreen().unwrap();
            crate::shell::bl984_composed_tests::assert_frame(&state, &frame, dark, scale, "gpu");
            let cpu = capture_screenshot(&state).unwrap();
            for y in [14, 100, 224] {
                for x in 200..440 {
                    let i = (((y * scale) * w + x * scale) * 4) as usize;
                    assert!((0..3).all(|c| frame[i + c].abs_diff(cpu[i + c]) <= 3),
                        "BL984 GPU/CPU measured profile differs at {x},{y}, dark={dark}, scale={scale}, gpu={:?} cpu={:?}", &frame[i..i+3], &cpu[i..i+3]);
                }
            }
        }
    }
}
