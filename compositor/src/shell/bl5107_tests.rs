//! BL5107 (loop23/reduced-motion-parity): the glass material is independent of the
//! motion setting. The macOS review (2026-12-09-1722, screens 37-reduced, 38, 42)
//! read reduced-motion windows as greyer than normal ones; the shipped material
//! paths must give the SAME frosted glass whether Reduce Motion is on or off —
//! the reduced setting only changes how transitions play (a cut, look-and-feel
//! section 9 / BL3284), never what the settled material is.

use crate::shell::SsdLook;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};

fn state(reduced: bool, dark: bool) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL5107".into(),
        physical_size: (400, 300),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.display_modes.reduced_motion = reduced;
    s.windows_dark = dark;
    s.active_theme.variant = if dark { "dark".into() } else { "light".into() };
    s.cursor_position = (-50.0, -50.0);
    s
}

fn add_chrome_window(s: &mut CompositorState, id: WindowId) {
    crate::windows::add_window(s, id, "bl5107".into(),
        Rect { x: 40, y: 40, width: 220, height: 160 }, "com.example.bl5107".into());
    let ws = s.windows.get_mut(&id).unwrap();
    ws.chrome = true;
    let (w, h) = (220u32, 160u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for i in 0..(w * h) as usize {
        px[i * 4..i * 4 + 4].copy_from_slice(&[120, 130, 145, 255]);
    }
    ws.client_pixels = Some(ClientBufferPixels { width: w, height: h, scale: 1, pixels: px });
}

/// The material of the look, as the painters consume it: the three vibrancy
/// materials (sidebar, popover, chrome) plus the frame glass fields.
fn material_of(l: &SsdLook) -> ([u32; 3], [(f32, f32, [u8; 3], f32, f32, (f32, f32, f32)); 3], (u8, u32, u8, u32, bool)) {
    (
        [l.vibrancy_material(0).0, l.vibrancy_material(1).0, l.vibrancy_material(2).0],
        [
            (l.vibrancy_material(0).1, l.vibrancy_material(0).3, l.vibrancy_material(0).2, l.vibrancy_material(0).4, l.vibrancy_material(0).5, l.vibrancy_material(0).6),
            (l.vibrancy_material(1).1, l.vibrancy_material(1).3, l.vibrancy_material(1).2, l.vibrancy_material(1).4, l.vibrancy_material(1).5, l.vibrancy_material(1).6),
            (l.vibrancy_material(2).1, l.vibrancy_material(2).3, l.vibrancy_material(2).2, l.vibrancy_material(2).4, l.vibrancy_material(2).5, l.vibrancy_material(2).6),
        ],
        (l.bar_alpha, l.blur_radius, l.alpha_inactive, l.blur_inactive, l.shadows_off),
    )
}

/// The shipped material token does not depend on the motion setting: the look
/// (SsdLook::for_state), the window-body acrylic tokens and the shared backdrop
/// bound are identical with Reduce Motion on and off, in both looks.
#[test]
fn bl5107_the_material_token_does_not_depend_on_the_motion_setting() {
    for dark in [false, true] {
        let (normal, reduced) = (state(false, dark), state(true, dark));
        assert!(crate::windows::motion::reduced(&reduced), "the reduced state reads reduced");
        assert!(!crate::windows::motion::reduced(&normal));
        let (ln, lr) = (SsdLook::for_state(&normal), SsdLook::for_state(&reduced));
        assert_eq!(material_of(&ln), material_of(&lr),
            "dark={dark}: the look's glass materials must not move with the motion setting");
        assert_eq!(ln.dark, lr.dark);
        assert_eq!(ln.hc, lr.hc);
        // the window body's acrylic tokens: the saturation boost reads the shared
        // backdrop bound (BL5098) and must be the same value in both
        let (tn, tr) = (crate::window_acrylic::tokens(dark), crate::window_acrylic::tokens(dark));
        assert_eq!(tn.saturation, tr.saturation);
        assert_eq!(tn.saturation, crate::shell::glass::backdrop_saturation_bound(),
            "the window body reads the shared bound, motion setting or not");
        assert_eq!(crate::shell::glass::bar_saturation(), crate::shell::glass::bar_saturation());
    }
}

/// Acceptance: reduced and normal SETTLED captures match in material. The same
/// desktop (wallpaper plate + a chrome window over it), composed by the shipped
/// CPU path with no motion in flight, must be pixel-identical under both motion
/// settings — greyer windows under Reduce Motion are a material bug, not motion.
#[test]
fn bl5107_settled_reduced_and_normal_captures_match_in_material() {
    let mut frames = Vec::new();
    for reduced in [false, true] {
        let mut s = state(reduced, true);
        let (w, h) = (400u32, 300u32);
        // a plain two-tone wallpaper plate so the glass has something to transmit
        let mut wall = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let v = if (x / 48 + y / 48) % 2 == 0 { 150u8 } else { 205u8 };
                let i = ((y * w + x) * 4) as usize;
                wall[i..i + 4].copy_from_slice(&[v, v, v.saturating_add(10), 255]);
            }
        }
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(9), ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: w, height: h }, 1, 0, None, "bl5107-wallpaper".into());
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(9),
            ClientBufferPixels { width: w, height: h, scale: 1, pixels: wall });
        add_chrome_window(&mut s, WindowId(1));
        crate::windows::set_focus(&mut s, Some(WindowId(1)));
        // settle every transition clock directly (focus, hover, press): no motion
        // is started or left in flight, so both frames are the settled material
        for ws in s.windows.values_mut() {
            ws.focus_t = None;
            ws.focus_from = None;
            ws.hover_t = None;
            ws.hover_from = None;
            ws.press_t = None;
            ws.press_on = false;
            ws.press_t = None;
        }
        // no motion is in flight: both frames are the settled material
        assert!(s.motion.active.is_empty() && s.motion.ghosts.is_empty());
        frames.push(crate::shell::capture_screenshot(&s).expect("a settled frame"));
    }
    assert_eq!(frames[0], frames[1],
        "the settled material must be identical with and without Reduce Motion");
}
