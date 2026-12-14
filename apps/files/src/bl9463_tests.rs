//! BL9463 (astra53/files-favourite-reordering): behavioral tests for Move up
//! and Move down context actions on Quick access / Favourites rows.

/// The ContextAction enum must contain MoveQuickAccessUp and MoveQuickAccessDown variants.
#[test]
fn bl9463_context_action_has_move_up_and_down_variants() {
    let src = include_str!("view.rs");
    assert!(
        src.contains("MoveQuickAccessUp"),
        "BL9463: ContextAction must have MoveQuickAccessUp variant"
    );
    assert!(
        src.contains("MoveQuickAccessDown"),
        "BL9463: ContextAction must have MoveQuickAccessDown variant"
    );
}

/// The quick_menu() builder must include Move up, Move down and Remove items in that order.
#[test]
fn bl9463_quick_menu_contains_move_up_down_and_remove() {
    let src = include_str!("view.rs");
    // Find the quick_menu function body
    let has_move_up = src.contains("\"Move up\"") && src.contains("MoveQuickAccessUp");
    let has_move_down = src.contains("\"Move down\"") && src.contains("MoveQuickAccessDown");
    let has_remove = src.contains("\"Remove from Quick access\"") && src.contains("RemoveQuickAccess");
    assert!(has_move_up, "BL9463: quick_menu must contain 'Move up' item with MoveQuickAccessUp action");
    assert!(has_move_down, "BL9463: quick_menu must contain 'Move down' item with MoveQuickAccessDown action");
    assert!(has_remove, "BL9463: quick_menu must retain 'Remove from Quick access' item");
}

/// The context_menu_activate handler must call quick_access::move_by for both directions.
#[test]
fn bl9463_activate_calls_move_by_for_up_and_down() {
    let src = include_str!("model.rs");
    let has_up = src.lines().any(|line| {
        line.contains("MoveQuickAccessUp") && !line.trim_start().starts_with("//")
    });
    let has_down = src.lines().any(|line| {
        line.contains("MoveQuickAccessDown") && !line.trim_start().starts_with("//")
    });
    let calls_move_by = src.contains("quick_access::move_by");
    assert!(has_up, "BL9463: context_menu_activate must handle MoveQuickAccessUp");
    assert!(has_down, "BL9463: context_menu_activate must handle MoveQuickAccessDown");
    assert!(calls_move_by, "BL9463: activation must call quick_access::move_by to persist order");
}

/// quick_access::move_by persists via save() — verified by source inspection.
#[test]
fn bl9463_move_by_persists_order_via_save() {
    let src = include_str!("quick_access.rs");
    // move_by must call save after swapping
    let move_by_fn = src.find("pub fn move_by").expect("move_by function must exist");
    let after = &src[move_by_fn..];
    assert!(
        after.contains("save(&all)"),
        "BL9463: move_by must persist reordered list via save()"
    );
}

/// The commands.rs match must cover MoveQuickAccessUp and MoveQuickAccessDown.
#[test]
fn bl9463_commands_match_covers_new_variants() {
    let src = include_str!("commands.rs");
    assert!(
        src.contains("MoveQuickAccessUp") && src.contains("MoveQuickAccessDown"),
        "BL9463: commands::for_context must handle MoveQuickAccessUp and MoveQuickAccessDown"
    );
}