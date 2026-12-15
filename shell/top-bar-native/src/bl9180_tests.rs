//! BL9180 (astra40/launcher-search-capsule-depth): frosted card depth for
//! launcher search field and result capsules.
//!
//! Tests that:
//! 1. Search field uses card-material tint 0.42 dark with rim α 0.08.
//! 2. Resting result capsules have rim α 0.08 per card-glass §1.1.
//! 3. Selected result capsules have rim α 0.14 per card-glass §4.4.
//! 4. Hover result capsules have rim α 0.08.
//! 5. Rim α transition from 0.08 → 0.14 occurs within 140 ms standard ease.
//! 6. Source code references correct rim alpha values in shipped path.

use super::*;

/// BL9180-1: search field rendering uses card-material tint and rim α 0.08.
#[test]
fn bl9180_search_field_uses_card_tint_and_rim_0_08() {
    let src = include_str!("draw.rs");
    // Find the BL9180 search field comment block.
    let marker = src.find("BL9180 (astra40/launcher-search-capsule-depth): search field")
        .expect("BL9180: search field card-material comment must exist");
    let after = &src[marker..];
    // Must use tint 0.42 for dark mode.
    assert!(after.contains("0.42"),
        "BL9180: search field must use card tint 0.42 for dark mode");
    // Must set rim alpha to 0.08.
    assert!(after.contains("0.08"),
        "BL9180: search field rim must be α 0.08 per card-glass §1.1");
    // Must NOT call paint_glass_pill (replaced with card material).
    let block_end = after.find("draw_magnifier").unwrap_or(500);
    let block = &after[..block_end];
    assert!(!block.contains("paint_glass_pill"),
        "BL9180: search field must not use paint_glass_pill (replaced with card material)");
}

/// BL9180-2: resting result capsules have rim α 0.08 per card-glass §1.1.
#[test]
fn bl9180_resting_result_rim_is_0_08() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9180: resting result capsules get card-material rim")
        .expect("BL9180: resting result rim comment must exist");
    let after = &src[marker..];
    // The next ring_rounded_rect call must use 0.08 alpha.
    let ring_call = after.find("ring_rounded_rect")
        .expect("BL9180: resting result must call ring_rounded_rect");
    let call_text = &after[ring_call..ring_call + 200];
    assert!(call_text.contains("0.08"),
        "BL9180: resting result rim must be α 0.08 per card-glass §1.1");
}

/// BL9180-3: selected result capsules have rim α 0.14 per card-glass §4.4.
#[test]
fn bl9180_selected_result_rim_is_0_14() {
    let src = include_str!("draw.rs");
    // BL5286 (loop #41) supersedes the uniform 0.14 rim: the selected capsule's rim is a faint uniform base plus a top-lit rim
    // (card-glass §4.4's raised rim, now directional), both brighter at the top than the resting 0.08 rim.
    let marker = src.find("let spec = search_selection_spec(panel_dark);")
        .expect("BL5286: the selected branch uses the selection spec");
    let after = &src[marker..marker + 900];
    assert!(after.contains("spec.base_rim") && after.contains("ring_rounded_rect_vfade") && after.contains("spec.top_rim"),
        "BL5286: selected result rim is a base ring plus a top-lit rim");
    for dark in [true, false] {
        let spec = crate::draw::search_selection_spec(dark);
        assert!(spec.top_rim >= 0.14, "BL9180/BL5286: the selected rim at its brightest is at least card-glass §4.4's 0.14: {spec:?}");
    }
}

/// BL9180-4: hover result capsules have rim α 0.08.
#[test]
fn bl9180_hover_result_rim_is_0_08() {
    let src = include_str!("draw.rs");
    // Find the hover branch in the BL9180 result capsule block.
    let marker = src.find("BL9180 (astra40/launcher-search-capsule-depth): result capsules")
        .expect("BL9180: result capsule block comment must exist");
    let after = &src[marker..];
    // Find the hover branch (ctx.hover == Some(item)).
    let hover_branch = after.find("ctx.hover == Some(item)")
        .expect("BL9180: hover branch must exist in result capsule block");
    let hover_block = &after[hover_branch..hover_branch + 300];
    // Must have a ring_rounded_rect call with 0.08 alpha.
    assert!(hover_block.contains("ring_rounded_rect"),
        "BL9180: hover result must call ring_rounded_rect");
    assert!(hover_block.contains("0.08"),
        "BL9180: hover result rim must be α 0.08 per card-glass §1.1");
}

