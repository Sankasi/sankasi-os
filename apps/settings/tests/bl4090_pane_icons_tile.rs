//! BL4090: Settings pane row leading icons migrated to TILE at 24 px with
//! category hue per colourful-everywhere.md §4. Source assertions verifying
//! the shared icon_tile API is used (colours read through theme.icon_hue,
//! never hard-coded) and the tile slot is 24 px with radius 6.

/// BL4090: panels/mod.rs has BL4090 comment documenting TILE migration.
#[test]
fn bl4090_comment_present() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL4090") && src.contains("TILE"),
        "panels/mod.rs must have BL4090 comment about TILE migration"
    );
}

/// BL4090: device-type icon uses theme.icon_hue() — colours read through API, not hard-coded.
#[test]
fn bl4090_uses_icon_hue_api() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("theme.icon_hue(hue)"),
        "BL4090: device icon must read colours through theme.icon_hue(), never hard-code"
    );
}

/// BL4090: tile slot is 24 px per colourful-everywhere.md §2 surface inventory.
#[test]
fn bl4090_tile_slot_is_24() {
    let src = include_str!("../src/panels/mod.rs");
    // Find the BL4090 block and verify slot = 24
    let bl4090_pos = src.find("BL4090").unwrap_or(0);
    let block = &src[bl4090_pos..bl4090_pos.min(src.len()).saturating_add(800)];
    assert!(
        block.contains("24i32") || block.contains("24,"),
        "BL4090: tile slot must be 24 px per spec"
    );
}

/// BL4090: tile radius is 6.0 (sm radius role per colourful-everywhere.md §2).
#[test]
fn bl4090_tile_radius_is_6() {
    let src = include_str!("../src/panels/mod.rs");
    let bl4090_pos = src.find("BL4090").unwrap_or(0);
    let block = &src[bl4090_pos..bl4090_pos.min(src.len()).saturating_add(800)];
    assert!(
        block.contains("6.0"),
        "BL4090: tile radius must be 6.0 (sm radius role)"
    );
}

/// BL4090: hue names match colourful-everywhere palette (teal for audio, slate for input).
#[test]
fn bl4090_hue_names_match_palette() {
    let src = include_str!("../src/panels/mod.rs");
    let bl4090_pos = src.find("BL4090").unwrap_or(0);
    let block = &src[bl4090_pos..bl4090_pos.min(src.len()).saturating_add(800)];
    assert!(
        block.contains("\"teal\"") && block.contains("\"slate\""),
        "BL4090: hue names must match colourful-everywhere palette (teal for audio, slate for input)"
    );
}

/// BL4090: old fill_rect placeholder is removed from device icon site.
#[test]
fn bl4090_old_fill_rect_removed() {
    let src = include_str!("../src/panels/mod.rs");
    let bl4090_pos = src.find("BL4090").unwrap_or(0);
    let block = &src[bl4090_pos..bl4090_pos.min(src.len()).saturating_add(800)];
    assert!(
        !block.contains("fill_rect(x + 12, row_y + 12, 20, 20"),
        "BL4090: old 20x20 fill_rect placeholder must be removed"
    );
}

/// BL4090: gradient paint uses aa_round_rect_a for top and bottom halves.
#[test]
fn bl4090_gradient_uses_aa_round_rect() {
    let src = include_str!("../src/panels/mod.rs");
    // Find the BL4090 device icon block (second occurrence, near line 3116)
    let first = src.find("BL4090").unwrap_or(0);
    let second = src[first + 10..].find("BL4090").map(|p| p + first + 10).unwrap_or(first);
    let block = &src[second..second.min(src.len()).saturating_add(1200)];
    assert!(
        block.contains("aa_round_rect_a") && block.matches("aa_round_rect_a").count() >= 2,
        "BL4090: gradient must use aa_round_rect_a for both top and bottom halves"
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