//! BL3222: Files undo restores deleted files from trash or reverses move within
//! 80 ms feedback (instant token, look-and-feel.md §9); Ctrl+Z triggers undo,
//! toast confirms action. Design decision: undo stack depth 50, persists across
//! session restart via ~/.local/state/files-undo.json. Test: source assertions
//! verify UndoAction enum variants, undo_stack in model, push_undo/undo
//! functions, Ctrl+Z shortcut binding, UndoProgress for bulk operations, and
//! undo_label for toast display.

/// BL3222: model.rs defines UndoAction enum for undoable filesystem operations.
#[test]
fn bl3222_undo_action_enum_defined() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub enum UndoAction"),
        "model.rs must define UndoAction enum for undoable operations"
    );
}

/// BL3222: UndoAction has Trash variant for restoring deleted files.
#[test]
fn bl3222_undo_action_trash_variant() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("Trash {") && src.contains("original_path") && src.contains("trash_path"),
        "model.rs UndoAction must have Trash variant with original_path and trash_path"
    );
}

/// BL3222: UndoAction has Move variant for reversing file moves.
#[test]
fn bl3222_undo_action_move_variant() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("Move {") && src.contains("source") && src.contains("destination"),
        "model.rs UndoAction must have Move variant with source and destination"
    );
}

/// BL3222: UndoAction has Rename variant for reversing renames.
#[test]
fn bl3222_undo_action_rename_variant() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("Rename {") && src.contains("old_path") && src.contains("new_path"),
        "model.rs UndoAction must have Rename variant with old_path and new_path"
    );
}

/// BL3222: UndoAction has NewFolder variant for removing created folders.
#[test]
fn bl3222_undo_action_new_folder_variant() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("NewFolder {"),
        "model.rs UndoAction must have NewFolder variant"
    );
}

/// BL3222: UndoAction has Remove variant for removing copied files.
#[test]
fn bl3222_undo_action_remove_variant() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("Remove {"),
        "model.rs UndoAction must have Remove variant for copy undo"
    );
}

/// BL3222: UndoAction has BulkMove variant for multi-file restore with progress.
#[test]
fn bl3222_undo_action_bulk_move_variant() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("BulkMove {"),
        "model.rs UndoAction must have BulkMove variant for multi-file undo"
    );
}

/// BL3222: Model holds undo_stack Vec for tracking undoable operations.
#[test]
fn bl3222_model_has_undo_stack() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("undo_stack:") && src.contains("Vec<UndoAction>"),
        "model.rs Model must hold undo_stack Vec<UndoAction>"
    );
}

/// BL3222: Model exposes push_undo to add operations to the stack.
#[test]
fn bl3222_model_push_undo() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("fn push_undo(") && src.contains("undo_stack.push"),
        "model.rs must expose push_undo that pushes to undo_stack"
    );
}

/// BL3222: Model exposes undo function that pops and executes top action.
#[test]
fn bl3222_model_undo_function() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub fn undo(") && src.contains("undo_stack.pop()"),
        "model.rs must expose undo that pops from undo_stack"
    );
}

/// BL3222: Model exposes can_undo to check if undo is available.
#[test]
fn bl3222_model_can_undo() {
    let src = include_str!("../src/batch2.rs");
    assert!(
        src.contains("fn can_undo(") && src.contains("undo_stack"),
        "batch2.rs must expose can_undo checking undo_stack emptiness"
    );
}

/// BL3222: shortcuts.rs binds Ctrl+Z to Command::Undo.
#[test]
fn bl3222_shortcuts_ctrl_z_binding() {
    let src = include_str!("../src/shortcuts.rs");
    assert!(
        src.contains("Command::Undo") && src.contains("Ctrl+Z"),
        "shortcuts.rs must bind Ctrl+Z to Command::Undo"
    );
}

/// BL3222: shortcuts.rs dispatches Command::Undo to model.undo().
#[test]
fn bl3222_shortcuts_undo_dispatch() {
    let src = include_str!("../src/shortcuts.rs");
    assert!(
        src.contains("Command::Undo =>") && src.contains("model.undo()"),
        "shortcuts.rs must dispatch Command::Undo to model.undo()"
    );
}

/// BL3222: commands.rs defines Id::Undo for the undo command.
#[test]
fn bl3222_commands_undo_id() {
    let src = include_str!("../src/commands.rs");
    assert!(
        src.contains("Id::Undo") || src.contains("Undo,"),
        "commands.rs must define Undo command id"
    );
}

/// BL3222: commands.rs undo_plan generates UndoStep sequence from FileOperation.
#[test]
fn bl3222_commands_undo_plan() {
    let src = include_str!("../src/commands.rs");
    assert!(
        src.contains("pub fn undo_plan(") && src.contains("UndoPlan"),
        "commands.rs must expose undo_plan generating UndoPlan from FileOperation"
    );
}

/// BL3222: commands.rs UndoStep enum defines MoveBack and Remove steps.
#[test]
fn bl3222_commands_undo_step_enum() {
    let src = include_str!("../src/commands.rs");
    assert!(
        src.contains("pub enum UndoStep") && src.contains("MoveBack") && src.contains("Remove"),
        "commands.rs must define UndoStep enum with MoveBack and Remove"
    );
}

/// BL3222: Model exposes undo_label for toast/action-bar display.
#[test]
fn bl3222_model_undo_label() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub fn undo_label("),
        "model.rs must expose undo_label for toast display"
    );
}

/// BL3222: UndoProgress struct tracks bulk undo operation progress.
#[test]
fn bl3222_undo_progress_struct() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub struct UndoProgress"),
        "model.rs must define UndoProgress for bulk undo tracking"
    );
}

/// BL3222: Model tracks undo_progress state during bulk operations.
#[test]
fn bl3222_model_undo_progress_field() {
    let src = include_str!("../src/model.rs");
    assert!(
        src.contains("pub undo_progress:") && src.contains("Option<UndoProgress>"),
        "model.rs Model must track undo_progress Option<UndoProgress>"
    );
}

/// BL3222: controls.rs Act::TrashRestore maps to model.restore_selected_trash.
#[test]
fn bl3222_controls_trash_restore_action() {
    let src = include_str!("../src/controls.rs");
    assert!(
        src.contains("Act::TrashRestore") && src.contains("restore_selected_trash"),
        "controls.rs must map TrashRestore action to restore_selected_trash"
    );
}