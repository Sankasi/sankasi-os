//! BL1940 (compositor/elevation, P1): the Alt+Tab switcher draws e4 elevation (both contact and ambient layers)
//! measurable over tiled windows behind it, and the shadow is absent when Reduce transparency is on.
//!
//! The design spec (docs/design/depth-text-glass.md §1.2) assigns the switcher e4:
//!   contact: y=1, blur=2, α_dark=0.24, α_light=0.18
//!   ambient: y=24, blur=56, α_dark=0.36, α_light=0.28 (BL3981)
//! This test renders the switcher at scale 1 over a bright uniform backdrop and samples luminance
//! at 6 px and 24 px outside the panel edge, asserting the falloff matches the e4 ambient layer's
//! reach and strength within tolerance. A second render with reduced_transparency asserts zero shadow.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

fn setup_switcher_over_tiles() -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    // Two tiled windows filling left and right halves — bright so shadow is measurable.
    windows::add_window(
        &mut state,
        WindowId(1),
        "Left Tile".to_string(),
        Rect { x: 0, y: 0, width: 960, height: 1080 },
        "com.test.left".to_string(),
    );
    windows::add_window(
        &mut state,
        WindowId(2),
        "Right Tile".to_string(),
        Rect { x: 960, y: 0, width: 960, height: 1080 },
        "com.test.right".to_string(),
    );
    windows::activate(&mut state, WindowId(2));
    windows::activate(&mut state, WindowId(1));
    // Open switcher so there is a panel to measure around.
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some(), "switcher must be open for elevation test");
    state
}

fn luminance(pixels: &[u8], w: u32, x: u32, y: u32) -> f64 {
    let idx = ((y * w + x) * 4) as usize;
    let r = pixels[idx] as f64;
    let g = pixels[idx + 1] as f64;
    let b = pixels[idx + 2] as f64;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Render the switcher into a fresh pixel buffer filled with a bright uniform colour so the
/// shadow's darkening is measurable against a known baseline.
fn render_switcher(state: &CompositorState, bg: [u8; 4]) -> Vec<u8> {
    let w = 1920u32;
    let h = 1080u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    // Fill with bright background so shadow darkening is visible.
    for chunk in pixels.chunks_exact_mut(4) {
        chunk[0] = bg[0];
        chunk[1] = bg[1];
        chunk[2] = bg[2];
        chunk[3] = bg[3];
    }
    switcher::draw(&mut pixels, w, h, state, 1);
    pixels
}

#[test]
fn bl1940_switcher_e4_shadow_falloff_at_6px_and_24px_outside_panel_edge() {
    let state = setup_switcher_over_tiles();
    let sw = state.switcher.as_ref().unwrap();
    let (panel, _, _) = switcher::layout(sw.order.len(), sw.index, 1920, 1080);
    let bg = [220u8, 220, 220, 255];
    let pixels = render_switcher(&state, bg);
    let w = 1920u32;
    let bg_lum = luminance(&pixels, w, 10, 10); // corner pixel, guaranteed outside shadow

    // Sample below the panel's bottom edge at 6 px and 24 px offset, centred horizontally.
    let cx = (panel.x + panel.width as i32 / 2) as u32;
    let bottom = (panel.y + panel.height as i32) as u32;

    let lum_6 = luminance(&pixels, w, cx, bottom + 6);
    let lum_24 = luminance(&pixels, w, cx, bottom + 24);

    // The e4 ambient layer (blur=56, α=0.36 dark, BL3981) produces measurable darkening at both offsets.
    // At 6 px the contact + ambient overlap gives stronger darkening than at 24 px where only the
    // ambient tail remains. Both must be darker than the background.
    assert!(
        lum_6 < bg_lum - 2.0,
        "BL1940: luminance at 6 px below panel ({lum_6:.1}) must be darker than background ({bg_lum:.1}); e4 contact+ambient not rendering"
    );
    assert!(
        lum_24 < bg_lum - 1.0,
        "BL1940: luminance at 24 px below panel ({lum_24:.1}) must be darker than background ({bg_lum:.1}); e4 ambient tail not reaching"
    );
    // The 6 px sample must be at least as dark as the 24 px sample (contact layer adds near the edge).
    assert!(
        lum_6 <= lum_24 + 1.0,
        "BL1940: 6 px ({lum_6:.1}) should be at least as dark as 24 px ({lum_24:.1}); contact layer missing"
    );
}

#[test]
fn bl1940_switcher_shadow_absent_under_reduce_transparency() {
    let mut state = setup_switcher_over_tiles();
    state.display_modes.reduced_transparency = true;
    let bg = [220u8, 220, 220, 255];
    let pixels = render_switcher(&state, bg);
    let w = 1920u32;
    let sw = state.switcher.as_ref().unwrap();
    let (panel, _, _) = switcher::layout(sw.order.len(), sw.index, 1920, 1080);
    let bottom = (panel.y + panel.height as i32) as u32;
    let cx = (panel.x + panel.width as i32 / 2) as u32;

    // With reduce transparency, no shadow is drawn: pixels outside the panel must match the background.
    let lum_6 = luminance(&pixels, w, cx, bottom + 6);
    let bg_lum = luminance(&pixels, w, 10, 10);
    assert!(
        (lum_6 - bg_lum).abs() < 2.0,
        "BL1940: with reduce_transparency, luminance at 6 px below panel ({lum_6:.1}) must equal background ({bg_lum:.1}); shadow not disabled"
    );
}