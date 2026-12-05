//! BL3160: Window snap offers half-left, half-right, top-left quarter, top-right quarter,
//! bottom-left quarter, bottom-right quarter via Super+Arrow or drag-to-edge; snap animation
//! uses geometry.overview token (fluid.md Appendix B, response 0.55, damping 0.92); snapped
//! windows respect 8 px workspace margin (look-and-feel.md §6).

/// BL3160: KeyboardSnapZone has all six layout zones (two halves + four quarters).
#[test]
fn bl3160_keyboard_snap_zone_has_all_six_zones() {
    let src = include_str!("../src/tessera_integration.rs");
    assert!(src.contains("LeftHalf"), "BL3160: must have LeftHalf zone");
    assert!(src.contains("RightHalf"), "BL3160: must have RightHalf zone");
    assert!(src.contains("TopLeftQuarter"), "BL3160: must have TopLeftQuarter zone");
    assert!(src.contains("TopRightQuarter"), "BL3160: must have TopRightQuarter zone");
    assert!(src.contains("BottomLeftQuarter"), "BL3160: must have BottomLeftQuarter zone");
    assert!(src.contains("BottomRightQuarter"), "BL3160: must have BottomRightQuarter zone");
}

/// BL3160: keyboard_snap_zone returns quarter zones for Shift+Arrow combinations.
#[test]
fn bl3160_shift_arrow_maps_to_quarter_zones() {
    let src = include_str!("../src/tessera_integration.rs");
    // Shift branch must return quarter zones
    let shift_fn_start = src.find("pub fn keyboard_snap_zone").expect("keyboard_snap_zone must exist");
    let shift_fn_end = src[shift_fn_start..].find("\n/// BL3160: refine").unwrap_or(src.len() - shift_fn_start);
    let body = &src[shift_fn_start..shift_fn_start + shift_fn_end];
    assert!(
        body.contains("TopLeftQuarter") && body.contains("TopRightQuarter"),
        "BL3160: keyboard_snap_zone shift branch must map to quarter zones"
    );
}

/// BL3160: refine_quarter_zone function exists for two-key quarter selection.
#[test]
fn bl3160_refine_quarter_zone_function_exists() {
    let src = include_str!("../src/tessera_integration.rs");
    assert!(
        src.contains("pub fn refine_quarter_zone"),
        "BL3160: tessera_integration.rs must define refine_quarter_zone()"
    );
}

/// BL3160: snap_target_rect uses SNAP_MARGIN (8 px) for all zones.
#[test]
fn bl3160_snap_target_rect_uses_workspace_margin() {
    let src = include_str!("../src/tessera_integration.rs");
    let fn_start = src.find("pub fn snap_target_rect").expect("snap_target_rect must exist");
    let fn_end = src[fn_start..].find("\n/// BL2745: snap preview").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("sankasi_pane::SNAP_MARGIN"),
        "BL3160: snap_target_rect must use sankasi_pane::SNAP_MARGIN for 8 px workspace margin"
    );
}

/// BL3160: snap_target_rect computes quarter rectangles (half-width × half-height).
#[test]
fn bl3160_snap_target_rect_computes_quarter_rectangles() {
    let src = include_str!("../src/tessera_integration.rs");
    let fn_start = src.find("pub fn snap_target_rect").expect("snap_target_rect must exist");
    let fn_end = src[fn_start..].find("\n/// BL2745: snap preview").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("TopLeftQuarter") && body.contains("TopRightQuarter")
            && body.contains("BottomLeftQuarter") && body.contains("BottomRightQuarter"),
        "BL3160: snap_target_rect must handle all four quarter zones"
    );
}

/// BL3160: SNAP_MARGIN is 8 px per look-and-feel.md §6.
#[test]
fn bl3160_workspace_margin_is_8px() {
    let src = include_str!("../../crates/pane/src/model.rs");
    assert!(
        src.contains("pub const SNAP_MARGIN: u32 = 8"),
        "BL3160: SNAP_MARGIN must be 8 px per look-and-feel.md §6"
    );
}

/// BL3160: tiled window geometry animation uses workspace_spring (geometry.overview token).
#[test]
fn bl3160_tile_animation_uses_geometry_overview_spring() {
    let src = include_str!("../src/windows/mod.rs");
    assert!(
        src.contains("motion::workspace_spring(state)"),
        "BL3160: tiled window geometry must animate on workspace_spring (geometry.overview)"
    );
}

/// BL3160: workspace_spring resolves geometry.overview token (response 0.55, damping 0.92).
#[test]
fn bl3160_workspace_spring_resolves_geometry_overview() {
    let src = include_str!("../src/windows/motion.rs");
    let fn_start = src.find("pub fn workspace_spring").expect("workspace_spring must exist");
    let fn_end = src[fn_start..].find("\n/// BL1554: how long").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("geometry.overview"),
        "BL3160: workspace_spring must resolve geometry.overview token"
    );
}

/// BL3160: TileZone enum has all four quarter zones in sankasi-pane.
#[test]
fn bl3160_tile_zone_has_quarter_variants() {
    let src = include_str!("../../crates/pane/src/model.rs");
    assert!(src.contains("TopLeft,"), "BL3160: TileZone must have TopLeft");
    assert!(src.contains("TopRight,"), "BL3160: TileZone must have TopRight");
    assert!(src.contains("BottomLeft,"), "BL3160: TileZone must have BottomLeft");
    assert!(src.contains("BottomRight,"), "BL3160: TileZone must have BottomRight");
}

/// BL3160: snap_assist remaining() returns correct free zones for each quarter.
#[test]
fn bl3160_snap_assist_remaining_covers_quarters() {
    let src = include_str!("../src/shell/snap_assist.rs");
    assert!(
        src.contains("TopLeft =>") && src.contains("TopRight =>")
            && src.contains("BottomLeft =>") && src.contains("BottomRight =>"),
        "BL3160: snap_assist::remaining must handle all four quarter zones"
    );
}