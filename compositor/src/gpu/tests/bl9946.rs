//! BL9946 (owner, PC5): the brightness and volume keys changed the level and nothing showed. PC5 draws with the GPU, whose frame had neither
//! the display's picture nor its place in the damage: over a still desktop the frame asked for it was skipped as unchanged.
use super::*;
use crate::level_osd::Level;
use crate::state::{HudKind, Rect};

fn desktop(w: u32, h: u32) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL9946".into(), physical_size: (w, h), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    let wall: Vec<u8> = (0..w * h).flat_map(|i| { let v = if (i % w / 40) % 2 == 0 { 235u8 } else { 120 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, "bl9946-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: w, height: h, scale: 1, pixels: wall });
    s
}

/// (mean, largest) difference of two frames over `r`.
fn apart(a: &[u8], b: &[u8], w: u32, r: (u32, u32, u32, u32)) -> (f64, u8) {
    let (mut sum, mut n, mut worst) = (0u64, 0u64, 0u8);
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            let i = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                let d = a[i + c].abs_diff(b[i + c]);
                sum += d as u64;
                worst = worst.max(d);
                n += 1;
            }
        }
    }
    (sum as f64 / n as f64, worst)
}

#[test]
#[serial_test::serial(gpu)]
fn bl9946_the_gpu_frame_shows_the_level_display_over_a_still_desktop_and_takes_it_away() {
    let (w, h) = (960u32, 540u32);
    let mut s = desktop(w, h);
    let mut g = gpu(w, h).expect("BL9946 needs surfaceless EGL");
    g.frame(&s, true, 0).unwrap();
    let still = g.read_offscreen().unwrap();
    let r = crate::shell::osd::pill_rect(w, h, 1);
    let all = (0, 0, w, h);
    let mut shown: Vec<Vec<u8>> = Vec::new();
    for level in [Level::Volume { percent: 25, muted: false }, Level::Volume { percent: 100, muted: false }, Level::Volume { percent: 100, muted: true }, Level::Brightness { percent: 50 }, Level::KeyboardLight { percent: 50 }] {
        s.show_level_for_key(level);
        g.frame(&s, true, 0).unwrap();
        let gpu_px = g.read_offscreen().unwrap();
        assert!(apart(&gpu_px, &still, w, r).0 > 20.0, "{level:?} is on the screen");
        let (mean, worst) = apart(&gpu_px, &capture_screenshot(&s).unwrap(), w, r);
        eprintln!("BL9946: {level:?}: GPU against CPU mean {mean:.2}, largest {worst}");
        assert!(mean <= 3.0, "{level:?}: mean difference {mean:.2} between the GPU's and the CPU's");
        if let Some(before) = shown.last() {
            assert!(apart(&gpu_px, before, w, r).1 > 60, "{level:?} is drawn anew");
        }
        shown.push(gpu_px);
    }
    if let Ok(path) = std::env::var("SANKASI_BL9946_OSD") {
        let mut sheet = tiny_skia::Pixmap::new(r.2 + 40, (r.3 + 40) * shown.len() as u32).unwrap();
        for (i, p) in shown.iter().enumerate() {
            for y in 0..r.3 + 40 {
                for x in 0..r.2 + 40 {
                    let j = (((y + r.1 - 20) * w + x + r.0 - 20) * 4) as usize;
                    sheet.pixels_mut()[((i as u32 * (r.3 + 40) + y) * (r.2 + 40) + x) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(p[j], p[j + 1], p[j + 2], 255).unwrap();
                }
            }
        }
        sheet.save_png(path).unwrap();
    }
    // its time is up: the frame asked for then is the desktop again, its shadow gone too
    s.brightness_osd.as_mut().unwrap().at -= std::time::Duration::from_millis(1500);
    g.frame(&s, true, 0).unwrap();
    assert!(apart(&g.read_offscreen().unwrap(), &still, w, all).1 <= 2, "nothing of it stays");
}

#[test]
#[serial_test::serial(gpu)]
fn bl9946_the_hud_pill_shows_over_a_still_desktop_and_goes() {
    let (w, h) = (960u32, 540u32);
    let mut s = desktop(w, h);
    let mut g = gpu(w, h).expect("BL9946 needs surfaceless EGL");
    g.frame(&s, true, 0).unwrap();
    let still = g.read_offscreen().unwrap();
    s.show_hud(HudKind::Microphone(false));
    g.frame(&s, true, 0).unwrap();
    let pill = crate::shell::osd::hud_rect(w, h, 1, 140);
    assert!(apart(&g.read_offscreen().unwrap(), &still, w, pill).0 > 20.0, "the pill is on the screen");
    s.hud_osd = None;
    g.frame(&s, true, 0).unwrap();
    assert!(apart(&g.read_offscreen().unwrap(), &still, w, (0, 0, w, h)).1 <= 2, "nothing of it stays");
}
