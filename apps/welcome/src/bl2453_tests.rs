//! BL2453: Welcome theme step applies the chosen light/dark preference live
//! to the welcome window itself within one frame. The preview swatch uses
//! depth-text-glass-rev1.md §1.1 tint α 0.68 dark / 0.52 light.
//!
//! Test: render capture toggling dark→light asserts the window background
//! luminance crosses the midpoint threshold between the two frames.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Mean luminance of all pixels in the renderer (0–255 scale).
/// Pixels are 0x00RRGGBB u32, row-major.
fn mean_luma(buf: &Renderer) -> f64 {
    let px = buf.pixels();
    if px.is_empty() {
        return 0.0;
    }
    let sum: u64 = px
        .iter()
        .map(|&p| {
            // 0x00RRGGBB layout: extract R, G, B from bits 16-23, 8-15, 0-7.
            let r = ((p >> 16) & 0xFF) as u64;
            let g = ((p >> 8) & 0xFF) as u64;
            let b = (p & 0xFF) as u64;
            // ITU-R BT.709 luminance: Y = 0.2126*R + 0.7152*G + 0.0722*B (0–255).
            (2126 * r + 7152 * g + 722 * b) / 10000
        })
        .sum();
    sum as f64 / px.len() as f64
}

/// BL2453: toggling from dark to light on the Appearance step changes the
/// window background luminance across the midpoint (128) within one frame.
#[test]
fn bl2453_theme_toggle_crosses_luminance_midpoint_in_one_frame() {
    let mut state = WelcomeState::new();
    state.animate = false;
    state.step = WelcomeStep::Appearance;
    // Mark appearance as touched so effective_theme applies the selection.
    state.appearance_touched = true;

    // Render in dark mode.
    state.theme_dark = true;
    let dark_theme = state.effective_theme(&Theme::dark());
    let mut dark_buf = Renderer::new(1024, 768);
    state.draw(&mut dark_buf, &dark_theme, &mut FontCache::new(13.0));
    let dark_luma = mean_luma(&dark_buf);

    // Toggle to light mode and render the next frame.
    state.theme_dark = false;
    let light_theme = state.effective_theme(&Theme::light());
    let mut light_buf = Renderer::new(1024, 768);
    state.draw(&mut light_buf, &light_theme, &mut FontCache::new(13.0));
    let light_luma = mean_luma(&light_buf);

    // Dark mode must be below the midpoint; light mode above it.
    assert!(
        dark_luma < 128.0,
        "BL2453: dark mode luminance {dark_luma:.1} must be below midpoint 128"
    );
    assert!(
        light_luma > 128.0,
        "BL2453: light mode luminance {light_luma:.1} must be above midpoint 128"
    );

    // The luminance delta must be substantial (not just noise).
    let delta = (light_luma - dark_luma).abs();
    assert!(
        delta > 40.0,
        "BL2453: luminance delta {delta:.1} must exceed 40 to prove the theme actually changed"
    );
}

/// BL2453: the effective_theme returns dark tokens when theme_dark is true
/// and light tokens when false, confirming live application within one frame.
#[test]
fn bl2453_effective_theme_matches_selected_mode() {
    let mut state = WelcomeState::new();
    // Mark appearance as touched so effective_theme applies the selection.
    state.appearance_touched = true;
    let base = Theme::dark();

    state.theme_dark = true;
    let dark = state.effective_theme(&base);
    assert!(
        dark.dark,
        "BL2453: effective_theme must be dark when theme_dark is true"
    );

    state.theme_dark = false;
    let light = state.effective_theme(&base);
    assert!(
        !light.dark,
        "BL2453: effective_theme must be light when theme_dark is false"
    );
}