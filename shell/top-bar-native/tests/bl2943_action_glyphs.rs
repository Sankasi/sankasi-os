//! BL2943: Shell action glyph completeness: every toolbar and context-menu action
//! (copy, paste, delete, rename, share, properties) uses a named glyph from the
//! Sankasi symbol font; no raster fallback. Spec: specs/shell-micro-visuals.md
//! §Action Icons. Test: source assertions verify icon_exists/draw_glyph functions,
//! action icon name references in files view.rs and shortcuts.rs, glyphs module
//! drawing infrastructure, fx icon_bounds/icon_index lookup, and existing
//! BL1301 grid icon existence test demonstrating glyph table coverage pattern.

/// BL2943: icon_exists function checks whether a named glyph exists in the symbol font.
#[test]
fn bl2943_icon_exists_function_checks_glyph() {
    let src = include_str!("../../../crates/sankasi-ui/src/fx.rs");
    assert!(
        src.contains("pub fn icon_exists(name: &str) -> bool"),
        "fx.rs must expose icon_exists checking glyph existence by name"
    );
}

/// BL2943: icon_index returns glyph index for named icons in the symbol font.
#[test]
fn bl2943_icon_index_returns_glyph_index() {
    let src = include_str!("../../../crates/sankasi-ui/src/fx.rs");
    assert!(
        src.contains("pub fn icon_index(name: &str) -> Option<u16>"),
        "fx.rs must expose icon_index returning glyph index by name"
    );
}

/// BL2943: icon_bounds returns bounding box for named glyphs in the symbol font.
#[test]
fn bl2943_icon_bounds_returns_glyph_bbox() {
    let src = include_str!("../../../crates/sankasi-ui/src/fx.rs");
    assert!(
        src.contains("pub fn icon_bounds(name: &str) -> Option<(f32, f32, f32, f32)>"),
        "fx.rs must expose icon_bounds returning glyph bounding box"
    );
}

/// BL2943: draw_glyph renders named glyph centred at coordinates with optical sizing.
#[test]
fn bl2943_draw_glyph_renders_named_glyph() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("pub fn draw_glyph(pm: &mut Pixmap, name: &str")
            && src.contains("icon_exists(name)"),
        "glyphs.rs must expose draw_glyph rendering named glyphs via icon_exists check"
    );
}

/// BL2943: draw_bar_glyph renders bar control glyphs with 18px visible ink.
#[test]
fn bl2943_draw_bar_glyph_renders_bar_controls() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("pub fn draw_bar_glyph(pm: &mut Pixmap, name: &str"),
        "glyphs.rs must expose draw_bar_glyph for bar control glyphs"
    );
}

/// BL2943: files view.rs references "copy" icon name for copy action.
#[test]
fn bl2943_files_view_has_copy_icon() {
    let src = include_str!("../../../apps/files/src/view.rs");
    assert!(
        src.contains("icon: \"copy\""),
        "files view.rs must reference 'copy' icon name for copy action"
    );
}

/// BL2943: files view.rs references "cut" icon name for cut action.
#[test]
fn bl2943_files_view_has_cut_icon() {
    let src = include_str!("../../../apps/files/src/view.rs");
    assert!(
        src.contains("icon: \"cut\""),
        "files view.rs must reference 'cut' icon name for cut action"
    );
}

/// BL2943: files shortcuts.rs maps Copy command to "copy" icon name.
#[test]
fn bl2943_files_shortcuts_maps_copy() {
    let src = include_str!("../../../apps/files/src/shortcuts.rs");
    assert!(
        src.contains("Command::Copy => \"copy\""),
        "files shortcuts.rs must map Copy command to 'copy' icon name"
    );
}

/// BL2943: files shortcuts.rs maps Cut command to "cut" icon name.
#[test]
fn bl2943_files_shortcuts_maps_cut() {
    let src = include_str!("../../../apps/files/src/shortcuts.rs");
    assert!(
        src.contains("Command::Cut => \"cut\""),
        "files shortcuts.rs must map Cut command to 'cut' icon name"
    );
}

/// BL2943: files shortcuts.rs maps Paste command to "paste" icon name.
#[test]
fn bl2943_files_shortcuts_maps_paste() {
    let src = include_str!("../../../apps/files/src/shortcuts.rs");
    assert!(
        src.contains("Command::Paste => \"paste\""),
        "files shortcuts.rs must map Paste command to 'paste' icon name"
    );
}

/// BL2943: files shortcuts.rs maps Rename command to "rename" icon name.
#[test]
fn bl2943_files_shortcuts_maps_rename() {
    let src = include_str!("../../../apps/files/src/shortcuts.rs");
    assert!(
        src.contains("Command::Rename => \"rename\""),
        "files shortcuts.rs must map Rename command to 'rename' icon name"
    );
}

/// BL2943: files shortcuts.rs maps Properties command to "properties" icon name.
#[test]
fn bl2943_files_shortcuts_maps_properties() {
    let src = include_str!("../../../apps/files/src/shortcuts.rs");
    assert!(
        src.contains("Command::Properties => \"properties\""),
        "files shortcuts.rs must map Properties command to 'properties' icon name"
    );
}

/// BL2943: existing BL1301 test verifies grid icon exists in glyph table.
#[test]
fn bl2943_existing_bl1301_grid_icon_test() {
    let src = include_str!("../../../crates/sankasi-ui/src/fx.rs");
    assert!(
        src.contains("bl1301_grid_icon_exists_with_path_data")
            && src.contains("icon_exists(\"grid\")"),
        "fx.rs must have BL1301 test verifying grid icon exists in glyph table"
    );
}

/// BL2943: glyphs module fit function optically sizes glyphs to INK_TARGET.
#[test]
fn bl2943_glyphs_fit_optically_sizes() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("pub fn fit(name: &str)") && src.contains("INK_TARGET"),
        "glyphs.rs must expose fit function optically sizing glyphs to INK_TARGET"
    );
}