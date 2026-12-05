//! BL1945: Context menu and dropdown elevation per docs/design/depth-text-glass.md:
//! BL2226: the reach is sized with elevation_geometry(n) (offsets and blurs are the same in the dark and the light look); the
//! alphas come from elevation_layers_for(n, dark) at draw time, so these source checks name the geometry call.
//! context menus and select dropdowns draw e2 with both layers, and nested submenus
//! draw their own shadow without darkening the parent twice. Test: source assertions
//! verify e2 token usage, multiplicative cut-out rendering, and shadow layer structure.

#[test]
fn bl1945_toolbar_menu_uses_e2_elevation() {
    let src = include_str!("../src/shell/toolbar_menu.rs");
    assert!(
        src.contains("elevation_geometry(2)"),
        "toolbar_menu.rs must use elevation_geometry(2) for context menu e2 elevation"
    );
}

#[test]
fn bl1945_elevation_module_is_multiplicative_cut_out() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("multiplicative") && src.contains("cut out"),
        "elevation.rs must document multiplicative cut-out rendering (shadows never glow)"
    );
}

#[test]
fn bl1945_elevation_draw_uses_draw_shadow_with_layers() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("draw_shadow") && src.contains("ShadowStyle"),
        "elevation::draw must delegate to draw_shadow with ShadowStyle layers"
    );
}

#[test]
fn bl1945_e2_token_has_multiple_layers() {
    // e2 tokens from design/tokens.json: 3 layers (y:1/blur:2/a:0.34, y:5/blur:12/a:0.24, y:16/blur:32/a:0.22).
    let tokens = include_str!("../../design/tokens.json");
    // Find the elevation levels section, then locate e2 within it.
    let elev_pos = tokens.find("\"levels\"").expect("elevation levels must exist in tokens");
    let after_levels = &tokens[elev_pos..];
    // e2 is the third level entry; find "2": [ which starts the e2 array.
    let e2_marker = after_levels.find("\"2\": [").or_else(|| after_levels.find("\"2\":[")).expect("e2 level must exist in elevation levels");
    let e2_section = &after_levels[e2_marker..e2_marker + 300];
    let layer_count = e2_section.matches("\"y\"").count();
    assert!(
        layer_count >= 2,
        "e2 elevation must have at least 2 shadow layers (key + ambient), found {}",
        layer_count
    );
}

#[test]
fn bl1945_elevation_layers_function_reads_tokens() {
    let src = include_str!("../src/shell/elevation.rs");
    assert!(
        src.contains("elevation") && src.contains("levels") && src.contains("as_f64"),
        "elevation::layers must read y/blur/alpha from design tokens elevation levels"
    );
}

#[test]
fn bl1945_shadow_reach_computes_from_layers() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("pub fn shadow_reach") && src.contains("ShadowLayers"),
        "shell/mod.rs must expose shadow_reach(layers, scale) for menu padding"
    );
}

#[test]
fn bl1945_toolbar_menu_uses_shadow_reach_for_padding() {
    let src = include_str!("../src/shell/toolbar_menu.rs");
    assert!(
        src.contains("shadow_reach") && src.contains("elevation_geometry(2)"),
        "toolbar_menu must compute padding from e2 shadow_reach for context menus"
    );
}

#[test]
fn bl1945_draw_shadow_accepts_strength_parameter() {
    let src = include_str!("../src/windows/motion.rs");
    assert!(
        src.contains("pub fn draw_shadow") && src.contains("strength"),
        "draw_shadow must accept a strength parameter for per-surface shadow control"
    );
}

#[test]
fn bl1945_fractional_exact_draws_layer_shadows() {
    let src = include_str!("../src/shell/fractional_exact.rs");
    assert!(
        src.contains("draw_shadow") && src.contains("shadow_reach"),
        "fractional_exact.rs must draw shadows for layer surfaces using shadow_reach"
    );
}

#[test]
fn bl1945_elevation_levels_documented_in_shell_mod() {
    let src = include_str!("../src/shell/mod.rs");
    assert!(
        src.contains("e2 menus") || src.contains("e2"),
        "shell/mod.rs must document e2 as the elevation level for menus/popovers/tooltips"
    );
}

#[test]
fn bl1945_bl679_test_verifies_multi_layer_shadows() {
    let src = include_str!("../src/ssd.rs");
    assert!(
        src.contains("BL679") && src.contains("shadow layers"),
        "ssd.rs must have BL679 test verifying windows use ≥2 shadow layers (key+ambient)"
    );
}

#[test]
fn bl1945_system_dialog_uses_e4_elevation() {
    let src = include_str!("../src/shell/system_dialog.rs");
    assert!(
        src.contains("elevation_geometry(4)"),
        "system_dialog.rs must use elevation_geometry(4) confirming elevation API works for all levels"
    );
}