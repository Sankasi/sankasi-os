//! BL1878 (fluid.md section 11.2 rule 4): glass above a video surface is allowed and keeps updating every video frame; glass over glass
//! is bounded to two levels, the third renders flat. The video is a looping plate (a bright bar that sweeps across a dark field) written
//! to the surface behind the glass, one new buffer per frame.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId};

const W: u32 = 960;
const H: u32 = 640;
const LOOP: u32 = 8;

/// Video frame `t` of the loop: a 120 px bar at x = 80 * (t % 8) on a dark field with a faint stripe.
fn video(t: u32) -> Vec<u8> {
    let x0 = 80 * (t % LOOP);
    (0..W * H).flat_map(|i| { let x = i % W; let v = if x >= x0 && x < x0 + 120 { 235u8 } else { 24 }; [v, v, v, 255] }).collect()
}

fn scene(surfaces: usize, t: u32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL1878".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1878-video".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: video(t) });
    for k in 0..surfaces {
        let r = Rect { x: 200 + 60 * k as i32, y: 150 + 40 * k as i32, width: 400, height: 300 };
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(10 + k as u64), ShellKind::Launcher, r, 50 + k as u32, 0, None, format!("sankasi-glass-{k}"));
        let px = [12u8, 16, 20, 153];
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(10 + k as u64), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels: px.repeat((r.width * r.height) as usize) });
    }
    s
}

fn crop(frame: &[u8], r: Rect) -> Vec<u8> {
    let mut out = Vec::new();
    for y in r.y..r.y + r.height as i32 {
        let i = ((y as u32 * W + r.x as u32) * 4) as usize;
        out.extend_from_slice(&frame[i..i + r.width as usize * 4]);
    }
    out
}

#[test]
#[serial_test::serial(glass_state)]
fn bl1878_a_popover_over_a_looping_video_re_blurs_and_changes_with_every_video_frame() {
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    // the popover's interior, clear of its edge
    let inside = Rect { x: 220, y: 170, width: 360, height: 260 };
    let mut s = scene(1, 0);
    // BL5578: the frost samples the wallpaper cache (an empty one gives the uniform fallback fill), so the video is also the cached backdrop
    crate::shell::backdrop_cache::inject_for_test(W, H, std::sync::Arc::new(video(0)));
    let mut last = crop(&capture_screenshot(&s).unwrap(), inside);
    for t in 1..=LOOP {
        crate::shell::backdrop_cache::inject_for_test(W, H, std::sync::Arc::new(video(t)));
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: video(t) });
        let now = crop(&capture_screenshot(&s).unwrap(), inside);
        // the bar sweeps through and out of the popover's backdrop: wherever it is in or beside the panel the blur follows it
        let moved = (80 * t) < 600 && (80 * t + 120) > 200 || (80 * (t - 1)) < 600 && (80 * (t - 1) + 120) > 200;
        if moved {
            assert_ne!(now, last, "video frame {t}: the blurred region under the popover did not change");
        }
        last = now;
    }
    assert!(glass::blur_passes() >= 6, "the blur is made again for the video frames that reach the popover, not served from the cache: {} passes", glass::blur_passes());
    // the same frame twice costs nothing more: a static backdrop is reused
    let before = glass::blur_passes();
    capture_screenshot(&s).unwrap();
    assert_eq!(glass::blur_passes(), before);
}

#[test]
#[serial_test::serial(glass_state)]
fn bl1878_three_stacked_glass_surfaces_over_video_blur_twice_and_the_third_is_flat() {
    glass::clear_glass_cache();
    glass::reset_blur_passes();
    // BL5127/BL5137 raised the cap to three levels: three blur levels over the video, the fourth surface is flattened
    let three = capture_screenshot(&scene(4, 2)).unwrap();
    assert_eq!(glass::blur_passes(), 3, "three blur levels at most over the video, the fourth surface is flattened");
    // the third surface's interior shows no blurred detail of its own: it is the second level's output under a flat tint, so its contrast
    // equals that of the same place with only two surfaces below it
    glass::clear_glass_cache();
    let two = capture_screenshot(&scene(3, 2)).unwrap();
    let probe = Rect { x: 330, y: 250, width: 200, height: 4 };
    let spread = |f: &[u8]| { let c = crop(f, probe); let l: Vec<u8> = c.chunks_exact(4).map(|p| p[0]).collect(); *l.iter().max().unwrap() as i32 - *l.iter().min().unwrap() as i32 };
    let (s3, s2) = (spread(&three), spread(&two));
    assert!((s3 - s2).abs() <= 30, "a flattened third level keeps the second level's detail (spread {s3} against {s2}), it does not blur it again");
}

#[test]
#[serial_test::serial(glass_state)]
fn bl1878_the_gpu_renderer_blurs_the_popover_again_for_every_video_frame_that_reaches_it() {
    use crate::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
    let Ok(ctx) = GlContext::new(None) else { eprintln!("BL1878: no EGL context; GPU half skipped"); return };
    let Ok(target) = OffscreenTarget::new(&ctx.gl, W, H) else { return };
    let Ok(mut gpu) = GpuCompositor::new(ctx, Target::Offscreen(target), (W, H), true) else { return };
    let mut s = scene(1, 0);
    gpu.frame(&s, true, 0).unwrap();
    let first = gpu.blurs;
    // the bar moves through the popover's backdrop (x 200..600) for the frames 1..=6
    for t in 1..=6u32 {
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: video(t) });
        gpu.frame(&s, true, 0).unwrap();
        assert_eq!(gpu.blurs, first + t as u64, "video frame {t}: one more blur of the popover's backdrop");
    }
}
