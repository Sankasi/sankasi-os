//! BL2282: live captures of an e2 popover, an e3 launcher and an e4 active window over the same backdrop, compared with the luminance profile of
//! the spec layers (`crate::elevation_profile`) at 2, 6, 14 and 40 px below the edge; the measured against predicted values are printed.
use super::*;
use crate::elevation_profile as ep;
use crate::state::{ClientBufferPixels, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};

const BACKDROP: [u8; 3] = [170, 176, 184];

fn base(dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig { name: "BL2282".into(), physical_size: (1920, 1080), scale: 1.0, ..Default::default() });
    s.display_modes.reduced_motion = true;
    s.cursor_position = (-50.0, -50.0);
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
    let plate = [BACKDROP[0], BACKDROP[1], BACKDROP[2], 255].repeat(1920 * 1080);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: 1920, height: 1080 }, 1, 0, None, "spec-plate".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: 1920, height: 1080, scale: 1, pixels: plate });
    s
}

fn px(f: &[u8], x: i32, y: i32) -> [u8; 3] {
    let i = ((y as u32 * 1920 + x as u32) * 4) as usize;
    [f[i], f[i + 1], f[i + 2]]
}

/// The measured series below `rect`'s bottom edge: the frame with the surface against the frame without it.
fn measure(level: u8, dark: bool, with: &[u8], without: &[u8], rect: Rect, tint: [u8; 3]) -> Vec<ep::Sample> {
    let r = (rect.x as f64, rect.y as f64, rect.width as f64, rect.height as f64);
    let mid_x = rect.x + rect.width as i32 / 2;
    let bottom = rect.y + rect.height as i32;
    let mut series = ep::predicted_series(level, dark, r, tint, |d| px(without, mid_x, bottom + d - 1));
    for s in &mut series {
        s.measured = px(with, mid_x, bottom + s.offset - 1);
    }
    series
}

fn layer_scene(dark: bool, ns: &str, rect: Rect, visible: bool) -> CompositorState {
    let mut s = base(dark);
    let px_ = [dark as u8 * 14 + (!dark) as u8 * 245, dark as u8 * 18 + (!dark) as u8 * 246, dark as u8 * 22 + (!dark) as u8 * 249, 255].repeat((rect.width * rect.height) as usize);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(2), ShellKind::Launcher, rect, 50, 0, None, ns.into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(2), ClientBufferPixels { width: rect.width, height: rect.height, scale: 1, pixels: px_ });
    s.shell_surfaces.get_mut(&ShellSurfaceId(2)).unwrap().visible = visible;
    s
}

fn window_scene(dark: bool, minimized: bool) -> (CompositorState, Rect) {
    let mut s = base(dark);
    let at = Rect { x: 300, y: 200, width: 400, height: 300 };
    crate::windows::add_window(&mut s, WindowId(1), "Live".into(), at, "org.sankasi.files".into());
    s.motion.active.clear();
    let ws = s.windows.get_mut(&WindowId(1)).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels { width: at.width, height: at.height, scale: 1, pixels: [60u8, 70, 80, 255].repeat((at.width * at.height) as usize) });
    ws.minimized = minimized;
    if !minimized {
        crate::windows::activate(&mut s, WindowId(1));
    }
    // the shadow is cast from the window's outer edge (the frame with its border and ring), as BL2146 measures it
    let frame = crate::ssd::edge_rect(&s.windows[&WindowId(1)]);
    (s, frame)
}

#[test]
fn bl2282_live_captures_of_e2_e3_and_e4_match_the_analytic_profile_and_print_measured_against_predicted() {
    let tol = 22;
    for dark in [true, false] {
        let mut report = String::new();
        // e2: a bar popover; e3: the launcher
        for (level, ns, rect) in [(2u8, "sankasi-calendar", Rect { x: 300, y: 200, width: 280, height: 200 }), (3, "sankasi-launcher", Rect { x: 300, y: 200, width: 520, height: 300 })] {
            glass::clear_glass_cache();
            let with = capture_screenshot(&layer_scene(dark, ns, rect, true)).unwrap();
            let without = capture_screenshot(&layer_scene(dark, ns, rect, false)).unwrap();
            let tint = SsdLook::for_state(&layer_scene(dark, ns, rect, true)).shadow_tint;
            let series = measure(level, dark, &with, &without, rect, tint);
            report.push_str(&ep::report(level, &format!("{ns} dark={dark}"), &series));
            if let Err(e) = ep::verify(level, &series, tol) {
                panic!("{e}\n{report}");
            }
        }
        // e4: the active window
        glass::clear_glass_cache();
        let (s_with, frame) = window_scene(dark, false);
        let (s_without, _) = window_scene(dark, true);
        let with = capture_screenshot(&s_with).unwrap();
        let without = capture_screenshot(&s_without).unwrap();
        let tint = SsdLook::for_state(&s_with).shadow_tint;
        let series = measure(4, dark, &with, &without, frame, tint);
        report.push_str(&ep::report(4, &format!("active window dark={dark}"), &series));
        println!("BL2282 live profile, measured against predicted:\n{report}");
        if let Err(e) = ep::verify(4, &series, tol) {
            panic!("{e}\n{report}");
        }
    }
}

// BL4053 / BL3747: the flat and gloss-ban gate moved to compositor/src/gpu/tests/bl1550.rs (bl3747_*): 900 x 508 scale 2, both paths, the level used, peak-row.
