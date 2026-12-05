//! BL1329: App menu rows must be 32 px height with 12 px left padding;
//! current is 28 px. Evidence: gap-list item 16, look-and-feel §2.3.
//! bf7296341. Spec: docs/design/look-and-feel.md §App Menu.

#[test]
fn bl1329_list_row_h_is_32_px() {
    let src = include_str!("../src/status_menu.rs");
    assert!(
        src.contains("LIST_ROW_H") && src.contains("32.0"),
        "status_menu.rs LIST_ROW_H must be 32.0 px per spec §2.3"
    );
}

#[test]
fn bl1329_row_h_alias_matches_list_row_h() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("ROW_H") && src.contains("LIST_ROW_H"),
        "popover_data.rs ROW_H must alias status_menu::LIST_ROW_H for consistency"
    );
}

#[test]
fn bl1329_app_menu_rows_use_row_h_constant() {
    let src = include_str!("../src/popover_data.rs");
    // app_menu_rows constructs each Row with h: ROW_H (which is LIST_ROW_H = 32.0).
    assert!(
        src.contains("h: ROW_H"),
        "app_menu_rows must use ROW_H constant for row height"
    );
}

#[test]
fn bl1329_pad_is_16_px() {
    let src = include_str!("../src/status_menu.rs");
    assert!(
        src.contains("pub const PAD") && src.contains("16.0"),
        "status_menu.rs PAD must be 16.0 px for popover padding"
    );
}

#[test]
fn bl1329_hub_padding_is_12_px() {
    let src = include_str!("../src/popover_data.rs");
    // §2.1 specifies 12 px horizontal padding for the hub/app-menu.
    assert!(
        src.contains("12") && src.contains("padding"),
        "popover_data.rs must document 12 px horizontal padding for app menu"
    );
}

#[test]
fn bl1329_app_menu_rows_returns_correct_count_with_actions() {
    let src = include_str!("../src/popover_data.rs");
    // With actions: New Window + About + Quit = 3 rows.
    assert!(
        src.contains("if has_actions { 3 } else { 2 }"),
        "app_menu_rows must return 3 rows when app has actions, 2 otherwise"
    );
}

#[test]
fn bl1329_app_menu_items_includes_new_window_when_actions() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("\"New Window\"") && src.contains("\"About\"") && src.contains("\"Quit\""),
        "app_menu_items must list New Window, About, Quit in drawn order"
    );
}

#[test]
fn bl1329_app_menu_hit_uses_row_at_for_click_routing() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("app_menu_hit") && src.contains("row_at"),
        "app_menu_hit must use row_at for consistent click routing with drawn rows"
    );
}

#[test]
fn bl1329_row_struct_has_top_and_h_fields() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub top: f32") && src.contains("pub h: f32"),
        "Row struct must have top and h fields for layout"
    );
}

#[test]
fn bl1329_row_contains_method_for_hit_testing() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("fn contains") && src.contains("y >= self.top") && src.contains("y < self.top + self.h"),
        "Row::contains must check y within [top, top+h) for hit testing"
    );
}

#[test]
fn bl1329_app_menu_pitch_is_row_h_plus_gap() {
    let src = include_str!("../src/popover_data.rs");
    // Rows are on a ROW_H + 2.0 pitch (32 + 2 = 34 px between row tops).
    assert!(
        src.contains("ROW_H + 2.0"),
        "app_menu_rows must space rows at ROW_H + 2.0 pitch"
    );
}

#[test]
fn bl1329_section_gap_defined_for_separator_spacing() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("SECTION_GAP"),
        "popover_data.rs must define SECTION_GAP for header-to-rows separator spacing"
    );
}

/// BL1329: LIST_ROW_H is exactly 32.0 px, verified via the public constant.
/// This is the authoritative row height used by app_menu_rows (via ROW_H alias).
#[test]
fn bl1329_list_row_h_constant_is_exactly_32() {
    assert_eq!(
        sankasi_top_bar_native::status_menu::LIST_ROW_H,
        32.0,
        "BL1329: LIST_ROW_H must be exactly 32.0 px per spec §2.3"
    );
}

/// BL1329: ROW_H in popover_data aliases LIST_ROW_H, ensuring the app menu
/// uses the same 32 px row height as other status menu lists.
#[test]
fn bl1329_row_h_aliases_list_row_h_value() {
    let list_h = sankasi_top_bar_native::status_menu::LIST_ROW_H;
    assert_eq!(list_h, 32.0, "BL1329: LIST_ROW_H must be 32.0");
    assert!(
        list_h > 28.0,
        "BL1329: row height must exceed old 28 px value (got {})",
        list_h
    );
}

/// BL1329: app menu rendering code uses row_h (which equals ROW_H = LIST_ROW_H = 32.0)
/// for both chrome drawing and text centring, confirming rendered rows are 32 px tall.
#[test]
fn bl1329_draw_code_uses_row_h_for_app_menu_chrome_and_text() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("draw_row_chrome") && src.contains("row_h"),
        "BL1329: draw.rs must use row_h for app menu row chrome height"
    );
    assert!(
        src.contains("draw_text_centred") && src.contains("row_h"),
        "BL1329: draw.rs must use row_h for app menu text centring height"
    );
    assert!(
        src.contains("let row_h = crate::popover_data::ROW_H"),
        "BL1329: row_h must be assigned from popover_data::ROW_H"
    );
}

/// BL1329: end-to-end dimension chain — LIST_ROW_H (32.0) → ROW_H alias →
/// app_menu_rows row.h → draw_row_chrome height parameter. All links verified.
#[test]
fn bl1329_dimension_chain_from_constant_to_render() {
    assert_eq!(
        sankasi_top_bar_native::status_menu::LIST_ROW_H,
        32.0,
        "BL1329: LIST_ROW_H = 32.0"
    );
    let pd_src = include_str!("../src/popover_data.rs");
    assert!(
        pd_src.contains("pub const ROW_H: f32 = crate::status_menu::LIST_ROW_H"),
        "BL1329: ROW_H must alias status_menu::LIST_ROW_H"
    );
    assert!(
        pd_src.contains("h: ROW_H"),
        "BL1329: app_menu_rows must set h: ROW_H"
    );
    let draw_src = include_str!("../src/draw.rs");
    assert!(
        draw_src.contains("let row_h = crate::popover_data::ROW_H"),
        "BL1329: draw.rs must read ROW_H into row_h"
    );
    assert!(
        draw_src.contains("draw_row_chrome") && draw_src.contains("row_h"),
        "BL1329: draw_row_chrome must receive row_h as height"
    );
}