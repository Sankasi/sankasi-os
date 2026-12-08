//! BL4090: Settings pane row leading icons as TILE at 24 px with category hue
//! per colourful-everywhere.md §4. BL3772 migrated the last remaining source-text
//! assertions to the shared icon_tile primitive: the Bluetooth device tiles and
//! the Sound port tiles draw through sankasi_toolkit::icon_tile (24 px slot,
//! radius 6, colours read through theme.icon_hue, never hard-coded), verified by
//! render tests in src/panels/bl3772_tests.rs. These source assertions pin the
//! migration site and the primitive itself.

/// BL4090: the pane draw code documents the TILE migration and uses icon_tile.
#[test]
fn bl4090_pane_rows_draw_through_icon_tile() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("sankasi_toolkit::icon_tile::icon_tile("),
        "pane row leading icons must draw through the shared icon_tile primitive"
    );
    assert!(
        src.contains("BL4090") || src.contains("BL3772") && src.contains("TILE"),
        "panels/mod.rs must document the BL4090/BL3772 TILE migration"
    );
}

/// BL4090: tiles are 24 px with radius 6 at every migrated site (Bluetooth device
/// rows and Sound port rows).
#[test]
fn bl4090_tile_slot_24_radius_6() {
    let src = include_str!("../src/panels/mod.rs");
    let sites = src.matches("IconTile::new(").count();
    assert!(sites >= 2, "Bluetooth and Sound pane sites both construct IconTile");
    assert!(src.contains("IconTile::new(hue, glyph, 24, 6.0)"), "Bluetooth device tile: 24 px slot, radius 6");
    assert!(src.contains("IconTile::new(port_hue, port_glyph, SOUND_COL_ICON_W, 6.0)"), "Sound port tile: 24 px icon column, radius 6");
    assert!(src.contains("pub(crate) const SOUND_COL_ICON_W: i32 = 24;"), "Sound icon column is 24 px");
}

/// BL4090: hue names match the colourful-everywhere palette (teal for audio,
/// slate for input/system, indigo for phone).
#[test]
fn bl4090_hue_names_match_palette() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(src.contains("\"teal\""), "audio devices hue teal");
    assert!(src.contains("\"slate\""), "input devices hue slate");
    assert!(src.contains("\"indigo\""), "phone hue indigo");
}

/// BL4090: the old stepped two-half painting is gone from the pane rows —
/// colours always come through the theme (theme.icon_hue inside icon_tile),
/// never a hand-painted aa_round_rect_a gradient tile.
#[test]
fn bl4090_old_two_half_tile_removed() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        !src.contains("Vertical gradient: top stop lighter, bottom stop darker"),
        "the old hand-painted two-half gradient tile must be gone"
    );
    assert!(
        !src.contains("mid_y = tile_y + slot / 2"),
        "the old mid-height step construction must be gone"
    );
}

/// BL4090: the render acceptance (tile bands vs theme.icon_hue, white glyph,
/// no step at mid-height, both themes) lives in the BL3772 render tests.
#[test]
fn bl4090_render_acceptance_is_wired() {
    let tests = include_str!("../src/panels/bl3772_tests.rs");
    assert!(
        tests.contains("bl3772_bluetooth_device_row_tiles_are_icon_tiles_both_themes")
            && tests.contains("bl3772_sound_device_row_tiles_are_icon_tiles_both_themes"),
        "the BL3772 render tests must cover the Bluetooth and Sound tile sites"
    );
}

/// BL4090: colourful-everywhere spec exists and documents TILE treatment for Settings pane rows.
#[test]
fn bl4090_spec_documents_settings_pane_tile() {
    let spec = include_str!("../../../docs/design/icons/colourful-everywhere.md");
    assert!(
        spec.contains("Settings pane row leading icons") && spec.contains("TILE") && spec.contains("24"),
        "colourful-everywhere.md must document TILE at 24 px for Settings pane row leading icons"
    );
}
