//! BL1647 (fluid.md section 11.2 rule 4 and section 19): glass over glass nests to two levels; a third level is flattened into the
//! second level's material instead of blurring again, and blur depth never exceeds two. Measured on the real CPU frame (a pass
//! counter) and the GPU renderer (its blur counter), with the third surface's backdrop compared to the second's output.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId};

const W: u32 = 960;
const H: u32 = 640;
/// Premultiplied 60 % tint of three distinct glass surfaces.
const A: u8 = 153;
// BL5127/BL5137 raised the blur cap to three levels (MAX_BLUR_DEPTH), so the flattened surface is the FOURTH
const TINTS: [[u8; 3]; 4] = [[20, 30, 40], [60, 20, 20], [20, 60, 20], [60, 60, 20]];

fn scene(surfaces: usize) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1647".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    let wall: Vec<u8> = (0..W * H).flat_map(|i| { let v = if (i % W / 60) % 2 == 0 { 235u8 } else { 20 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1647-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });
    for k in 0..surfaces {
        // three glass surfaces overlapping one another, bottom to top
        let r = Rect { x: 200 + 60 * k as i32, y: 150 + 40 * k as i32, width: 400, height: 300 };
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(10 + k as u64), ShellKind::Launcher, r, 50 + k as u32, 0, None, format!("sankasi-glass-{k}"));
        let t = TINTS[k];
        let px = [(t[0] as u32 * A as u32 / 255) as u8, (t[1] as u32 * A as u32 / 255) as u8, (t[2] as u32 * A as u32 / 255) as u8, A];
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(10 + k as u64), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: px.repeat((r.width * r.height) as usize) });
    }
    s
}

/// A point inside all three surfaces' overlap (third's own interior, over the second).
const PROBE: (u32, u32) = (420, 300);

fn px(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

#[test]
#[serial_test::serial(glass_state)]
fn bl1647_three_stacked_glass_surfaces_issue_two_blur_passes_and_the_third_is_flattened_on_the_cpu_frame() {
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    let two = capture_screenshot(&scene(3)).unwrap();
    assert_eq!(glass::blur_passes(), 3, "three glass levels: three passes (the cap)");
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    let three = capture_screenshot(&scene(4)).unwrap();
    assert_eq!(glass::blur_passes(), 3, "the fourth surface adds no blur pass");
    // the third's backdrop is the second's output: its translucent pixel composites straight over the two-surface frame
    let (p2, p3) = (px(&two, PROBE.0, PROBE.1), px(&three, PROBE.0, PROBE.1));
    let t = TINTS[3];
    for c in 0..3 {
        let src = (t[c] as u32 * A as u32 / 255) as f32;
        let expected = src + p2[c] as f32 * (255.0 - A as f32) / 255.0;
        assert!((p3[c] as f32 - expected).abs() <= 3.0, "channel {c}: {} vs {expected:.1} (second level output {})", p3[c], p2[c]);
    }
    // and it is not blurred again: the third's interior keeps exactly the second's own spatial structure (neighbouring pixels move together)
    let (a2, b2) = (px(&two, PROBE.0, PROBE.1), px(&two, PROBE.0 + 40, PROBE.1));
    let (a3, b3) = (px(&three, PROBE.0, PROBE.1), px(&three, PROBE.0 + 40, PROBE.1));
    for c in 0..3 {
        let d2 = a2[c] as f32 - b2[c] as f32;
        let d3 = a3[c] as f32 - b3[c] as f32;
        assert!((d3 - d2 * (255.0 - A as f32) / 255.0).abs() <= 3.0, "ch{c}: differences follow the second level's output scaled by the tint's remaining {d3} vs {d2}");
    }
}

#[test]
#[serial_test::serial(glass_state)]
fn bl1647_one_and_two_glass_surfaces_still_blur_once_each_and_separate_glass_does_not_nest() {
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    capture_screenshot(&scene(1)).unwrap();
    assert_eq!(glass::blur_passes(), 1);
    // two glass surfaces that do not overlap are both level one: two passes, no flattening
    let mut s = scene(1);
    let r = Rect { x: 700, y: 480, width: 200, height: 120 };
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(20), ShellKind::Launcher, r, 51, 0, None, "sankasi-glass-apart".into());
    let px = [10u8, 10, 10, A];
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(20), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: px.repeat((r.width * r.height) as usize) });
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    capture_screenshot(&s).unwrap();
    assert_eq!(glass::blur_passes(), 2);
}

#[test]
#[serial_test::serial(glass_state)]
fn bl1647_the_gpu_renderer_blurs_two_levels_at_most() {
    use crate::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let Ok(ctx) = GlContext::new(None) else { eprintln!("BL1647: no EGL context; GPU half skipped"); return };
    let Ok(target) = OffscreenTarget::new(&ctx.gl, W, H) else { return };
    let Ok(mut gpu) = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true) else { return };
    gpu.frame(&scene(3), true, 0).unwrap();
    // BL5127/BL5137 raised the cap to MAX_BLUR_DEPTH = 3 levels, on the GPU as on the CPU frame
    assert!(gpu.blurs <= glass::MAX_BLUR_DEPTH as u64, "three stacked glass surfaces: {} GPU blurs", gpu.blurs);
    assert!(gpu.blurs >= 1, "the first levels still blur");
}
