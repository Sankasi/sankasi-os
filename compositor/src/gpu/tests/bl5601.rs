//! BL5601 (owner rule BL5147): a window's glass samples a WALLPAPER-ONLY backdrop; a window behind it never shows through. Every loop review flagged
//! text from the rear window inside the front one. The paths that drew window glass fell back to the LIVE frame (rear windows in it) whenever the cached
//! wallpaper backdrop was not there (first frames, a wallpaper that does not decode, headless): the CPU pane and body, the GPU pane and the GPU chrome.
//! Render test: a text-heavy window behind a clear-glass window, with NO wallpaper cache, on the CPU frame and the GPU frame: the front window's
//! interior must equal the same frame without the rear window (no rear structure, no rear brightness).
use super::*;
use crate::state::WindowId;

const W: u32 = 1280;
const H: u32 = 720;

fn luma(p: &[u8]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }

fn scene(with_rear: bool) -> CompositorState {
    // no wallpaper file, no injected cache: the backdrop cache is empty (the fallback path)
    crate::shell::backdrop_cache::invalidate();
    let mut state = CompositorState::new(OutputConfig { name: "BL5601".into(), physical_size: (W, H), scale: 1.0, ..Default::default() });
    state.windows_dark = true;
    state.active_theme.variant = "dark".into();
    state.display_modes.reduced_motion = true;
    state.cursor_position = (-100.0, -100.0);
    crate::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(1), ShellKind::DesktopSurface, crate::state::Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, String::new());
    crate::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: (0..W * H).flat_map(|_| [40u8, 52, 70, 255]).collect() });
    if with_rear {
        // the rear window: big, text-heavy (60 px bars of near-white and near-black ink), opaque
        add_window(&mut state, 5601_1, (100, 120), (760, 520), false);
        let ws = state.windows.get_mut(&WindowId(5601_1)).unwrap();
        let (bw, bh) = (760u32 * 2, 520u32 * 2);
        let mut px = Vec::with_capacity((bw * bh * 4) as usize);
        for y in 0..bh {
            for x in 0..bw {
                let ink = ((x / 60) + (y / 24)) % 2 == 0;
                let v = if ink { 250u8 } else { 8 };
                px.extend_from_slice(&[v, v, v, 255]);
            }
        }
        ws.client_pixels = Some(ClientBufferPixels { width: bw, height: bh, scale: 2, pixels: px });
    }
    // the front window: clear glass body (a fully transparent client), overlapping the rear one
    add_window(&mut state, 5601_2, (420, 220), (640, 420), true);
    let ws = state.windows.get_mut(&WindowId(5601_2)).unwrap();
    let (bw, bh) = (640u32 * 2, 420u32 * 2);
    ws.client_pixels = Some(ClientBufferPixels { width: bw, height: bh, scale: 2, pixels: vec![0u8; (bw * bh * 4) as usize] });
    crate::windows::set_focus(&mut state, Some(WindowId(5601_2)));
    state.windows.get_mut(&WindowId(5601_2)).unwrap().focus_t = None;
    state.motion.active.clear();
    state.motion.ghosts.clear();
    state
}

/// The front window's interior that the rear window lies behind: clear of the title bar, the frame and the shadow.
fn interior() -> (u32, u32, u32, u32) {
    (460, 290, 560, 300)
}

fn compare(label: &str, with: &[u8], without: &[u8]) {
    let (x0, y0, w, h) = interior();
    let (mut diff, mut n, mut edge_with, mut edge_without) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for y in y0..y0 + h {
        for x in x0..x0 + w - 1 {
            let i = ((y * W + x) * 4) as usize;
            let j = ((y * W + x + 1) * 4) as usize;
            diff += (luma(&with[i..]) - luma(&without[i..])).abs();
            edge_with += (luma(&with[i..]) - luma(&with[j..])).abs();
            edge_without += (luma(&without[i..]) - luma(&without[j..])).abs();
            n += 1.0;
        }
    }
    let (diff, ew, eo) = (diff / n, edge_with / n, edge_without / n);
    eprintln!("BL5601 {label}: mean |with rear - without rear| {diff:.2}, edge energy {ew:.3} against {eo:.3}");
    assert!(diff <= 1.0, "{label}: the rear window shows through the front window's glass: mean difference {diff:.2} luma levels");
    assert!(ew <= eo + 0.25, "{label}: rear structure inside the front window: edge energy {ew:.3} against {eo:.3} without the rear window");
}

#[test]
#[serial_test::serial(gpu)]
fn bl5601_a_text_heavy_rear_window_adds_nothing_inside_the_front_window_on_cpu_and_gpu() {
    let (with, without) = (scene(true), scene(false));
    compare("CPU", &capture_screenshot(&with).unwrap(), &capture_screenshot(&without).unwrap());
    let Some(mut g) = gpu(W, H) else { return };
    g.frame(&with, true, 0).unwrap();
    let gw = g.read_offscreen().unwrap();
    g.frame(&without, true, 0).unwrap();
    let go = g.read_offscreen().unwrap();
    compare("GPU", &gw, &go);
}

/// BL5603 (owner, the test laptop): a static desktop makes no backdrop uploads after the first frame: the wallpaper picture (or the uniform fallback) is
/// uploaded once per picture and size, not every frame per glass surface (8 MB at 1080p over a shared-memory laptop GPU).
#[ignore = "BL10072: no glass anywhere in windows (design review 17 Dec): this pins the withdrawn frost"]
#[test]
#[serial_test::serial(gpu)]
fn bl5603_a_static_desktop_uploads_its_backdrop_once() {
    let state = scene(true);
    let Some(mut g) = gpu(W, H) else { return };
    g.frame(&state, true, 0).unwrap();
    let after_first = g.scene.tagged_uploads;
    assert!(after_first > 0, "the first frame uploads the backdrop");
    for _ in 0..4 {
        g.frame(&state, true, 0).unwrap();
    }
    assert_eq!(g.scene.tagged_uploads, after_first, "four more frames of the same desktop upload nothing");
}
