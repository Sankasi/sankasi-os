//! BL1984 (BL1865 follow-up, shader change): the shadow profile texture is the size-independent edge term of each layer, shared by every
//! frame size of one size class (the shader subtracts two lookups), so a drag-resize inside a class builds no new profile.
use super::*;
use crate::gpu::scene::shadow_size_class;

const W: u32 = 1100;
const H: u32 = 900;

/// The exact shadow of a frame as the CPU's mask defines it (coverage columns times rows, per layer), as the level of white left
/// by a black shadow: `255 * (1 - alpha)` rounded the way the shader rounds alpha to 8 bits.
fn exact_level(frame: Rect, layers: &[(f64, f64, f64)], k: u32, x: i32, y: i32) -> u8 {
    use crate::windows::motion::coverage;
    let kf = k as f64;
    let (px, py) = ((x - frame.x) as f64 + 0.5, (y - frame.y) as f64 + 0.5);
    let mut keep = 1.0;
    for &(oy, blur, a) in layers {
        let sigma = blur * kf / 2.0;
        let c = coverage(px, 0.0, frame.width as f64, sigma);
        let r = a * coverage(py, oy * kf, frame.height as f64 + oy * kf, sigma);
        keep *= 1.0 - r * c;
    }
    let alpha = ((1.0 - keep) * 255.0 + 0.5).floor() / 255.0;
    (255.0 * (1.0 - alpha)).round() as u8
}

/// Draw the shadow of `frame` over white and read the frame back.
fn gpu_shadow(g: &mut GpuCompositor, frame: Rect, layers: &[(f64, f64, f64)]) -> Vec<u8> {
    let gl = &g.ctx.gl;
    if let Target::Offscreen(t) = &g.target {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.fb));
            gl.viewport(0, 0, W as i32, H as i32);
            gl.clear_color(1.0, 1.0, 1.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }
    let part = Rect { x: 0, y: 0, width: W, height: H };
    g.scene.draw_shadow_part(gl, frame, 0.0, layers, [0, 0, 0], 1, part, (W, H), 1.0).unwrap();
    g.read_offscreen().unwrap()
}

#[test]
#[serial_test::serial(gpu)]
fn bl1984_a_drag_resize_inside_a_size_class_builds_no_profile_and_across_the_boundary_exactly_one() {
    let mut g = gpu(W, H).expect("BL1984 needs surfaceless EGL");
    let layers = crate::shell::elevation_layers_for(3, true);
    let part = Rect { x: 0, y: 0, width: W, height: H };
    let at = |w: u32, h: u32| Rect { x: 300, y: 200, width: w, height: h };
    let mut draw = |g: &mut GpuCompositor, f: Rect| {
        let gl = &g.ctx.gl;
        g.scene.draw_shadow_part(gl, f, 0.0, layers, [0, 0, 0], 1, part, (W, H), 1.0).unwrap();
    };
    draw(&mut g, at(330, 250));
    assert_eq!(g.scene.shadow_builds.0, 1, "the first frame builds the class's profile");
    // a drag-resize: 330 -> 500 px wide in 1 px steps, all in the 512 class
    for w in 331..=500 {
        draw(&mut g, at(w, 250 + (w - 330) / 2));
    }
    assert_eq!(g.scene.shadow_builds.0, 1, "170 sizes inside one class: zero builds");
    // across the boundary (512 -> 513 px is the 1024 class): exactly one build, then none while the drag stays in that class
    draw(&mut g, at(513, 340));
    assert_eq!(g.scene.shadow_builds.0, 2, "across the class boundary: exactly one build");
    for w in 514..=700 {
        draw(&mut g, at(w, 340));
    }
    assert_eq!(g.scene.shadow_builds.0, 2);
    assert_eq!(shadow_size_class(330), 512);
    assert_eq!(shadow_size_class(513), 1024);
}

#[test]
#[serial_test::serial(gpu)]
// BL5612: the shadow follows the rounded corners now; this test measures the size class's profile against the exact SQUARE-cornered
// shadow, so it draws square corners (radius 0).
fn bl1984_the_gpu_shadow_stays_within_one_level_of_the_exact_size_shadow_at_every_size_of_a_class() {
    let mut g = gpu(W, H).expect("BL1984 needs surfaceless EGL");
    for layers in [crate::shell::elevation_layers_for(2, true), crate::shell::elevation_layers_for(3, true)] {
        // sizes spread over one class (the 512 class: 257 to 512) and the smallest and largest of it
        for (w, h) in [(260u32, 300u32), (333, 270), (400, 400), (471, 289), (512, 340), (300, 512)] {
            let frame = Rect { x: 300, y: 200, width: w, height: h };
            let px = gpu_shadow(&mut g, frame, layers);
            let (mut worst, mut darkest) = (0u8, 255u8);
            // the margin around the frame, outside it (inside, the window covers the shadow)
            for y in (frame.y - 70)..(frame.y + h as i32 + 110) {
                for x in (frame.x - 70)..(frame.x + w as i32 + 70) {
                    let inside = x >= frame.x && x < frame.x + w as i32 && y >= frame.y && y < frame.y + h as i32;
                    if inside || x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
                        continue;
                    }
                    let i = ((y as u32 * W + x as u32) * 4) as usize;
                    let want = exact_level(frame, layers, 1, x, y);
                    worst = worst.max(px[i].abs_diff(want));
                    darkest = darkest.min(px[i]);
                }
            }
            assert!(darkest < 230, "{w} x {h}: the shadow is really drawn (darkest level {darkest})");
            assert!(worst <= 1, "{w} x {h}: the GPU shadow is {worst} levels from the exact-size shadow");
        }
    }
}
