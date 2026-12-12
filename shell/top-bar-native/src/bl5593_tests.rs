//! BL5593: a right-click on the desktop paints the context menu as frosted popover glass with the liquid edge, on the CPU frame and the GPU frame.
//! The menu is the compositor's own overlay (state.desktop_menu), so the real compositor frames are rendered with and without it over a flat wallpaper.
use sankasi_compositor::desktop_menu::{DesktopMenu, SortBy};
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect as CRect, ShellKind, ShellSurfaceId};

const FW: u32 = 1280;
const FH: u32 = 720;
const WALL: [u8; 3] = [120, 150, 190];

fn luma3(p: &[u8]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }

fn frames(menu: Option<DesktopMenu>, dark: bool) -> (Vec<u8>, Option<Vec<u8>>) {
    let cfg = OutputConfig { name: "BL5593".into(), physical_size: (FW, FH), scale: 1.0, ..Default::default() };
    let mut state = CompositorState::new(cfg);
    state.windows_dark = dark;
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    state.display_modes.reduced_motion = true;
    state.cursor_position = (FW as f64 - 5.0, FH as f64 - 5.0);
    let wall: Vec<u8> = (0..FW * FH).flat_map(|_| [WALL[0], WALL[1], WALL[2], 255]).collect();
    sankasi_compositor::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(1), ShellKind::Wallpaper, CRect { x: 0, y: 0, width: FW, height: FH }, 0, 0, None, String::new());
    sankasi_compositor::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(1), ClientBufferPixels { width: FW, height: FH, scale: 1, pixels: wall });
    state.desktop_menu = menu;
    let cpu = sankasi_compositor::shell::capture_screenshot(&state).unwrap();
    let gpu = (|| {
        use sankasi_compositor::gpu::{GlContext, GpuCompositor, OffscreenTarget, Target};
        let ctx = GlContext::new(None).ok()?;
        let target = OffscreenTarget::new(&ctx.gl, FW, FH).ok()?;
        let mut gpu = GpuCompositor::new(ctx, Target::Offscreen(target), (FW, FH), true).ok()?;
        gpu.frame(&state, true, 0).ok()?;
        gpu.read_offscreen()
    })();
    (cpu, gpu)
}

#[test]
fn bl5593_a_desktop_right_click_paints_the_frosted_glass_menu_on_cpu_and_gpu() {
    for dark in [true, false] {
        let mut rims: Vec<f64> = Vec::new();
        let (anchor_x, anchor_y) = (400i32, 200i32);
        let menu = DesktopMenu::open(anchor_x, anchor_y, SortBy::Name);
        let rect = menu.menu_rect(FW, FH);
        let (wall_cpu, wall_gpu) = frames(None, dark);
        let (cpu, gpu) = frames(Some(menu), dark);
        let mut paths = vec![("CPU", cpu, wall_cpu)];
        if let (Some(g), Some(wg)) = (gpu, wall_gpu) { paths.push(("GPU", g, wg)); }
        for (path, f, wall) in paths {
            let at = |fr: &[u8], x: i32, y: i32| luma3(&fr[((y as u32 * FW + x as u32) * 4) as usize..]);
            let (x0, y0, w, h) = (rect.x, rect.y, rect.width as i32, rect.height as i32);
            // the menu is painted: its body differs from the bare wallpaper, and a frosted panel tints it
            let (body, wall_body) = (at(&f, x0 + w / 2, y0 + h / 2), at(&wall, x0 + w / 2, y0 + h / 2));
            assert!((body - wall_body).abs() >= 8.0, "{path} dark={dark}: the menu body ({body:.1}) must differ from the bare wallpaper ({wall_body:.1})");
            // the labels are drawn: ink variation along the first row (text), not a flat band
            let row: Vec<f64> = (x0 + 30..x0 + w - 12).map(|x| at(&f, x, y0 + 4 + 18)).collect();
            let (lo, hi) = (row.iter().cloned().fold(f64::MAX, f64::min), row.iter().cloned().fold(f64::MIN, f64::max));
            assert!(hi - lo >= 40.0, "{path} dark={dark}: the first row carries a label (ink range {:.1})", hi - lo);
            // the liquid edge: the upper rim is brighter than the body, the lower inner shadow darker (dark look)
            let rim = (x0 + w / 8..x0 + w / 2).flat_map(|x| (0..3).map(move |y| (x, y0 + y))).map(|(x, y)| at(&f, x, y)).fold(0.0, f64::max);
            let bottom = (y0 + h - 6..y0 + h - 1).map(|y| at(&f, x0 + w / 2, y)).fold(f64::MAX, f64::min);
            eprintln!("TABLE|{}|desktop-menu|{path}|rim {rim:.1}|body {body:.1}|lower shadow {bottom:.1}", if dark { "dark" } else { "light" });
            rims.push(rim);
            if dark { assert!(rim >= body + 12.0, "{path}: the menu's upper rim ({rim:.1}) is brighter than its body ({body:.1})"); }
            assert!(bottom <= body - 3.0, "{path} dark={dark}: the menu's lower inner shadow ({bottom:.1}) is darker than its body ({body:.1})");
            // outside the menu nothing changes far from it
            assert_eq!(at(&f, 40, 40), at(&wall, 40, 40), "{path}: the rest of the desktop is untouched");
        }
        // BL5595: the same edge on both paths (the GPU used to draw it about 44 luma brighter)
        if rims.len() == 2 {
            assert!((rims[0] - rims[1]).abs() <= 2.0, "dark={dark}: menu rim CPU {:.1} against GPU {:.1} must agree within 2 luma", rims[0], rims[1]);
        }
    }
}
