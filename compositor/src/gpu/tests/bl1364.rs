//! Actual headless GL elevation pixels, independent raw-token CPU references.
use super::*;
use glow::HasContext;

#[test]
#[serial_test::serial(gpu)]
fn bl1364_actual_gpu_e1_to_e4_match_raw_token_shadow_pixels_and_never_glow() {
    for scale in [1, 2] {
        let (w, h) = (640 * scale, 540 * scale);
        let mut renderer = gpu(w, h).expect("BL1364 requires actual headless EGL");
        let state = CompositorState::new(OutputConfig {
            physical_size: (w, h),
            ..Default::default()
        });
        renderer.frame(&state, true, 0).unwrap();
        println!("BL1364 GL renderer={}", unsafe {
            renderer.ctx.gl.get_parameter_string(glow::RENDERER)
        });
        let logical = Rect {
            x: 200,
            y: 160,
            width: 240,
            height: 140,
        };
        let physical = Rect {
            x: logical.x * scale as i32,
            y: logical.y * scale as i32,
            width: logical.width * scale,
            height: logical.height * scale,
        };
        for dark in [true, false] {
            for level in 1..=4 {
                let tint =
                    crate::shell::SsdLook::for_windows(&crate::theme::Theme::default(), dark)
                        .shadow_tint;
                let back = if dark {
                    [8_u8, 12, 18]
                } else {
                    [240_u8, 244, 248]
                };
                let tokens = sankasi_ui::theme::tokens();
                let raw = Box::leak(
                    tokens["elevation"]["levels"][level.to_string()]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|l| {
                            (
                                // BL4082: the dark look's geometry is y_dark / blur_dark where the level has it (this test draws the dark look)
                                l["y_dark"].as_f64().or(l["y"].as_f64()).unwrap(),
                                l["blur_dark"].as_f64().or(l["blur"].as_f64()).unwrap(),
                                l["a"].as_f64().unwrap(),
                            )
                        })
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                );
                let mut expected = [back[0], back[1], back[2], 255].repeat((w * h) as usize);
                crate::windows::motion::draw_shadow(
                    &mut expected,
                    w,
                    h,
                    logical.into(),
                    crate::windows::motion::ShadowStyle {
                        layers: raw,
                        radius: 20.0,
                    },
                    tint,
                    scale,
                    1.0,
                );
                let gl = &renderer.ctx.gl;
                if let Target::Offscreen(target) = &renderer.target {
                    unsafe {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fb));
                        gl.disable(glow::SCISSOR_TEST);
                        gl.disable(glow::BLEND);
                        gl.viewport(0, 0, w as i32, h as i32);
                        gl.color_mask(true, true, true, true);
                        gl.clear_color(
                            back[0] as f32 / 255.0,
                            back[1] as f32 / 255.0,
                            back[2] as f32 / 255.0,
                            1.0,
                        );
                        gl.clear(glow::COLOR_BUFFER_BIT);
                    }
                }
                renderer
                    .scene
                    .draw_shadow_part(
                        gl,
                        physical,
                        20.0 * scale as f32,
                        crate::shell::elevation_layers_for(level, true),
                        tint,
                        scale,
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
                let actual = renderer.read_offscreen().unwrap();
                let mut changed = 0;
                let mut error = 0_u64;
                let mut max_error = 0;
                for (a, b) in actual.chunks_exact(4).zip(expected.chunks_exact(4)) {
                    changed += usize::from(a[..3] != back);
                    for c in 0..3 {
                        let e = a[c].abs_diff(b[c]);
                        error += e as u64;
                        max_error = max_error.max(e);
                        assert!(a[c] <= back[c], "GPU cannot add a glow on dark ground");
                    }
                }
                assert!(changed > 100, "actual GPU must paint a visible e{level}");
                assert!(
                    max_error <= 2,
                    "e{level} {scale}x GPU/raw-token CPU error {max_error}"
                );
                assert!(
                    (error as f64 / ((w * h * 3) as f64)) < 0.15,
                    "GPU/CPU profile agreement"
                );
                println!("BL1364 GPU level={level} dark={dark} scale={scale} changed={changed} max_error={max_error} total_error={error}");
                if let Some(dir) = std::env::var_os("SANKASI_BL1364_EVIDENCE") {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    image::save_buffer(
                        dir.join(format!(
                            "gpu-e{level}-{}-{scale}x.png",
                            if dark { "dark" } else { "light" }
                        )),
                        &actual,
                        w,
                        h,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }
}
