use super::*;

/// BL1220: real GPU composition must retain both visible frosting and sharp text.
#[test]
#[serial_test::serial(gpu)]
fn bl1220_gpu_shell_glass_transmits_wallpaper_and_matches_cpu() {
    for dark in [true, false] {
        for scale in [1, 2] {
            let scene = crate::shell::bl1220_tests::scene(dark, scale);
            let (w, h) = scene.state.output.physical_size;
            let mut gpu = gpu(w, h).expect("BL1220 requires surfaceless EGL to measure the GPU frame");
            gpu.frame(&scene.state, true, 0).unwrap();
            let frame = gpu.read_offscreen().unwrap();
            crate::shell::bl1220_tests::assert_frame(&scene, &frame, "gpu");
            let cpu = capture_screenshot(&scene.state).unwrap();
            for (x, y) in [(80, 24), (880, 24), (220, 152), (740, 152), (400, 222), (560, 222)] {
                let i = (((y * scale) * w + x * scale) * 4) as usize;
                assert!((0..3).all(|c| frame[i + c].abs_diff(cpu[i + c]) <= 8),
                    "BL1220: GPU and CPU material pixels agree at {x},{y} (dark={dark} scale={scale}): gpu {:?} cpu {:?} clamps {:?}", &frame[i..i + 3], &cpu[i..i + 3], crate::shell::glass::clamp_log());
            }
        }
    }
}
