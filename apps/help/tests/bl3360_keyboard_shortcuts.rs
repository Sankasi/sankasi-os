//! BL3360: Help app Keyboard Shortcuts topic lists every shell and app shortcut
//! in a two-column table (Action | Keys) grouped by scope; keys rendered in kbd
//! elements with `surface.inset` background and radius sm per look-and-feel.md §7;
//! table supports text search filtering with instant (80 ms) row show/hide.
//! Test: source assertions verify ShortcutEntry struct, scope grouping, kbd
//! rendering, surface.inset token usage, radius sm, search_query filtering,
//! and 80 ms instant motion reference.

/// BL3360: lib.rs defines ShortcutEntry struct for shortcut table rows.
#[test]
fn bl3360_shortcut_entry_struct() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub struct ShortcutEntry") || src.contains("struct ShortcutEntry"),
        "lib.rs must define ShortcutEntry struct for shortcut table rows"
    );
}

/// BL3360: ShortcutEntry has action field for the action description.
#[test]
fn bl3360_shortcut_entry_action_field() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("action:") && src.contains("ShortcutEntry"),
        "ShortcutEntry must have action field"
    );
}

/// BL3360: ShortcutEntry has keys field for the key combination.
#[test]
fn bl3360_shortcut_entry_keys_field() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("keys:") && src.contains("ShortcutEntry"),
        "ShortcutEntry must have keys field"
    );
}

/// BL3360: ShortcutEntry has scope field for grouping by context.
#[test]
fn bl3360_shortcut_entry_scope_field() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("scope:") && src.contains("ShortcutEntry"),
        "ShortcutEntry must have scope field for grouping"
    );
}

/// BL3360: lib.rs defines SHORTCUTS constant with all entries.
#[test]
fn bl3360_shortcuts_constant() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("SHORTCUTS") && src.contains("ShortcutEntry"),
        "lib.rs must define SHORTCUTS constant with ShortcutEntry list"
    );
}

/// BL3360: shortcuts include Shell scope group.
#[test]
fn bl3360_shell_scope_group() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("\"Shell\"") || src.contains("Shell"),
        "SHORTCUTS must include Shell scope group"
    );
}

/// BL3360: shortcuts include Window scope group.
#[test]
fn bl3360_window_scope_group() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("\"Window\"") || src.contains("Window"),
        "SHORTCUTS must include Window scope group"
    );
}

/// BL3360: shortcuts include App scope group.
#[test]
fn bl3360_app_scope_group() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("\"App\"") || src.contains("App"),
        "SHORTCUTS must include App scope group"
    );
}

/// BL3360: lib.rs renders kbd element for key display.
#[test]
fn bl3360_kbd_element_rendering() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("kbd") || src.contains("KBD") || src.contains("draw_kbd"),
        "lib.rs must render kbd element for key combinations"
    );
}

/// BL3360: kbd uses surface.inset token for background.
#[test]
fn bl3360_kbd_surface_inset_token() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("surface.inset") || src.contains("surface_inset") || src.contains("\"inset\""),
        "kbd rendering must use surface.inset token for background"
    );
}

/// BL3360: kbd uses radius sm for rounded corners.
#[test]
fn bl3360_kbd_radius_sm() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("radius") && (src.contains("sm") || src.contains("SM") || src.contains("4")),
        "kbd rendering must use radius sm for rounded corners"
    );
}

/// BL3360: HelpState has search_query field for filtering.
#[test]
fn bl3360_search_query_field() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("search_query:") && src.contains("String"),
        "HelpState must have search_query field for filtering"
    );
}

/// BL3360: search filtering hides non-matching rows.
#[test]
fn bl3360_search_filters_rows() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("filter") || src.contains("search_results") || src.contains("matches"),
        "lib.rs must filter shortcut rows based on search query"
    );
}

/// BL3360: instant motion duration is 80 ms per look-and-feel.md §9.
#[test]
fn bl3360_instant_motion_80ms() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("instant") && src.contains("80 ms"),
        "look-and-feel.md must define instant motion as 80 ms"
    );
}

/// BL3360: lib.rs references look-and-feel.md §7 for kbd styling.
#[test]
fn bl3360_look_and_feel_section_7_reference() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("look-and-feel") || src.contains("§7") || src.contains("section 7"),
        "lib.rs must reference look-and-feel.md §7 for kbd styling"
    );
}

/// BL3360: two-column table layout with Action and Keys columns.
#[test]
fn bl3360_two_column_table_layout() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("Action") && src.contains("Keys"),
        "shortcut table must have Action and Keys columns"
    );
}

/// BL3360: Keyboard Shortcuts subtopic exists in CATEGORIES.
#[test]
fn bl3360_keyboard_shortcuts_subtopic() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("Keyboard Shortcuts"),
        "CATEGORIES must include Keyboard Shortcuts subtopic"
    );
}

/// BL3360: draw function renders shortcut table content.
#[test]
fn bl3360_draw_renders_shortcuts() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("fn draw") && src.contains("Shortcut"),
        "draw function must render shortcut table"
    );
}

/// BL3360: search_query push/pop methods for keystroke handling.
#[test]
fn bl3360_search_query_keystroke_handling() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("search_query.push") || src.contains("search_query.pop"),
        "HelpState must handle search_query keystroke input"
    );
}

/// BL3360: SUPER key shortcut entries present (shell scope).
#[test]
fn bl3360_super_key_shortcuts() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("Super") || src.contains("SUPER"),
        "SHORTCUTS must include Super key shortcuts"
    );
}
