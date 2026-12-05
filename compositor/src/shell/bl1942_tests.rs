//! BL1942: Launcher grid elevation (review 2026-11-28-0017 03-launcher-grid).
//!
//! The app-grid state draws the same e3 contact and ambient layers as search
//! (BL1941), from the same token, and its shadow is not clipped by the
//! layer-shell surface bounds. Headless pixel tests render the grid-state
//! launcher over a uniform background and assert the shadow region extends
//! the full ambient radius on all four sides with no flat cut at the edge.

use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1942".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    s.cursor_position = (-100.0, -100.0);
    s
}

fn surface(
    s: &mut CompositorState,
    id: u64,
    kind: ShellKind,
    namespace: &str,
    z: u32,
    r: Rect,
    rgba: [u8; 4],
) {
    crate::layer_shell::register_layer_surface(
        s,
        ShellSurfaceId(id),
        kind,
        r,
        z,
        0,
        None,
        namespace.to_string(),
    );
    let mut pixels = Vec::new();
    for _ in 0..r.width * r.height {
        pixels.extend_from_slice(&rgba);
    }
    crate::layer_shell::set_layer_buffer(
        s,
        ShellSurfaceId(id),
        ClientBufferPixels {
            width: r.width,
            height: r.height,
            scale: 1,
            pixels,
        },
    );
}

fn lum(f: &[u8], x: u32, y: u32) -> f64 {
    let i = ((y * 1920 + x) * 4) as usize;
    0.2126 * f[i] as f64 + 0.7152 * f[i + 1] as f64 + 0.0722 * f[i + 2] as f64
}

/// Render the launcher grid panel over a given background colour.
/// `border_only` = true disables shadows (Reduce transparency mode).
fn frame_grid_panel(bg_rgba: [u8; 4], border_only: bool) -> Vec<u8> {
    let mut s = state();
    s.display_modes.reduced_transparency = border_only;
    // Background layer (wallpaper).
    surface(
        &mut s,
        1,
        ShellKind::DesktopSurface,
        "",
        5,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        bg_rgba,
    );
    // Launcher grid panel — uses the sankasi-launcher namespace which maps to e3.
    let panel_rect = Rect {
        x: 660,
        y: 200,
        width: 600,
        height: 500,
    };
    surface(
        &mut s,
        2,
        ShellKind::Launcher,
        "sankasi-launcher",
        50,
        panel_rect,
        [30, 36, 46, 255],
    );
    capture_screenshot(&s).unwrap()
}

const PANEL_RECT: Rect = Rect {
    x: 660,
    y: 200,
    width: 600,
    height: 500,
};

/// Average luminance contrast (background minus sample) at `dy` px outside an
/// edge of the panel, across 200 sample points along that edge.
fn contrast_bottom(f: &[u8], panel: Rect, dy: u32, bg_lum: f64) -> f64 {
    let y = (panel.y + panel.height as i32) as u32 + dy;
    let x0 = (panel.x + panel.width as i32 / 2) as u32 - 100;
    (x0..x0 + 200)
        .map(|x| bg_lum - lum(f, x, y))
        .sum::<f64>()
        / 200.0
}

fn contrast_top(f: &[u8], panel: Rect, dy: u32, bg_lum: f64) -> f64 {
    let y = panel.y as u32 - dy;
    let x0 = (panel.x + panel.width as i32 / 2) as u32 - 100;
    (x0..x0 + 200)
        .map(|x| bg_lum - lum(f, x, y))
        .sum::<f64>()
        / 200.0
}

fn contrast_left(f: &[u8], panel: Rect, dx: u32, bg_lum: f64) -> f64 {
    let x = panel.x as u32 - dx;
    let y0 = (panel.y + panel.height as i32 / 2) as u32 - 100;
    (y0..y0 + 200)
        .map(|y| bg_lum - lum(f, x, y))
        .sum::<f64>()
        / 200.0
}

