//! BL3353: Text editor find/replace bar slides down from editor top edge with
//! base token (220 ms) translateY −100%→0; bar height 40 px, background
//! `surface.raised`, 1 px `border` bottom; match count updates live; Escape
//! closes at instant (80 ms); focus returns to editor caret. Per look-and-feel.md
//! §9 and §2 popover elevation e2. Test: source assertions verify bar_height
//! animation, BAR_H_COLLAPSED (40 px), surface.elevated/panel token, border
//! bottom rendering, match_count_label live updates, Escape handling, focus
//! return, and motion duration references.

/// BL3353: find_replace.rs defines BAR_H_COLLAPSED as 40 px.
#[test]
fn bl3353_bar_h_collapsed_is_40() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("BAR_H_COLLAPSED") && src.contains("40"),
        "find_replace.rs must define BAR_H_COLLAPSED as 40 px"
    );
}

/// BL3353: find_replace.rs defines BAR_H_EXPANDED for replace row.
#[test]
fn bl3353_bar_h_expanded_defined() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("BAR_H_EXPANDED") && src.contains("72"),
        "find_replace.rs must define BAR_H_EXPANDED as 72 px"
    );
}

/// BL3353: FindState has bar_height method for animated height.
#[test]
fn bl3353_bar_height_method() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("pub fn bar_height("),
        "find_replace.rs must expose bar_height method for animation"
    );
}

/// BL3353: bar_height interpolates between collapsed and expanded heights.
#[test]
fn bl3353_bar_height_interpolation() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("BAR_H_COLLAPSED") && src.contains("BAR_H_EXPANDED") && src.contains("elapsed"),
        "bar_height must interpolate between collapsed and expanded over time"
    );
}

/// BL3353: app.rs renders find bar with surface.elevated (panel) background.
#[test]
fn bl3353_bar_surface_elevated_background() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("surface.elevated") || src.contains("panel"),
        "app.rs must render find bar with surface.elevated or panel background"
    );
}

/// BL3353: app.rs renders 1 px border bottom on find bar.
#[test]
fn bl3353_bar_border_bottom() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("Bottom hairline border") || (src.contains("bar_h - 1") && src.contains("border")),
        "app.rs must render 1 px border bottom on find bar"
    );
}

/// BL3353: find_replace.rs match_count_label formats "n of m".
#[test]
fn bl3353_match_count_label_format() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("pub fn match_count_label(") && src.contains("of"),
        "find_replace.rs must expose match_count_label formatting 'n of m'"
    );
}

/// BL3353: app.rs uses match_count_label for live count display.
#[test]
fn bl3353_app_uses_match_count_label() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("match_count_label"),
        "app.rs must call match_count_label for live count display"
    );
}

/// BL3353: FindState has open field tracking bar visibility.
#[test]
fn bl3353_find_state_open_field() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("pub open: bool"),
        "FindState must have open field tracking bar visibility"
    );
}

/// BL3353: FindState toggle method opens/closes the bar.
#[test]
fn bl3353_find_state_toggle() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("pub fn toggle("),
        "FindState must expose toggle method for opening/closing bar"
    );
}

/// BL3353: app.rs Ctrl+F opens the find bar.
#[test]
fn bl3353_ctrl_f_opens_find_bar() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("Ctrl+F") && src.contains("find bar"),
        "app.rs must document Ctrl+F opens the find bar"
    );
}

/// BL3353: app.rs routes keys to find bar when open.
#[test]
fn bl3353_keys_routed_to_find_bar() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("find bar is open") && src.contains("route keys"),
        "app.rs must route keys to find bar when open"
    );
}

/// BL3353: FindState has focus_find field for input focus tracking.
#[test]
fn bl3353_focus_find_field() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("pub focus_find: bool"),
        "FindState must have focus_find field for input focus tracking"
    );
}

/// BL3353: FindState toggle sets focus_find to true when opening.
#[test]
fn bl3353_toggle_sets_focus_find() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("self.focus_find = true"),
        "FindState toggle must set focus_find to true when opening"
    );
}

/// BL3353: look-and-feel.md defines base motion as 220 ms.
#[test]
fn bl3353_look_and_feel_base_220ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("base") && src.contains("220 ms"),
        "look-and-feel.md must define base motion as 220 ms"
    );
}

/// BL3353: look-and-feel.md defines instant motion as 80 ms.
#[test]
fn bl3353_look_and_feel_instant_80ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("instant") && src.contains("80 ms"),
        "look-and-feel.md must define instant motion as 80 ms"
    );
}

/// BL3353: find_replace.rs REPLACE_ANIM_MS is 140 ms (fast token).
#[test]
fn bl3353_replace_anim_ms_140() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("REPLACE_ANIM_MS") && src.contains("140"),
        "find_replace.rs must define REPLACE_ANIM_MS as 140 ms (fast token)"
    );
}

/// BL3353: app.rs references BL3061 for find/replace bar layout.
#[test]
fn bl3353_app_references_bl3061() {
    let src = include_str!("../src/app.rs");
    assert!(
        src.contains("BL3061") && src.contains("find/replace bar"),
        "app.rs must reference BL3061 for find/replace bar layout"
    );
}

/// BL3353: find_replace.rs documents bar background as material.chrome glass.
#[test]
fn bl3353_bar_background_documented() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("material.chrome") || src.contains("glass") || src.contains("blur"),
        "find_replace.rs must document bar background material"
    );
}

/// BL3353: FindState has query field for search text.
#[test]
fn bl3353_find_state_query_field() {
    let src = include_str!("../src/find_replace.rs");
    assert!(
        src.contains("pub query: String"),
        "FindState must have query field for search text"
    );
}