//! BL5151 (loop37/launcher-frost, P0): the launcher must use the cached heavily-blurred
//! wallpaper-only backdrop, never the live windows behind it. Without this, file names,
//! dates and toolbar controls behind the launcher stay sharp and collide with app labels.
//! Clear glass is for window bodies only; the launcher, Control Centre, popovers and
//! notifications all use the cached wallpaper backdrop with heavy frost.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// BL5151/BL5137 (loop39): all three glass blur sites (two CPU paths in shell/mod.rs,
/// one GPU path in gpu/mod.rs) use uses_wallpaper_backdrop() to decide whether to
/// route through the cached wallpaper-only backdrop. This helper returns true for
/// the launcher (which IS a bar material for blur radius/saturation but must NOT
/// blur the live frame), popovers, menus, notifications, Control Centre, and window
/// chrome — everything except the top bar itself.
#[test]
fn bl5151_all_glass_paths_use_wallpaper_backdrop_helper() {
    let shell_mod = std::fs::read_to_string(repo().join("compositor/src/shell/mod.rs"))
        .expect("compositor/src/shell/mod.rs must exist");
    let gpu_mod = std::fs::read_to_string(repo().join("compositor/src/gpu/mod.rs"))
        .expect("compositor/src/gpu/mod.rs must exist");
    let glass = std::fs::read_to_string(repo().join("compositor/src/shell/glass.rs"))
        .expect("compositor/src/shell/glass.rs must exist");

    // The helper must exist in glass.rs
    assert!(
        glass.contains("pub fn uses_wallpaper_backdrop("),
        "BL5151/BL5137: glass.rs must export uses_wallpaper_backdrop() so all \
         glass blur sites can correctly classify the launcher as needing the \
         cached wallpaper backdrop despite being a bar material.",
    );

    // All three sites must call uses_wallpaper_backdrop
    let cpu_wp_count = shell_mod.matches("uses_wallpaper_backdrop(").count();
    let gpu_wp_count = gpu_mod.matches("uses_wallpaper_backdrop(").count();

    assert!(
        cpu_wp_count >= 2,
        "BL5151/BL5137: BOTH CPU composition paths in shell/mod.rs must call \
         uses_wallpaper_backdrop(). Found {} calls (need >= 2).",
        cpu_wp_count,
    );
    assert!(
        gpu_wp_count >= 1,
        "BL5151/BL5137: the GPU path in gpu/mod.rs must call \
         uses_wallpaper_backdrop(). Found {} calls (need >= 1).",
        gpu_wp_count,
    );

    // The old !is_bar / !bar pattern should no longer gate backdrop_cache access
    let old_pattern_count = shell_mod.matches("if !is_bar {").count()
        + shell_mod.matches("if !bar {").count();
    assert!(
        old_pattern_count == 0,
        "BL5151/BL5137: the old !is_bar/!bar conditional must be replaced by \
         uses_wallpaper_backdrop() in shell/mod.rs. Found {} old-style conditionals. \
         The launcher is a bar material but must NOT blur the live frame.",
        old_pattern_count,
    );
}

/// BL5151: the GPU path in gpu/mod.rs uses uses_wallpaper_backdrop() and
/// backdrop_cache::get() for non-bar glass surfaces including the launcher.
#[test]
fn bl5151_gpu_path_uses_wallpaper_backdrop_for_launcher() {
    let gpu_mod = std::fs::read_to_string(repo().join("compositor/src/gpu/mod.rs"))
        .expect("compositor/src/gpu/mod.rs must exist");

    let has_backdrop_cache = gpu_mod.contains("backdrop_cache::get(pw, ph)");
    let has_wp_helper = gpu_mod.contains("uses_wallpaper_backdrop(");

    assert!(
        has_backdrop_cache && has_wp_helper,
        "BL5151: the GPU glass path in gpu/mod.rs must use uses_wallpaper_backdrop() \
         and backdrop_cache::get(). Found backdrop_cache::get: {}, found \
         uses_wallpaper_backdrop: {}.",
        has_backdrop_cache,
        has_wp_helper,
    );
}

