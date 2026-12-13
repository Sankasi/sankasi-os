//! BL9133 (astra36/settings-users-badge-consistency): Admin/You badges use
//! solid accent fill with white text; secondary action buttons use capsule
//! shape with rim alpha 0.10, not faint outlines.
use super::*;

/// BL9133: badge rendering uses solid accent fill (not glass capsule tint).
#[test]
fn bl9133_badge_uses_solid_accent_fill_not_glass_capsule() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("pub(crate) fn draw_users(").expect("draw_users must exist");
    let after = &src[fn_start..];
    let badge_pos = after.find("let badge_fill = accent;")
        .expect("BL9133: badge must use solid accent fill (badge_fill = accent)");
    let badge_block = &after[badge_pos..(badge_pos + 400).min(after.len())];
    assert!(!badge_block.contains("glass_fill"),
        "BL9133: badge must not use glass_fill (old glass capsule treatment)");
    assert!(badge_block.contains("badge_fill"),
        "BL9133: badge must define and use badge_fill variable");
}

/// BL9133: badge text uses white [255, 255, 255] not accent colour.
#[test]
fn bl9133_badge_text_is_white_not_accent() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("pub(crate) fn draw_users(").expect("draw_users must exist");
    let after = &src[fn_start..];
    let badge_fill_pos = after.find("let badge_fill = accent;")
        .expect("BL9133: badge_fill = accent must exist");
    let render_block = &after[badge_fill_pos..(badge_fill_pos + 1200).min(after.len())];
    assert!(render_block.contains("badge_text, [255, 255, 255]"),
        "BL9133: badge text must be white [255, 255, 255], not accent colour");
}

/// BL9133: badge rim uses alpha 0.10 (not 0.60).
#[test]
fn bl9133_badge_rim_alpha_is_0_10() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("pub(crate) fn draw_users(").expect("draw_users must exist");
    let after = &src[fn_start..];
    let badge_render = after.find("// BL9133: solid accent fill with white text")
        .expect("BL9133: badge render comment must exist");
    let render_block = &after[badge_render..(badge_render + 300).min(after.len())];
    assert!(render_block.contains("0.10"),
        "BL9133: badge rim must use alpha 0.10 per depth-text-glass section 2.3");
}

/// BL9133: detail panel action buttons use capsule shape (aa_round_rect_a),
/// not draw_button_body (faint outline).
#[test]
fn bl9133_action_buttons_use_capsule_not_outline() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("pub(crate) fn draw_users(").expect("draw_users must exist");
    let after = &src[fn_start..];
    let pw_btn = after.find("// BL9133: secondary action buttons use capsule shape")
        .expect("BL9133: password button must use capsule shape comment");
    let btn_block = &after[pw_btn..(pw_btn + 500).min(after.len())];
    assert!(btn_block.contains("aa_round_rect_a"),
        "BL9133: action buttons must use aa_round_rect_a (capsule), not draw_button_body");
    assert!(!btn_block.contains("draw_button_body"),
        "BL9133: action buttons must not use draw_button_body (faint outline)");
    assert!(btn_block.contains("0.10"),
        "BL9133: action button rim must use alpha 0.10");
}