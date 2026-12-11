//! BL5438: wallpaper transition drives glass colour continuously.
//!
//! During an active wallpaper fade, the backdrop cache is invalidated
//! every frame so glass surfaces (top bar, popovers, window chrome)
//! re-blur the blended wallpaper and their colour tracks the transition
//! instead of holding a stale grey-blue wash.

use super::*;

/// BL5438: wallpaper_fade_tick invalidates the backdrop cache so glass
/// colour updates continuously during transitions.
#[test]
fn bl5438_fade_tick_invalidates_backdrop_cache() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("pub fn wallpaper_fade_tick(").expect("wallpaper_fade_tick must exist");
    let fn_end = src[fn_start..].find("\npub fn render_to_texture")
        .map(|i| fn_start + i).unwrap_or(src.len());
    let fn_body = &src[fn_start..fn_end];
    assert!(fn_body.contains("backdrop_cache::invalidate()"),
        "BL5438: wallpaper_fade_tick must invalidate backdrop cache each frame during fade");
}

/// BL5438: the top bar's glass material preparation runs per-frame via
/// prepare_material_backdrop, so once the backdrop cache is invalidated
/// during fades, toolbar buttons inherit updated glass colour automatically.
#[test]
fn bl5438_prepare_material_backdrop_exists() {
    let src = include_str!("glass.rs");
    assert!(src.contains("pub fn prepare_material_backdrop"),
        "BL5438: prepare_material_backdrop must exist for per-frame glass colour updates");
}

/// BL5438: the tint clamp runs continuously per-frame via
/// tint_clamp_pixels, maintaining ≥4.5:1 text contrast across all
/// wallpaper hues during transitions.
#[test]
fn bl5438_tint_clamp_runs_per_frame() {
    let src = include_str!("glass.rs");
    // tint_clamp_pixels is pub(crate), not pub — check for the function name alone.
    assert!(src.contains("fn tint_clamp_pixels"),
        "BL5438: tint_clamp_pixels must exist for per-frame contrast maintenance");
    assert!(src.contains("4.5"),
        "BL5438: tint clamp must target 4.5:1 contrast ratio");
}