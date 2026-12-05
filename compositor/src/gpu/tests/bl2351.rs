//! BL2351: the layered GPU frame draws the HUD pill as a layer of its own with its shadow and its glass (blur 24, saturation 0.8, grain, the
//! lift and the adaptation), so the GPU frame and the CPU frame agree over the pill.
use super::*;
use crate::state::{HudKind, HudOsd, Rect};

#[test]
#[serial_test::serial(gpu)]
fn bl2351_the_gpu_frame_draws_the_hud_pill_as_the_cpu_frame_does() {
    let (w, h) = (960u32, 540u32);
    let mut s = CompositorState::new(OutputConfig { name: "BL2351".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = false;
    s.cursor_position = (-50.0, -50.0);
    let wall: Vec<u8> = (0..w * h).flat_map(|i| { let v = if (i % w / 40) % 2 == 0 { 235u8 } else { 120 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, "bl2351-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: w, height: h, scale: 1, pixels: wall });
    s.hud_osd = Some(HudOsd { kind: HudKind::Layout("English (US)".into()), at: std::time::Instant::now() - std::time::Duration::from_millis(300), drawn: true });
    let (pill, _, _, _) = crate::shell::osd::hud_image(&s, w, h, 1).expect("the HUD is up");
    let mut g = gpu(w, h).expect("BL2351 needs surfaceless EGL");
    g.frame(&s, true, 0).unwrap();
    let gpu_px = g.read_offscreen().unwrap();
    let cpu_px = capture_screenshot(&s).unwrap();
    let (mut sum, mut n, mut worst) = (0u64, 0u64, 0u8);
    for y in pill.y..pill.y + pill.height as i32 {
        for x in pill.x..pill.x + pill.width as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            for c in 0..3 {
                let d = gpu_px[i + c].abs_diff(cpu_px[i + c]);
                sum += d as u64;
                worst = worst.max(d);
                n += 1;
            }
        }
    }
    let mean = sum as f64 / n as f64;
    let probe = ((pill.y as u32 + pill.height / 2) * w + pill.x as u32 + pill.width - 6) * 4;
    eprintln!("BL2351 pill {pill:?}: right padding gpu {:?} cpu {:?}; outside above gpu {:?} cpu {:?}", &gpu_px[probe as usize..probe as usize + 3], &cpu_px[probe as usize..probe as usize + 3],
        &gpu_px[(probe as usize - (pill.height as usize + 6) * w as usize * 4)..][..3], &cpu_px[(probe as usize - (pill.height as usize + 6) * w as usize * 4)..][..3]);
    eprintln!("BL2351: GPU against CPU over the pill: mean {mean:.2}, largest {worst}");
    assert!(mean <= 3.0, "mean difference {mean:.2} over the pill (bound 3, the BL1871 mean)");
}
