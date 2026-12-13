//! BL9053 (coordinator decision 12 Dec, macOS behaviour): an inactive window's content is not dimmed, and its three traffic lights are one neutral
//! grey (the `chrome.titlebar.macos_buttons.inactive_grey` token at the 0.6 inactive opacity), on the CPU frame and the GPU frame alike.
use super::*;

#[test]
#[serial_test::serial(gpu)]
fn bl9053_inactive_traffic_lights_are_neutral_grey_on_both_paths() {
    for dark in [true, false] {
        let mut s = state(1280, 720);
        s.windows_dark = dark;
        s.active_theme.variant = if dark { "dark" } else { "light" }.into();
        layer(&mut s, 1, ShellKind::DesktopSurface, (0, 0, 640, 360), 1, 255, 0);
        let wid = crate::state::WindowId(1);
        let r = Rect { x: 220, y: 100, width: 200, height: 150 };
        crate::windows::add_window(&mut s, wid, "W".into(), r, String::new());
        {
            let ws = s.windows.get_mut(&wid).unwrap();
            ws.chrome = true;
            ws.geometry = r;
            ws.focused = false;
            ws.focus_t = None;
            ws.client_pixels = Some(ClientBufferPixels { width: r.width * 2, height: r.height * 2, scale: 2, pixels: [9u8, 9, 9, 255].repeat((r.width * 2 * r.height * 2) as usize) });
        }
        s.motion.active.remove(&wid);
        let Some(mut g) = gpu(1280, 720) else { return };
        g.frame(&s, true, 0).unwrap();
        let gpu_px = g.read_offscreen().unwrap();
        let cpu = capture_screenshot(&s).unwrap();
        let ws = &s.windows[&wid];
        let mut seen = Vec::new();
        for b in crate::ssd::button_rects(ws).iter() {
            // the disc's centre, below where a glyph would be
            let (x, y) = (((b.x + b.width as i32 / 2) * 2) as u32, ((b.y + b.height as i32 / 2) * 2 + 4) as u32);
            let i = ((y * 1280 + x) * 4) as usize;
            // the title bar beside the disc (3 logical px outside its 6 px radius), which shows through the light's 0.6 opacity
            let j = ((y * 1280 + x + 18) * 4) as usize;
            let grey = crate::shell::ssd_paint::inactive_control_grey(dark);
            for (path, f) in [("CPU", &cpu), ("GPU", &gpu_px)] {
                let p = [f[i], f[i + 1], f[i + 2]];
                let bar = [f[j], f[j + 1], f[j + 2]];
                // un-blend the bar: what the light itself is
                let light: [f32; 3] = std::array::from_fn(|c| (p[c] as f32 - 0.4 * bar[c] as f32) / 0.6);
                assert!((0..3).all(|c| (light[c] - grey[c] as f32).abs() <= 4.0),
                    "{path} dark={dark}: the inactive light at {x},{y} is {p:?} over the bar {bar:?}, i.e. {light:?}, not the neutral grey {grey:?}");
                seen.push((path, p));
            }
            let d = (0..3).map(|c| gpu_px[i + c].abs_diff(cpu[i + c])).max().unwrap();
            assert!(d <= 3, "dark={dark}: the inactive light at {x},{y} differs between the GPU and the CPU frame by {d}");
        }
        // the three lights are the same grey
        let cpu_lights: Vec<_> = seen.iter().filter(|(p, _)| *p == "CPU").map(|(_, c)| *c).collect();
        for c in &cpu_lights {
            assert!((0..3).all(|k| c[k].abs_diff(cpu_lights[0][k]) <= 2), "dark={dark}: the three inactive lights are one grey: {cpu_lights:?}");
        }
    }
}
