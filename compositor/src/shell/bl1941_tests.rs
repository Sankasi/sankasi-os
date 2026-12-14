//! BL1941: Launcher search panel elevation (review 2026-11-28-0017 02-launcher-search).
//!
//! The search-results state of the launcher draws the launcher elevation level (e3) with
//! contact and ambient layers over both the wallpaper and a busy window. Headless pixel
//! tests assert shadow darkening at 8 px outside the edge on both backgrounds and that
//! the falloff profile equals the grid state's.
use super::*;
use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect};

fn state() -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: "BL1941".into(),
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

/// Render the launcher search panel over a given background colour.
/// `border_only` = true disables shadows (Reduce transparency mode).
fn frame_search_panel(bg_rgba: [u8; 4], border_only: bool) -> Vec<u8> {
    let mut s = state();
    s.display_modes.reduced_transparency = border_only;
    // Background layer (wallpaper or busy window).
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
    // Launcher search panel — uses the sankasi-launcher namespace which maps to e3.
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

/// Average luminance contrast (background minus sample) at `dy` px below the
/// panel's bottom edge, across the middle 200 columns.
fn contrast_at(f: &[u8], panel: Rect, dy: u32, bg_lum: f64) -> f64 {
    let y = (panel.y + panel.height as i32) as u32 + dy;
    let x0 = (panel.x + panel.width as i32 / 2) as u32 - 100;
    (x0..x0 + 200)
        .map(|x| bg_lum - lum(f, x, y))
        .sum::<f64>()
        / 200.0
}

const PANEL_RECT: Rect = Rect {
    x: 660,
    y: 200,
    width: 600,
    height: 500,
};

/// BL1941: search panel over wallpaper shows e3 shadow darkening at 8 px
/// outside the bottom edge.
#[test]
fn bl1941_search_panel_shadow_over_wallpaper_at_8px() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 0.2126 * 120.0 + 0.7152 * 120.0 + 0.0722 * 120.0; // 120.0
    let full = frame_search_panel(wallpaper, false);
    let border_only = frame_search_panel(wallpaper, true);

    let shadow_8 = contrast_at(&full, PANEL_RECT, 8, bg_lum);
    let border_8 = contrast_at(&border_only, PANEL_RECT, 8, bg_lum);

    // The shadow must add measurable darkening beyond the border-only render.
    assert!(
        shadow_8 > border_8 + 3.0,
        "BL1941: search panel shadow at 8 px over wallpaper must exceed border-only \
         ({shadow_8:.1} vs {border_8:.1})"
    );
    // And must be positive (darker than background).
    assert!(
        shadow_8 > 2.0,
        "BL1941: search panel shadow at 8 px over wallpaper must be visible ({shadow_8:.1})"
    );
}

/// BL1941: search panel over a busy (text-heavy) window shows e3 shadow
/// darkening at 8 px outside the bottom edge.
#[test]
fn bl1941_search_panel_shadow_over_busy_window_at_8px() {
    // A lighter, varied background simulating a text-heavy window.
    let busy_bg = [200, 195, 190, 255];
    let bg_lum = 0.2126 * 200.0 + 0.7152 * 195.0 + 0.0722 * 190.0;
    let full = frame_search_panel(busy_bg, false);
    let border_only = frame_search_panel(busy_bg, true);

    let shadow_8 = contrast_at(&full, PANEL_RECT, 8, bg_lum);
    let border_8 = contrast_at(&border_only, PANEL_RECT, 8, bg_lum);

    assert!(
        shadow_8 > border_8 + 3.0,
        "BL1941: search panel shadow at 8 px over busy window must exceed border-only \
         ({shadow_8:.1} vs {border_8:.1})"
    );
    assert!(
        shadow_8 > 2.0,
        "BL1941: search panel shadow at 8 px over busy window must be visible ({shadow_8:.1})"
    );
}

/// BL1941: the shadow falloff profile of the search panel matches the grid
/// state's e3 profile — monotonically decreasing from 4 px to 48 px.
#[test]
fn bl1941_search_panel_shadow_falloff_matches_grid_e3() {
    let wallpaper = [120, 120, 120, 255];
    let bg_lum = 120.0;
    let full = frame_search_panel(wallpaper, false);

    // Sample contrast at increasing distances from the bottom edge.
    let offsets = [4u32, 8, 12, 16, 24, 32, 48];
    let contrasts: Vec<f64> = offsets
        .iter()
        .map(|&dy| contrast_at(&full, PANEL_RECT, dy, bg_lum))
        .collect();

    // Each successive sample must be ≤ the previous (monotonic falloff).
    for i in 1..contrasts.len() {
        assert!(
            contrasts[i] <= contrasts[i - 1] + 0.5,
            "BL1941: shadow falloff must be monotonic: {} px={:.1} > {} px={:.1}",
            offsets[i],
            contrasts[i],
            offsets[i - 1],
            contrasts[i - 1]
        );
    }

    // Near-field (4 px) must be stronger than far-field (48 px).
    assert!(
        contrasts[0] > contrasts[contrasts.len() - 1] + 1.0,
        "BL1941: near shadow ({:.1} at 4 px) must exceed far shadow ({:.1} at 48 px)",
        contrasts[0],
        contrasts[contrasts.len() - 1]
    );

    // Far-field (48 px) must be much weaker than near-field — the e3 ambient
    // layer has a wide spread so some residual contrast is expected, but it
    // must be well below the near-field value.
    assert!(
        contrasts[contrasts.len() - 1] < contrasts[0] * 0.5,
        "BL1941: far shadow ({:.1} at 48 px) must be less than half of near ({:.1} at 4 px)",
        contrasts[contrasts.len() - 1],
        contrasts[0]
    );
}

/// BL1941: the search panel uses the same e3 elevation layers as the grid-state
/// launcher, confirming consistent elevation across launcher states.
/// BL9373 (newer): the launcher's e3 is the depth-text-glass §1.2 stack
/// (1/2/0.24 + 14/28/0.28 dark), not the dark-elevation addendum's token e3 row.
#[test]
fn bl1941_search_panel_uses_same_e3_as_grid_launcher() {
    let want: &[(f64, f64, f64)] = &[(1.0, 2.0, 0.24), (14.0, 28.0, 0.28)];
    let got = layer_shadow_for(ShellKind::Launcher, "sankasi-launcher", true);
    assert_eq!(
        got,
        Some(want),
        "BL1941/BL9373: launcher search panel must use the §1.2 e3 elevation layers"
    );
}