//! WN1: measure inactive opacity in composed frames after a real focus change.
use super::*;
use crate::state::{CompositorState, Rect, WindowId};

fn scene(dark: bool, scale: u32) -> (CompositorState, WindowId, WindowId) {
    let mut s = CompositorState::new(OutputConfig {
        physical_size: (600 * scale, 400 * scale),
        scale: scale as f64,
        ..Default::default()
    });
    s.windows_dark = dark;
    s.active_theme.id = sankasi_ui::theme::platform_default_theme(dark);
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.display_modes.reduced_motion = true;
    // An opaque, spatially uniform bar gives an independently sampled backing
    // colour, without assuming the theme's title_bar RGB or glass opacity.
    s.display_modes.reduced_transparency = true;
    s.cursor_position = (-10.0, -10.0);
    let ids = [WindowId(1015), WindowId(1016)];
    for (id, x, width) in [(ids[0], 60, 240), (ids[1], 360, 160)] {
        let rect = Rect {
            x,
            y: 100,
            width,
            height: 160,
        };
        crate::windows::add_window(&mut s, id, "WN1 fixture".into(), rect, String::new());
        let ws = s.windows.get_mut(&id).unwrap();
        ws.geometry = rect;
        ws.chrome = true;
        ws.maximized = false;
        ws.client_pixels = Some(ClientBufferPixels {
            width: width * scale,
            height: 160 * scale,
            scale,
            pixels: [40, 60, 80, 255].repeat((width * 160 * scale * scale) as usize),
        });
    }
    s.motion.active.clear();
    s.motion.ghosts.clear();
    focus(&mut s, ids[0]);
    (s, ids[0], ids[1])
}

fn focus(s: &mut CompositorState, id: WindowId) {
    crate::windows::set_focus(s, Some(id));
    for ws in s.windows.values_mut() {
        ws.focus_t = None;
        ws.focus_from = None;
        ws.hover_t = None;
        ws.hovered_button = None;
        ws.titlebar_pointer = false;
    }
}

fn pixel(frame: &[u8], width: u32, x: i32, y: i32, scale: u32) -> [u8; 3] {
    let n = (((y as u32 * scale) * width + x as u32 * scale) * 4) as usize;
    frame[n..n + 3].try_into().unwrap()
}

fn measure(
    active: &[u8],
    inactive: &[u8],
    s: &CompositorState,
    id: WindowId,
    scale: u32,
    renderer: &str,
) {
    // Literal §3.1 identities, in the production rect array's min/max/close order.
    let identities = [[232, 180, 74], [90, 186, 168], [232, 100, 90]];
    let width = 600 * scale;
    for (i, rect) in crate::ssd::button_rects(&s.windows[&id]).iter().enumerate() {
        let (x, y) = (rect.x + 14, rect.y + 14);
        let a = pixel(active, width, x, y, scale);
        let b = pixel(inactive, width, x, y - 7, scale);
        let p = pixel(inactive, width, x, y, scale);
        assert_eq!(a, identities[i], "{renderer}: focused button {i}");
        // BL9053 (coordinator decision 12 Dec, macOS): the inactive lights are the neutral grey token at 0.6 (was the identity desaturated 40 %)
        let muted = crate::shell::ssd_paint::inactive_control_grey(crate::shell::SsdLook::for_state(s).dark).map(|v| v as f32);
        let expected = [0, 1, 2].map(|c| (muted[c] * 0.6 + b[c] as f32 * 0.4).round() as u8);
        for c in 0..3 {
            assert!(p[c].abs_diff(expected[c]) <= 2,
                "{renderer}: button {i} inactive={p:?}, background={b:?}, expected 60% blend={expected:?}");
            if (muted[c] - b[c] as f32).abs() > 40.0 {
                let measured = (p[c] as f32 - b[c] as f32) / (muted[c] - b[c] as f32);
                assert!(
                    (measured - 0.6).abs() < 0.03,
                    "{renderer}: measured alpha {measured}"
                );
            }
        }
        assert_ne!(
            p, a,
            "{renderer}: losing focus must change actual control pixels"
        );
        println!("BL1015 {renderer} scale={scale} button={i} active={a:?} inactive={p:?} background={b:?} expected={expected:?}");
    }
    // Focus muting must not dim the application's content.
    assert_eq!(pixel(active, width, 180, 180, scale), [40, 60, 80]);
    assert_eq!(pixel(inactive, width, 180, 180, scale), [40, 60, 80]);
}

#[test]
#[serial_test::serial(gpu)]
fn bl1015_focus_change_renders_traffic_lights_at_60_percent_opacity() {
    for dark in [true, false] {
        for scale in [1, 2] {
            for gpu_decorations in [false, true] {
                let (mut s, id, other) = scene(dark, scale);
                let mut g = gpu(600 * scale, 400 * scale)
                    .expect("BL1015 requires actual headless EGL pixels");
                g.gpu_deco = gpu_decorations;
                warm(&mut g, &s);
                assert_eq!(g.deco_mode, gpu_decorations);
                assert!(
                    g.layered_frames > 0,
                    "must measure a real composed EGL frame"
                );
                let active_gpu = g.read_offscreen().unwrap();
                let active_cpu = capture_screenshot(&s).unwrap();
                focus(&mut s, other);
                g.frame(&s, true, 0).unwrap();
                let inactive_gpu = g.read_offscreen().unwrap();
                let inactive_cpu = capture_screenshot(&s).unwrap();
                let label = format!("EGL dark={dark} gpu_decorations={gpu_decorations}");
                measure(&active_gpu, &inactive_gpu, &s, id, scale, &label);
                measure(&active_cpu, &inactive_cpu, &s, id, scale, "CPU");
                if gpu_decorations {
                    if let Some(dir) = std::env::var_os("SANKASI_BL1015_EVIDENCE") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::create_dir_all(&dir).unwrap();
                        for (name, frame) in [("active", &active_gpu), ("inactive", &inactive_gpu)]
                        {
                            let mut png = tiny_skia::Pixmap::new(600 * scale, 400 * scale).unwrap();
                            png.data_mut().copy_from_slice(frame);
                            png.save_png(dir.join(format!(
                                "{}-{name}-{scale}x.png",
                                if dark { "dark" } else { "light" }
                            )))
                            .unwrap();
                        }
                    }
                }
                focus(&mut s, id);
                g.frame(&s, true, 0).unwrap();
                let restored = g.read_offscreen().unwrap();
                // Reuse both caches through another focus change; no stale muted discs.
                for r in crate::ssd::button_rects(&s.windows[&id]) {
                    assert_eq!(
                        pixel(&restored, 600 * scale, r.x + 14, r.y + 14, scale),
                        pixel(&active_gpu, 600 * scale, r.x + 14, r.y + 14, scale)
                    );
                }
            }
        }
    }
}