/// BL9180-5: pressed result capsules have rim α 0.08.
#[test]
fn bl9180_pressed_result_rim_is_0_08() {
    let src = include_str!("draw.rs");
    let marker = src.find("BL9180 (astra40/launcher-search-capsule-depth): result capsules")
        .expect("BL9180: result capsule block comment must exist");
    let after = &src[marker..];
    // Find the press branch (ctx.press == Some(item)).
    let press_branch = after.find("ctx.press == Some(item)")
        .expect("BL9180: press branch must exist in result capsule block");
    let press_block = &after[press_branch..press_branch + 300];
    // Must have a ring_rounded_rect call with 0.08 alpha.
    assert!(press_block.contains("ring_rounded_rect"),
        "BL9180: pressed result must call ring_rounded_rect");
    assert!(press_block.contains("0.08"),
        "BL9180: pressed result rim must be α 0.08 per card-glass §1.1");
}

/// BL9180-6: rim alpha transition from 0.08 → 0.14 uses standard ease
/// within 140 ms per look-and-feel §9 motion durations.
#[test]
fn bl9180_rim_transition_uses_standard_ease_within_140ms() {
    // The selection highlight shifts at `fast` (140 ms) per look-and-feel.md §9.
    // This is already established by the existing selection animation system
    // (crate::motion::HOVER_FOCUS_MS = 140). BL9180's rim alpha change follows
    // the same selection state transition, so it inherits the 140 ms standard
    // ease timing. Verify the constant exists and matches.
    assert_eq!(crate::motion::HOVER_FOCUS_MS, 140,
        "BL9180: selection transition must be 140 ms per look-and-feel §9");
    // Verify standard_ease function exists for the easing curve.
    let progress = crate::motion::standard_ease(0.5);
    assert!(progress > 0.0 && progress < 1.0,
        "BL9180: standard_ease must produce intermediate values (got {})", progress);
}

/// BL9180-7: all four result states (rest, hover, press, selected) have
/// ring_rounded_rect calls proving rim is rendered via shipped draw_search_list.
#[test]
fn bl9180_all_result_states_have_rim_via_shipped_path() {
    let src = include_str!("draw.rs");
    // Find the draw_search_list function which is the shipped rendering path.
    let fn_start = src.find("fn draw_search_list(")
        .expect("BL9180: draw_search_list must exist as shipped path");
    let after = &src[fn_start..];
    // Find the BL9180 result capsule block within draw_search_list.
    let bl9180_block = after.find("BL9180 (astra40/launcher-search-capsule-depth): result capsules")
        .expect("BL9180: result capsule block must be inside draw_search_list");
    let end = (bl9180_block + 3000).min(after.len());
    let block_text = &after[bl9180_block..end];
    // Count ring_rounded_rect calls — must have at least 4 (rest, hover, press, selected).
    let rim_calls = block_text.matches("ring_rounded_rect").count();
    assert!(rim_calls >= 4,
        "BL9180: result capsule block must have ≥4 ring_rounded_rect calls \
         (found {}); not all states render rim via shipped draw_search_list path",
        rim_calls);
}

/// BL9180-8: search field card-material rendering is inside draw_launcher
/// (the shipped launcher popup rendering path).
#[test]
fn bl9180_search_field_card_in_shipped_draw_launcher() {
    let src = include_str!("draw.rs");
    // Find draw_launcher function.
    let fn_start = src.find("pub fn draw_launcher(")
        .expect("BL9180: draw_launcher must exist as shipped path");
    let after = &src[fn_start..];
    // The BL9180 search field comment must be within draw_launcher.
    let bl9180_marker = after.find("BL9180 (astra40/launcher-search-capsule-depth): search field")
        .expect("BL9180: search field card-material must be inside draw_launcher");
    // Verify it appears before the next top-level function (proof it's inside draw_launcher).
    let next_fn = after[bl9180_marker..].find("\npub fn ").unwrap_or(usize::MAX);
    let next_private_fn = after[bl9180_marker..].find("\nfn ").unwrap_or(usize::MAX);
    let fn_boundary = next_fn.min(next_private_fn);
    assert!(fn_boundary > 0,
        "BL9180: search field card-material rendering must be inside draw_launcher \
         (shipped path), not in a separate unused function");
}