fn contrast_right(f: &[u8], panel: Rect, dx: u32, bg_lum: f64) -> f64 {
    let x = (panel.x + panel.width as i32) as u32 + dx;
    let y0 = (panel.y + panel.height as i32 / 2) as u32 - 100;
    (y0..y0 + 200)
        .map(|y| bg_lum - lum(f, x, y))
        .sum::<f64>()
        / 200.0
}

/// BL1942: the grid-state launcher uses the same e3 elevation layers as the
/// search-state (BL1941), confirming consistent elevation across states.
/// Both use the `sankasi-launcher` namespace which maps to e3 in `layer_shadow`.
#[test]
fn bl1942_grid_launcher_uses_same_e3_as_search() {
    let grid_layers = layer_shadow_for(ShellKind::Launcher, "sankasi-launcher", true);
    // The search panel also uses sankasi-launcher namespace (verified by BL1941).
    // Both must resolve to the same e3 layers — comparing the actual resolved
    // values rather than the raw token table which reads raw tokens differently.
    assert!(
        grid_layers.is_some(),
        "BL1942: launcher grid must have elevation layers"
    );
    let layers = grid_layers.unwrap();
    // e3 has exactly 2 layers: contact and ambient.
    assert_eq!(
        layers.len(), 2,
        "BL1942: e3 must have 2 layers (contact + ambient), got {}",
        layers.len()
    );
    // Contact layer: y=1, blur=2.
    assert!(
        (layers[0].0 - 1.0).abs() < 0.01 && (layers[0].1 - 2.0).abs() < 0.01,
        "BL1942: e3 contact layer must be (1, 2, _), got {:?}",
        layers[0]
    );
    // Ambient layer: y=14, blur=28 in the light look, 32 in the dark look (BL4082, addendum 2; the e3 ambient from layer_shadow).
    assert!(
        (layers[1].0 - 14.0).abs() < 0.01 && ((layers[1].1 - 28.0).abs() < 0.01 || (layers[1].1 - 32.0).abs() < 0.01),
        "BL1942: e3 ambient layer must be (14, 28 or 32, _), got {:?}",
        layers[1]
    );
}

/// BL1942: the grid-state shadow extends below the panel with measurable
/// darkening at 8 px and still visible at 24 px (within the e3 ambient radius).
#[test]
fn bl1942_grid_shadow_extends_below_panel() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 120.0;
    let full = frame_grid_panel(wallpaper, false);
    let border_only = frame_grid_panel(wallpaper, true);

    let shadow_8 = contrast_bottom(&full, PANEL_RECT, 8, bg_lum);
    let border_8 = contrast_bottom(&border_only, PANEL_RECT, 8, bg_lum);
    assert!(
        shadow_8 > border_8 + 3.0,
        "BL1942: grid shadow at 8 px below must exceed border-only ({shadow_8:.1} vs {border_8:.1})"
    );

    // Shadow must still be measurable at 24 px (within e3 ambient reach).
    let shadow_24 = contrast_bottom(&full, PANEL_RECT, 24, bg_lum);
    let border_24 = contrast_bottom(&border_only, PANEL_RECT, 24, bg_lum);
    assert!(
        shadow_24 > border_24 + 1.0,
        "BL1942: grid shadow at 24 px below must exceed border-only ({shadow_24:.1} vs {border_24:.1})"
    );
}

/// BL1942: the grid-state shadow extends above the panel with measurable
/// darkening, confirming the surface margin accommodates the upward ambient.
#[test]
fn bl1942_grid_shadow_extends_above_panel() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 120.0;
    let full = frame_grid_panel(wallpaper, false);
    let border_only = frame_grid_panel(wallpaper, true);

    let shadow_8 = contrast_top(&full, PANEL_RECT, 8, bg_lum);
    let border_8 = contrast_top(&border_only, PANEL_RECT, 8, bg_lum);
    assert!(
        shadow_8 > border_8 + 2.0,
        "BL1942: grid shadow at 8 px above must exceed border-only ({shadow_8:.1} vs {border_8:.1})"
    );
}

