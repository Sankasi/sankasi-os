//! BL10072 (owner/no-glass-anywhere-solid-sidebars, P0): design review 17 Dec on PC5: "why did the glass theme come back in all
//! windows? it should be the dark/light theme". NO glass anywhere in windows: an app sidebar is solid #262628 (dark) /
//! #F2F2F7 (light) over any wallpaper, whether the app declares it as a vibrancy region (Files, Store, Calendar) or
//! leaves its sidebar columns transparent over the window material (Settings' whole-window frame). Measured on the
//! compositor's real CPU compose path over a bright, saturated wallpaper.
use super::*;
use crate::state::{ClientBufferPixels, OutputConfig, ShellKind, ShellSurfaceId, VibrancyRegion, WindowId};

const W: u32 = 1280;
const H: u32 = 720;
const WIN: Rect = Rect { x: 200, y: 100, width: 800, height: 500 };

/// A bright wallpaper: saturated yellow, magenta and cyan bands with a fine grid, nothing like either sidebar grey.
fn wallpaper() -> Vec<u8> {
    let mut px = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let band = [[255u8, 220, 40], [240, 60, 200], [40, 230, 240]][(x / 160 % 3) as usize];
            let d: u8 = if (x / 4 + y / 4) % 2 == 0 { 0 } else { 15 };
            px.extend_from_slice(&[band[0].saturating_sub(d), band[1].saturating_sub(d), band[2].saturating_sub(d), 255]);
        }
    }
    px
}

/// How an app shows its sidebar to the compositor.
#[derive(Clone, Copy, Debug)]
enum Sidebar {
    /// a declared material-0 vibrancy region `width` px wide, transparent client pixels under it (Files, Store, Calendar)
    Region(u32),
    /// transparent sidebar columns and no region: the window material lies under them (Settings' glass frame)
    Transparent(u32),
}

fn state(dark: bool, reduced: bool, app: &str, side: Sidebar) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL10072".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark" } else { "light" }.into();
    s.display_modes.reduced_motion = true;
    s.display_modes.reduced_transparency = reduced;
    s.cursor_position = (W as f64 - 5.0, H as f64 - 5.0);
    crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl10072-wallpaper".into());
    crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(1), ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper() });
    crate::shell::backdrop_cache::inject_for_test(W, H, std::sync::Arc::new(crate::shell::backdrop_cache::blur_wallpaper_for_test(&wallpaper(), W, H)));
    let wid = WindowId(1);
    crate::windows::add_window(&mut s, wid, app.into(), WIN, format!("org.sankasi.{}", app.to_lowercase()));
    s.motion.active.remove(&wid);
    let ws = s.windows.get_mut(&wid).unwrap();
    ws.chrome = false;
    let sw = match side {
        Sidebar::Region(w) | Sidebar::Transparent(w) => w,
    };
    // the body: the solid window colour; the sidebar columns: alpha 0 (what a glass frame leaves for the material)
    let body = if dark { [0x1E, 0x1E, 0x1E, 255] } else { [0xF5, 0xF5, 0xF5, 255] };
    let mut px = vec![0u8; (WIN.width * WIN.height * 4) as usize];
    for y in 0..WIN.height {
        for x in sw..WIN.width {
            let i = ((y * WIN.width + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&body);
        }
    }
    ws.client_pixels = Some(ClientBufferPixels { width: WIN.width, height: WIN.height, scale: 1, pixels: px });
    if let Sidebar::Region(w) = side {
        s.vibrancy.insert(wid, vec![VibrancyRegion { x: 0, y: 0, width: w, height: WIN.height, material: 0 }]);
    }
    s
}

/// Every pixel of the sidebar in the composed frame, inside the window's corner radius and its 1 px edge hairline (at x + 4).
fn sidebar_pixels(frame: &[u8], width: u32) -> Vec<[u8; 3]> {
    let mut out = Vec::new();
    for y in (WIN.y as u32 + 24)..(WIN.y as u32 + WIN.height - 24) {
        for x in (WIN.x as u32 + 6)..(WIN.x as u32 + width - 4) {
            let i = ((y * W + x) * 4) as usize;
            out.push([frame[i], frame[i + 1], frame[i + 2]]);
        }
    }
    out
}

#[test]
fn bl10072_app_sidebars_are_solid_over_a_bright_wallpaper_in_both_looks() {
    let apps = [
        ("Files", Sidebar::Region(240)),
        ("Store", Sidebar::Region(220)),
        ("Calendar", Sidebar::Region(232)),
        ("Settings", Sidebar::Transparent(240)),
    ];
    for dark in [true, false] {
        let want = if dark { [0x26, 0x26, 0x28] } else { [0xF2, 0xF2, 0xF7] };
        for reduced in [false, true] {
            for (app, side) in apps {
                let s = state(dark, reduced, app, side);
                glass::clear_glass_cache();
                let f = capture_screenshot(&s).unwrap();
                let w = match side {
                    Sidebar::Region(w) | Sidebar::Transparent(w) => w,
                };
                let px = sidebar_pixels(&f, w);
                let off: Vec<&[u8; 3]> = px.iter().filter(|p| **p != want).collect();
                assert!(
                    off.is_empty(),
                    "BL10072: {app} (dark {dark}, reduced {reduced}): {} of {} sidebar pixels are not the solid {want:02X?}, e.g. {:?}",
                    off.len(),
                    px.len(),
                    off.iter().take(3).collect::<Vec<_>>()
                );
            }
        }
    }
}

#[test]
fn bl10072_no_window_surface_frosts_and_the_material_policy_is_solid() {
    assert!(!glass::window_glass());
    assert!(!glass::shows_blur(ShellKind::TopBar, "sankasi-topbar"), "the top bar is the solid black bar, no blur");
    for dark in [true, false] {
        assert_eq!(glass::solid_region(0, dark), if dark { [0x26, 0x26, 0x28] } else { [0xF2, 0xF2, 0xF7] }, "sidebar");
        assert_eq!(glass::solid_region(2, dark), sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Window, dark).body, "a toolbar is the body colour");
        assert_eq!(glass::solid_region(3, dark), sankasi_ui::material::material(sankasi_ui::material::SurfaceKind::Window, dark).body);
        for kind in [sankasi_ui::material::SurfaceKind::Sidebar, sankasi_ui::material::SurfaceKind::Bar, sankasi_ui::material::SurfaceKind::Window] {
            assert!(!sankasi_ui::material::material(kind, dark).is_glass(), "{kind:?}");
        }
    }
    // desktop.json's "clear"/"frosted" no longer apply, and every window takes the opaque material
    assert_eq!(crate::window_acrylic::glass_mode(), "solid");
    assert!(crate::window_acrylic::solid_fallback(&Default::default()));
}
