//! BL3562: the compositor applies material.popover glass behind a declared
//! blur-behind region. A Files window with Quick Look open declares a material-1
//! region for its overlay; composed over a busy window on a striped wallpaper,
//! the real CPU frame shows the wallpaper's structure blurred behind the overlay.
//! A client that does not ask (no vibrancy region) is unchanged: the overlay stays
//! the app's own opaque pixels.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, VibrancyRegion, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
/// The busy window under Files, and Files itself with its Quick Look overlay region.
const BUSY: Rect = Rect { x: 100, y: 60, width: 1000, height: 600 };
const FILES: Rect = Rect { x: 200, y: 100, width: 800, height: 500 };
/// The Quick Look overlay region, in Files-window coordinates.
const REGION: VibrancyRegion = VibrancyRegion { x: 100, y: 60, width: 600, height: 380, material: 1 };

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

/// Standard deviation of the luminance inside the overlay region, clear of its edges.
fn overlay_spread(frame: &[u8]) -> f64 {
    let mut v = Vec::new();
    let x0 = FILES.x as u32 + REGION.x as u32 + 30;
    let y0 = FILES.y as u32 + REGION.y as u32 + 30;
    for y in y0..(y0 + REGION.height - 60) {
        for x in x0..(x0 + REGION.width - 60) {
            v.push(luma(&frame[((y * W + x) * 4) as usize..]));
        }
    }
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

/// The frame with Quick Look open over Files. `asks` decides whether Files
/// declared the material-1 blur-behind region (the shipped app does exactly
/// this from its vibrancy present path).
fn frame(asks: bool) -> Vec<u8> {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL3562".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.display_modes.reduced_transparency = false;
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    // a striped wallpaper (128 px stripes: structure that survives the popover blur)
    let wall: Vec<u8> = (0..W * H).flat_map(|i| { let v = if (i % W / 128) % 2 == 0 { 230u8 } else { 25 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl3562-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });
    // the busy window under Files: fully opaque, noisy pixels
    let bid = WindowId(1);
    crate::windows::add_window(&mut s, bid, "Terminal".into(), BUSY, "org.sankasi.term".into());
    {
        let ws = s.windows.get_mut(&bid).unwrap();
        ws.chrome = false;
        ws.geometry = BUSY;
        let px: Vec<u8> = (0..BUSY.width * BUSY.height).flat_map(|i| { let v = (i * 37 % 200 + 30) as u8; [v, v, v, 255] }).collect();
        ws.client_pixels = Some(ClientBufferPixels { width: BUSY.width, height: BUSY.height, scale: 1, pixels: px });
    }
    // Files on top: opaque everywhere except the Quick Look overlay, where the app
    // presents premultiplied ARGB with (near-)transparent pixels on the glass path.
    let wid = WindowId(2);
    crate::windows::add_window(&mut s, wid, "Files".into(), FILES, "org.sankasi.files".into());
    s.motion.active.remove(&wid);
    {
        let ws = s.windows.get_mut(&wid).unwrap();
        ws.chrome = false;
        ws.geometry = FILES;
        let mut px = vec![0u8; (FILES.width * FILES.height * 4) as usize];
        for y in 0..FILES.height {
            for x in 0..FILES.width {
                let in_overlay = x >= REGION.x as u32 && x < REGION.x as u32 + REGION.width
                    && y >= REGION.y as u32 && y < REGION.y as u32 + REGION.height;
                let i = ((y * FILES.width + x) * 4) as usize;
                if in_overlay && asks {
                    // on the glass path the app presents mostly transparent
                    // premultiplied ARGB over the overlay (the light card tint)
                    px[i..i + 4].copy_from_slice(&[8, 9, 11, 26]);
                } else {
                    px[i..i + 4].copy_from_slice(&[30, 34, 40, 255]);
                }
            }
        }
        ws.client_pixels = Some(ClientBufferPixels { width: FILES.width, height: FILES.height, scale: 1, pixels: px });
    }
    if asks {
        s.vibrancy.insert(wid, vec![REGION]);
    }
    capture_screenshot(&s).unwrap()
}

#[test]
fn bl3562_quick_look_overlay_shows_the_popover_glass_and_a_client_that_does_not_ask_is_unchanged() {
    let (glass, solid) = (overlay_spread(&frame(true)), overlay_spread(&frame(false)));
    eprintln!("BL3562 glass spread {glass:.2} no-ask spread {solid:.2}");
    assert!(glass > 1.0, "the overlay must show the wallpaper's structure blurred behind it, spread {glass:.2}");
    assert!(solid < 0.5, "a client that does not ask is unchanged: the overlay stays opaque, spread {solid:.2}");
    assert!(glass > solid + 1.0, "the states must differ: {glass:.2} vs {solid:.2}");
}
