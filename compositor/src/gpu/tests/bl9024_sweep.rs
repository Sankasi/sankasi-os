use super::*;

/// BL9024: the CPU frame and the GPU frame agree for ANY tint a client paints and ANY wallpaper brightness under it (the tint clamp, its
/// +0.10 cap and the backdrop pull all move with those two), for the top bar and a popover, in both looks. Swept: client tint alpha 0.2 to 0.9 over a
/// flat wallpaper from black to white; the GPU must land within 8 levels of the CPU everywhere (the BL1220 bound).
#[test]
#[serial_test::serial(gpu)]
fn bl9024_cpu_and_gpu_glass_agree_over_a_sweep_of_tints_and_wallpapers() {
    let (w, h) = (640u32, 360u32);
    let mut worst = (0u8, String::new());
    for dark in [true, false] {
        for (kind, ns, rect) in [
            (ShellKind::TopBar, "sankasi-top-bar", (0u32, 0u32, 640u32, 32u32)),
            (ShellKind::Launcher, "sankasi-wifi-menu", (200, 80, 240, 160)),
        ] {
            for alpha in [0.2f32, 0.3, 0.4, 0.5, 0.7, 0.9] {
                for wall in [0u8, 64, 128, 192, 255] {
                    let mut s = state(w, h);
                    s.windows_dark = dark;
                    layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, w, h), 1, 255, 0);
                    // the desktop is a flat wallpaper
                    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: w, height: h, scale: 1, pixels: [wall, wall, wall, 255].repeat((w * h) as usize) });
                    crate::shell::backdrop_cache::inject_for_test(w, h, std::sync::Arc::new([wall, wall, wall, 255].repeat((w * h) as usize)));
                    let a = (alpha * 255.0).round() as u32;
                    let tint = if dark { [14u32, 14, 20] } else { [240, 242, 245] };
                    let px = [(tint[0] * a / 255) as u8, (tint[1] * a / 255) as u8, (tint[2] * a / 255) as u8, a as u8];
                    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), kind, Rect { x: rect.0 as i32, y: rect.1 as i32, width: rect.2, height: rect.3 }, 50, 0, None, ns.into());
                    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: rect.2, height: rect.3, scale: 1, pixels: px.repeat((rect.2 * rect.3) as usize) });
                    let Some(mut g) = gpu(w, h) else { return };
                    g.frame(&s, true, 0).unwrap();
                    let gpu_frame = g.read_offscreen().unwrap();
                    let cpu = capture_screenshot(&s).unwrap();
                    let (cx, cy) = (rect.0 + rect.2 / 2, rect.1 + rect.3 / 2);
                    let i = ((cy * w + cx) * 4) as usize;
                    let d = (0..3).map(|c| gpu_frame[i + c].abs_diff(cpu[i + c])).max().unwrap();
                    if d > worst.0 {
                        worst = (d, format!("dark={dark} {ns} alpha={alpha} wallpaper={wall}: gpu {:?} cpu {:?}", &gpu_frame[i..i + 3], &cpu[i..i + 3]));
                    }
                    eprintln!("BL9024 dark={dark} {ns} alpha={alpha} wall={wall}: gpu {:?} cpu {:?} diff {d}", &gpu_frame[i..i + 3], &cpu[i..i + 3]);
                }
            }
        }
    }
    assert!(worst.0 <= 8, "BL9024: CPU and GPU glass differ by {} levels: {}", worst.0, worst.1);
}
