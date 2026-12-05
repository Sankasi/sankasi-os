//! BL1687: popover, launcher, notification and top bar elevation (review 2026-11-27-2025 screens 03 to 04).
//!
//! look-and-feel section 8: popovers and menus draw e2 (1/2/0.34, 5/12/0.24, 16/32/0.22), the launcher, the notifications and the top
//! bar draw e3, so the shadow separates the surface from the wallpaper more strongly than its 1 px border does. Measured on real
//! frames of the live path: the full render against the border-only render (Reduce transparency: a solid surface, no shadow), the
//! luminance falloff outside the edge.
use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1687".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.cursor_position = (-100.0, -100.0);
    s
}

fn surface(s: &mut CompositorState, id: u64, kind: ShellKind, namespace: &str, z: u32, r: Rect, rgba: [u8; 4]) {
    crate::layer_shell::register_layer_surface(s, ShellSurfaceId(id), kind, r, z, 0, None, namespace.to_string());
    let mut pixels = Vec::new();
    for _ in 0..r.width * r.height {
        pixels.extend_from_slice(&rgba);
    }
    crate::layer_shell::set_layer_buffer(s, ShellSurfaceId(id), ClientBufferPixels { width: r.width, height: r.height, scale: 1, pixels });
}

fn lum(f: &[u8], x: u32, y: u32) -> f64 {
    let i = ((y * 1920 + x) * 4) as usize;
    0.2126 * f[i] as f64 + 0.7152 * f[i + 1] as f64 + 0.0722 * f[i + 2] as f64
}

/// A frame with the surface of `kind` / `namespace` over a wallpaper-grey desktop; `border_only` = Reduce transparency (a solid
/// surface and no shadow).
fn frame(kind: ShellKind, namespace: &str, rect: Rect, border_only: bool) -> Vec<u8> {
    let mut s = state();
    s.display_modes.reduced_transparency = border_only;
    surface(&mut s, 1, ShellKind::DesktopSurface, "", 5, Rect { x: 0, y: 0, width: 1920, height: 1080 }, [120, 120, 120, 255]);
    surface(&mut s, 2, kind, namespace, 50, rect, [30, 36, 46, 255]);
    capture_screenshot(&s).unwrap()
}

/// How much darker than the desktop the frame is `dy` px below the surface's bottom edge, averaged over its middle 120 columns.
fn contrast(f: &[u8], rect: Rect, dy: u32) -> f64 {
    let y = (rect.y + rect.height as i32) as u32 + dy;
    let x0 = (rect.x + rect.width as i32 / 2) as u32 - 60;
    (x0..x0 + 120).map(|x| 120.0 - lum(f, x, y)).sum::<f64>() / 120.0
}

const SURFACES: [(&str, ShellKind, &str, u32); 4] = [
    ("popover (e2)", ShellKind::Launcher, "sankasi-hub-menu", 2),
    ("launcher (e3)", ShellKind::Launcher, "sankasi-launcher", 3),
    ("notifications (e3)", ShellKind::ControlCentre, "sankasi-notifications", 3),
    ("top bar (e3)", ShellKind::TopBar, "sankasi-top-bar", 3),
];

#[test]
fn bl1687_each_surface_type_draws_its_elevation_level() {
    for (name, kind, ns, level) in SURFACES {
        let want = crate::shell::elevation_layers_for(level, true);
        assert_eq!(layer_shadow_for(kind, ns, true), Some(want), "{name}: its elevation layers");
    }
}

#[test]
fn bl1687_the_shadow_adds_more_edge_contrast_at_6px_than_the_border_stroke_alone() {
    for (name, kind, ns, level) in SURFACES {
        let rect = if kind == ShellKind::TopBar { Rect { x: 0, y: 0, width: 1920, height: 28 } } else { Rect { x: 700, y: 300, width: 400, height: 300 } };
        let full = frame(kind, ns, rect, false);
        let border_only = frame(kind, ns, rect, true);
        let (shadow6, border6) = (contrast(&full, rect, 6), contrast(&border_only, rect, 6));
        let (shadow30, far) = (contrast(&full, rect, 30), contrast(&full, rect, 300));
        println!("BL1687 {name}: edge contrast at 6 px {shadow6:.1} levels (border only {border6:.1}), at 30 px {shadow30:.1}, far {far:.1}");
        // e2 is gentler than e3 but both separate the surface from the wallpaper: a clear step, not the border's invisible one
        assert!(shadow6 > border6 + 5.0, "{name}: the shadow adds at least 5 levels of contrast 6 px out: {shadow6:.1} vs border only {border6:.1}");
        assert!(shadow6 > shadow30 + 1.0, "{name}: and it falls off with distance ({shadow6:.1} -> {shadow30:.1})");
        assert!(far.abs() <= 1.0, "{name}: no halo far away ({far:.1})");
        let _ = level;
    }
}

#[test]
fn bl1687_e3_surfaces_cast_a_stronger_shadow_than_e2_popovers() {
    let rect = Rect { x: 700, y: 300, width: 400, height: 300 };
    let pop = frame(ShellKind::Launcher, "sankasi-hub-menu", rect, false);
    let launcher = frame(ShellKind::Launcher, "sankasi-launcher", rect, false);
    let (e2, e3) = (contrast(&pop, rect, 24), contrast(&launcher, rect, 24));
    assert!(e3 > e2, "the launcher (e3) casts more at 24 px than a popover (e2): {e3:.1} vs {e2:.1}");
}
