//! BL9172 (astra38/settings-power-plugged-battery-rules): idle controls split
//! into "On Battery" and "Plugged In" frosted card groups with 8 px gutter.
use super::*;

/// BL9172: draw_power renders "On Battery" group header when battery is present.
#[test]
fn bl9172_on_battery_group_header_present() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("fn draw_power(buf: &mut Renderer").expect("draw_power must exist");
    let after = &src[fn_start..];
    assert!(after.contains("\"On Battery\""),
        "BL9172: draw_power must render 'On Battery' group header");
}

/// BL9172: draw_power renders "Plugged In" group header when battery is present.
#[test]
fn bl9172_plugged_in_group_header_present() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("fn draw_power(buf: &mut Renderer").expect("draw_power must exist");
    let after = &src[fn_start..];
    assert!(after.contains("\"Plugged In\""),
        "BL9172: draw_power must render 'Plugged In' group header");
}

/// BL9172: group headers use 13 px semibold (weight 600) text_primary colour.
#[test]
fn bl9172_group_headers_use_13px_semibold_text_primary() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("fn draw_power(buf: &mut Renderer").expect("draw_power must exist");
    let after = &src[fn_start..];
    // Find the On Battery header block
    let hdr_pos = after.find("\"On Battery\"")
        .expect("BL9172: On Battery header must exist");
    let hdr_block = &after[(hdr_pos.saturating_sub(300))..hdr_pos];
    assert!(hdr_block.contains("with_weight(13.0, 600)"),
        "BL9172: group header must use 13 px semibold (weight 600)");
    assert!(hdr_block.contains("text_primary"),
        "BL9172: group header must use text_primary colour token");
}

/// BL9172: IDLE_GROUP_GAP constant is 8 px per card-glass §2.1.
#[test]
fn bl9172_idle_group_gap_is_8px() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("fn draw_power(buf: &mut Renderer").expect("draw_power must exist");
    let after = &src[fn_start..];
    assert!(after.contains("const IDLE_GROUP_GAP: i32 = 8"),
        "BL9172: IDLE_GROUP_GAP must be 8 px per card-glass §2.1");
}