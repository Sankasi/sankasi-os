//! BL1983 (BL1874 on the GPU): when the pixels behind a glass surface change in part, the GPU blurs that part and its reach only,
//! and the image equals what a whole blur gives.
use super::*;
use crate::state::{Rect, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
const POPOVER: Rect = Rect { x: 200, y: 100, width: 900, height: 520 };

fn scene(window_x: i32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL1983".into(), physical_size: (W, H), scale: 1.0, refresh_hz: 60, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 4.0, H as f64 - 4.0);
    let wall: Vec<u8> = (0..W * H).flat_map(|i| { let v = if (i % W / 60) % 2 == 0 { 215u8 } else { 35 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1983-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), ShellKind::Launcher, POPOVER, 50, 0, None, "sankasi-launcher".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: POPOVER.width, height: POPOVER.height, scale: 1, pixels: [14u8, 18, 22, 184].repeat((POPOVER.width * POPOVER.height) as usize) });
    let at = Rect { x: window_x, y: 300, width: 120, height: 160 };
    crate::windows::add_window(&mut s, WindowId(1), "Files".into(), at, "org.sankasi.files".into());
    s.motion.active.remove(&WindowId(1));
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.chrome = false;
    ws.client_pixels = Some(ClientBufferPixels { width: 120, height: 160, scale: 1, pixels: [180u8, 40, 40, 255].repeat(120 * 160) });
    s
}

#[test]
#[serial_test::serial(gpu)]
fn bl1983_the_gpu_blurs_only_the_part_that_changed_and_matches_a_whole_blur() {
    let mut g = gpu(W, H).expect("BL1983 needs surfaceless EGL");
    let mut s = scene(1150);
    for _ in 0..3 {
        g.frame(&s, true, 0).unwrap();
    }
    let (px0, part0, blurs0) = (g.scene.blur_px, g.scene.blur_partial, g.blurs);
    assert!(px0 > 0 && part0 == 0);
    // the window moves left, into the popover's right edge
    let mut at = s.windows[&WindowId(1)].geometry;
    at.x = 1040;
    s.windows.get_mut(&WindowId(1)).unwrap().geometry = at;
    for _ in 0..3 {
        g.frame(&s, true, 0).unwrap();
    }
    let whole = (POPOVER.width.div_ceil(2) * POPOVER.height.div_ceil(2)) as u64;
    assert_eq!(g.blurs - blurs0, 1, "the backdrop changed: one blur");
    assert_eq!(g.scene.blur_partial - part0, 1, "and it was a partial one");
    let wrote = g.scene.blur_px - px0;
    assert!(wrote * 3 < whole, "the partial blur wrote {wrote} half-size px of the {whole} the whole blur writes");
    let actual = g.read_offscreen().unwrap();
    // a renderer that never saw the old scene blurs the whole region
    let mut g2 = gpu(W, H).expect("second EGL context");
    for _ in 0..3 {
        g2.frame(&s, true, 0).unwrap();
    }
    assert_eq!(g2.scene.blur_partial, 0);
    let reference = g2.read_offscreen().unwrap();
    let worst = actual.iter().zip(reference.iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= 1, "the stitched GPU blur differs from a whole blur by {worst} levels");
}
