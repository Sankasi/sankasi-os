//! BL4092: empty-state illustrations use the colourful TILE treatment at 48 px with
//! content-type hue instead of monochrome glyphs.

/// BL4092: draw_empty_place calls icon_tile at 48 px with a hue parameter.
#[test]
fn bl4092_draw_empty_place_uses_icon_tile_with_hue() {
    let src = include_str!("ui/browse.rs");
    let idx = src.find("BL4092: empty-state illustrations now use the colourful TILE")
        .expect("BL4092 comment must exist in browse.rs");
    let func_end = (idx + 1500).min(src.len());
    let context = &src[idx..func_end];
    assert!(
        context.contains("sankasi_toolkit::icon_tile::icon_tile"),
        "BL4092: draw_empty_place must call sankasi_toolkit::icon_tile::icon_tile primitive"
    );
    assert!(
        context.contains("TILE_SLOT: i32 = 48"),
        "BL4092: tile slot must be 48 px per spec §2"
    );
    assert!(
        context.contains("hue: &str"),
        "BL4092: draw_empty_place must accept a hue parameter"
    );
}

/// BL4092: each empty-state call site passes a content-type hue from the shared palette.
#[test]
fn bl4092_call_sites_pass_content_type_hues() {
    let src = include_str!("ui.rs");
    assert!(src.contains("\"image\", \"rose\""), "Library/Albums image uses rose hue");
    assert!(src.contains("\"folder\", \"emerald\""), "Albums folder uses emerald hue");
    assert!(src.contains("\"heart\", \"magenta\""), "Favourites heart uses magenta hue");
    assert!(src.contains("\"delete\", \"slate\""), "Deleted uses slate hue");
    assert!(src.contains("\"arrow_import\", \"sky\""), "Imports uses sky hue");
}