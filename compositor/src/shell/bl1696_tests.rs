//! BL1696: with Reduce transparency off the Settings sidebar is the sidebar material (a vibrancy region: the desktop behind the window,
//! blurred, under the tint); with it on the region is the opaque approximation. Measured on the compositor's real CPU frame over a
//! striped wallpaper: the region's luminance variance is visible in one state and gone in the other.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, VibrancyRegion, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
/// The Settings window and its 240 px sidebar region.
const WIN: Rect = Rect { x: 200, y: 100, width: 800, height: 500 };

fn luma(p: &[u8]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

/// Standard deviation of the luminance over the sidebar region, clear of the window edge and the content column.
fn sidebar_spread(frame: &[u8]) -> f64 {
    let mut v = Vec::new();
    for y in (WIN.y as u32 + 40)..(WIN.y as u32 + WIN.height - 40) {
        for x in (WIN.x as u32 + 30)..(WIN.x as u32 + 210) {
            v.push(luma(&frame[((y * W + x) * 4) as usize..]));
        }
    }
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

fn frame(dark: bool, reduced: bool) -> Vec<u8> {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1696".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.display_modes.reduced_transparency = reduced;
    s.display_modes.reduced_motion = true;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    // a striped wallpaper (128 px stripes: structure that survives the sidebar's blur)
    let wall: Vec<u8> = (0..W * H).flat_map(|i| { let v = if (i % W / 128) % 2 == 0 { 230u8 } else { 25 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl1696-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wall });
    // Settings: a window whose sidebar column is transparent (the app paints nothing there; the compositor's material is under it)
    let wid = WindowId(1);
    crate::windows::add_window(&mut s, wid, "Settings".into(), WIN, "org.sankasi.settings".into());
    s.motion.active.remove(&wid);
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = false;
    ws.geometry = WIN;
    let mut px = vec![0u8; (WIN.width * WIN.height * 4) as usize];
    for y in 0..WIN.height {
        for x in 240..WIN.width {
            let i = ((y * WIN.width + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[30, 34, 40, 255]);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels { width: WIN.width, height: WIN.height, scale: 1, pixels: px });
    s.vibrancy.insert(wid, vec![VibrancyRegion { x: 0, y: 0, width: 240, height: WIN.height, material: 0 }]);
    capture_screenshot(&s).unwrap()
}

#[ignore = "BL10072: no glass anywhere in windows (design review 17 Dec): this pins the withdrawn frost"]
#[test]
fn bl1696_the_settings_sidebar_shows_the_material_off_and_the_opaque_approximation_on() {
    for dark in [true, false] {
        let (glass, solid) = (sidebar_spread(&frame(dark, false)), sidebar_spread(&frame(dark, true)));
        eprintln!("BL1696 dark={dark} glass spread {glass:.2} solid spread {solid:.2}");
        // BL4494 (BL4477 visible glass): with 38% wallpaper transmission and 60 px blur, the sidebar shows soft colour
        // from the wallpaper but the blur reduces variance below the old 1.0 threshold. The material still shows structure
        // (spread > 0.3) and the opaque approximation is still flat (spread < 0.5).
        assert!(glass > 0.3, "dark={dark}: with Reduce transparency off the sidebar must show the wallpaper's soft structure, spread {glass:.2}");
        assert!(solid < 0.5, "dark={dark}: with it on the sidebar is the opaque approximation, spread {solid:.2}");
        assert!(glass > solid, "dark={dark}: the variance must differ between the states: {glass:.2} vs {solid:.2}");
    }
}