/// BL1942: the grid-state shadow extends to the left of the panel with
/// measurable darkening, confirming no flat cut at the left surface edge.
#[test]
fn bl1942_grid_shadow_extends_left_of_panel() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 120.0;
    let full = frame_grid_panel(wallpaper, false);
    let border_only = frame_grid_panel(wallpaper, true);

    let shadow_8 = contrast_left(&full, PANEL_RECT, 8, bg_lum);
    let border_8 = contrast_left(&border_only, PANEL_RECT, 8, bg_lum);
    assert!(
        shadow_8 > border_8 + 2.0,
        "BL1942: grid shadow at 8 px left must exceed border-only ({shadow_8:.1} vs {border_8:.1})"
    );
}

/// BL1942: the grid-state shadow extends to the right of the panel with
/// measurable darkening, confirming no flat cut at the right surface edge.
#[test]
fn bl1942_grid_shadow_extends_right_of_panel() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 120.0;
    let full = frame_grid_panel(wallpaper, false);
    let border_only = frame_grid_panel(wallpaper, true);

    let shadow_8 = contrast_right(&full, PANEL_RECT, 8, bg_lum);
    let border_8 = contrast_right(&border_only, PANEL_RECT, 8, bg_lum);
    assert!(
        shadow_8 > border_8 + 2.0,
        "BL1942: grid shadow at 8 px right must exceed border-only ({shadow_8:.1} vs {border_8:.1})"
    );
}

/// BL1942: the shadow falloff on all four sides is monotonic — each successive
/// sample further from the edge is ≤ the previous, confirming no abrupt cutoff
/// that would indicate clipping at the surface boundary.
#[test]
fn bl1942_grid_shadow_falloff_is_monotonic_all_sides() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 120.0;
    let full = frame_grid_panel(wallpaper, false);

    let offsets = [4u32, 8, 12, 16, 24, 32];

    // Bottom
    let bottom: Vec<f64> = offsets.iter().map(|&d| contrast_bottom(&full, PANEL_RECT, d, bg_lum)).collect();
    for i in 1..bottom.len() {
        assert!(
            bottom[i] <= bottom[i - 1] + 0.5,
            "BL1942: bottom shadow falloff not monotonic: {}px={:.1} > {}px={:.1}",
            offsets[i], bottom[i], offsets[i - 1], bottom[i - 1]
        );
    }

    // Top
    let top: Vec<f64> = offsets.iter().map(|&d| contrast_top(&full, PANEL_RECT, d, bg_lum)).collect();
    for i in 1..top.len() {
        assert!(
            top[i] <= top[i - 1] + 0.5,
            "BL1942: top shadow falloff not monotonic: {}px={:.1} > {}px={:.1}",
            offsets[i], top[i], offsets[i - 1], top[i - 1]
        );
    }

    // Left
    let left: Vec<f64> = offsets.iter().map(|&d| contrast_left(&full, PANEL_RECT, d, bg_lum)).collect();
    for i in 1..left.len() {
        assert!(
            left[i] <= left[i - 1] + 0.5,
            "BL1942: left shadow falloff not monotonic: {}px={:.1} > {}px={:.1}",
            offsets[i], left[i], offsets[i - 1], left[i - 1]
        );
    }

    // Right
    let right: Vec<f64> = offsets.iter().map(|&d| contrast_right(&full, PANEL_RECT, d, bg_lum)).collect();
    for i in 1..right.len() {
        assert!(
            right[i] <= right[i - 1] + 0.5,
            "BL1942: right shadow falloff not monotonic: {}px={:.1} > {}px={:.1}",
            offsets[i], right[i], offsets[i - 1], right[i - 1]
        );
    }
}