/// BL5151: the launcher material name resolves to "launcher" so it gets the correct
/// blur radius and saturation from the glass material table. Assert the mapping exists.
#[test]
fn bl5151_launcher_material_resolves_correctly() {
    let glass = std::fs::read_to_string(repo().join("compositor/src/shell/glass.rs"))
        .expect("compositor/src/shell/glass.rs must exist");

    // material_of returns Some("launcher") for ShellKind::Launcher + "sankasi-launcher"
    let has_launcher_material = glass.contains(r#""launcher""#)
        && glass.contains("ShellKind::Launcher")
        && glass.contains("sankasi-launcher");

    assert!(
        has_launcher_material,
        "BL5151: glass::material_of must return \"launcher\" for ShellKind::Launcher \
         with namespace \"sankasi-launcher\", so the launcher gets the correct blur \
         radius and material parameters from the glass table.",
    );
}

/// BL5151/BL5137 (loop40): force_frost() exists in glass.rs and is called at all
/// four frost gating sites (one GPU, three CPU) so shell surfaces always get frost
/// even when their client buffer is fully opaque. Without this, has_translucency()
/// returns false for opaque shell clients and the entire blur pass is skipped.
#[test]
fn bl5151_force_frost_gates_all_blur_sites() {
 let glass = std::fs::read_to_string(repo().join("compositor/src/shell/glass.rs"))
 .expect("compositor/src/shell/glass.rs must exist");
 let shell_mod = std::fs::read_to_string(repo().join("compositor/src/shell/mod.rs"))
 .expect("compositor/src/shell/mod.rs must exist");
 let gpu_mod = std::fs::read_to_string(repo().join("compositor/src/gpu/mod.rs"))
 .expect("compositor/src/gpu/mod.rs must exist");

 assert!(
 glass.contains("pub fn force_frost("),
 "BL5151/BL5137: glass.rs must export force_frost() so shell surfaces \
 always get frost regardless of client buffer translucency.",
 );

 let cpu_force_count = shell_mod.matches("force_frost(").count();
 let gpu_force_count = gpu_mod.matches("force_frost(").count();

 assert!(
 cpu_force_count >= 3,
 "BL5151/BL5137: all three CPU frost gates in shell/mod.rs must call \
 force_frost(). Found {} calls (need >= 3).",
 cpu_force_count,
 );
 assert!(
 gpu_force_count >= 1,
 "BL5151/BL5137: the GPU frost gate in gpu/mod.rs must call \
 force_frost(). Found {} calls (need >= 1).",
 gpu_force_count,
 );
}

/// BL5151/BL5137 (loop41): the GPU overlay path's over_frost gate must include
/// force_frost() so shell surfaces with opaque client buffers still get frost.
/// Without this, has_translucency() returns false and the blur pass is skipped
/// entirely on the test machine (NVIDIA GPU path), leaving clear glass instead of frosted.
#[test]
fn bl5151_gpu_overlay_over_frost_uses_force_frost() {
    let gpu_mod = std::fs::read_to_string(repo().join("compositor/src/gpu/mod.rs"))
        .expect("compositor/src/gpu/mod.rs must exist");

    // The over_frost assignment must reference force_frost
    let has_over_frost_force = gpu_mod.contains("over_frost")
        && gpu_mod.contains("force_frost(ss.kind");

    assert!(
        has_over_frost_force,
        "BL5151/BL5137 (loop41): the GPU overlay path's over_frost gate in gpu/mod.rs \
         must call force_frost(ss.kind, &ss.namespace) so opaque shell surfaces still \
         get frost. The shell layer path already has this fix; the overlay path was missed.",
    );
}

/// BL5151/BL5137 (loop41): get_current_tier() is public so the GPU path and tests
/// can read the material tier. Reduced tier must still blur (blur_scale > 0), never
/// drop to clear — only Flat drops blur entirely.
#[test]
fn bl5151_reduced_tier_still_blurs_never_drops_to_clear() {
    let glass = std::fs::read_to_string(repo().join("compositor/src/shell/glass.rs"))
        .expect("compositor/src/shell/glass.rs must exist");
    let tier_mod = std::fs::read_to_string(
        repo().join("compositor/src/shell/material_tier.rs"),
    )
    .expect("compositor/src/shell/material_tier.rs must exist");

    // get_current_tier must be public
    assert!(
        glass.contains("pub fn get_current_tier("),
        "BL5151/BL5137 (loop41): glass.rs must export get_current_tier() so the GPU \
         overlay path and tests can read the current material tier.",
    );

    // Reduced tier must still blur (blurs_backdrop returns true for Reduced)
    assert!(
        tier_mod.contains("Self::Full | Self::Reduced"),
        "BL5151/BL5137 (loop41): MaterialTier::blurs_backdrop() must return true for \
         Reduced tier. Frost must survive Reduced (cheaper blur via blur_scale), \
         never drop to clear. Only Flat should disable blur.",
    );

    // blur_scale for Reduced must be > 0
    assert!(
        tier_mod.contains("Self::Reduced => 0.5") || tier_mod.contains("Reduced => 0.5"),
        "BL5151/BL5137 (loop41): MaterialTier::blur_scale() for Reduced must be > 0 \
         (expected 0.5). A zero scale would disable blur entirely under Reduced tier.",
    );
}

/// BL5151/BL5137 (loop42): capture_screenshot must prefer the GPU-composited
/// frame when available, so screencopy (grim/wlr-screencopy) returns the actual
/// scanout content including vibrancy blur. Without this, grim captures on the test machine
/// (NVIDIA GPU path) show no frost even though compositor.log proves blur runs
/// on the scanout — the CPU re-render path doesn't reproduce the GPU's output.
#[test]
fn bl5151_screencopy_uses_gpu_frame_when_available() {
    let shell_mod = std::fs::read_to_string(repo().join("compositor/src/shell/mod.rs"))
        .expect("compositor/src/shell/mod.rs must exist");
    let gpu_mod = std::fs::read_to_string(repo().join("compositor/src/gpu/mod.rs"))
        .expect("compositor/src/gpu/mod.rs must exist");

    // capture_screenshot must call last_gpu_frame to prefer GPU output
    assert!(
        shell_mod.contains("last_gpu_frame"),
        "BL5151/BL5137 (loop42): capture_screenshot in shell/mod.rs must call \
         gpu::last_gpu_frame() to prefer the GPU-composited frame over CPU \
         re-rendering, so screencopy captures include vibrancy blur.",
    );

    // GPU module must export store_last_gpu_frame and last_gpu_frame
    assert!(
        gpu_mod.contains("pub fn store_last_gpu_frame") && gpu_mod.contains("pub fn last_gpu_frame"),
        "BL5151/BL5137 (loop42): gpu/mod.rs must export store_last_gpu_frame() \
         and last_gpu_frame() so the GPU composition path can store frames and \
         capture_screenshot can read them.",
    );

    // GPU composition must call store_last_gpu_frame after finish_layers
    assert!(
        gpu_mod.contains("store_last_gpu_frame(pw, ph, px)"),
        "BL5151/BL5137 (loop42): the GPU composition path in gpu/mod.rs must call \
         store_last_gpu_frame() after finish_layers on Display targets, so the \
         composited frame (with vibrancy blur) is available for screencopy.",
    );
}

/// BL5151 (loop43): the GPU overlay path must route non-top-bar glass surfaces
/// (launcher, popovers, Control Centre) through the cached wallpaper backdrop,
/// matching the shell layer path. Without this, the overlay path blurs the live
/// framebuffer which shows window content behind the launcher instead of the
/// frosted wallpaper — the coordinator confirmed loop 43 captures show blur in
/// window bodies but the launcher still shows Files names/dates sharp behind it.
#[test]
fn bl5151_gpu_overlay_uses_wallpaper_backdrop_for_non_topbar() {
    let gpu_mod = std::fs::read_to_string(repo().join("compositor/src/gpu/mod.rs"))
        .expect("compositor/src/gpu/mod.rs must exist");

    // The overlay path's blur block must check uses_wallpaper_backdrop
    // and upload the cached backdrop via upload_layer + blur_layer
    let has_wp_check = gpu_mod.contains("OVERLAY_DESKTOP_BACKDROP_LAYER")
        && gpu_mod.contains("uses_wallpaper_backdrop(ss.kind")
        && gpu_mod.contains("upload_layer(&self.ctx.gl, OVERLAY_DESKTOP_BACKDROP_LAYER")
        && gpu_mod.contains("blur_layer(&self.ctx.gl");

    assert!(
        has_wp_check,
        "BL5151 (loop43): the GPU overlay path in gpu/mod.rs must route \
         non-top-bar glass surfaces through the cached wallpaper backdrop \
         via upload_layer + blur_layer, matching the shell layer path. \
         Without this, the launcher blurs the live framebuffer showing \
         window content behind it instead of frosted wallpaper.",
    );
}

/// BL5151: the backdrop cache module exists and exports get() and invalidate(),
/// which the CPU and GPU paths both call for non-bar glass surfaces.
#[test]
fn bl5151_backdrop_cache_module_exports_get_and_invalidate() {
    let cache = std::fs::read_to_string(repo().join("compositor/src/shell/backdrop_cache.rs"))
        .expect("compositor/src/shell/backdrop_cache.rs must exist");

    let has_get = cache.contains("pub fn get(");
    let has_invalidate = cache.contains("pub fn invalidate(");
    let has_desktop_blur_radius = cache.contains("DESKTOP_BLUR_RADIUS");

    assert!(
        has_get && has_invalidate && has_desktop_blur_radius,
        "BL5151: backdrop_cache must export get(), invalidate() and DESKTOP_BLUR_RADIUS. \
         Found get: {}, invalidate: {}, DESKTOP_BLUR_RADIUS: {}.",
        has_get,
        has_invalidate,
        has_desktop_blur_radius,
    );
}