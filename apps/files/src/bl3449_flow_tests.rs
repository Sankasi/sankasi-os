//! BL3449: the conflict dialog suggests a name that does not collide, ready in the rename field (extension kept at the end), editable before
//! confirming; Rename saves under that name, in the foreground paste and in the background transfer.
use crate::dialogs::{ActiveDialog, ConflictAction, ConflictDialog};
use crate::model::{ClipOp, FileModel};
use std::time::Instant;

fn dialog_for(dir: &std::path::Path, name: &str) -> ConflictDialog {
    let existing = crate::model::Entry {
        name: name.into(),
        path: dir.join(name),
        is_dir: false,
        size: 3,
        modified: std::time::SystemTime::UNIX_EPOCH,
        mime: String::new(),
    };
    ConflictDialog::new(&existing, std::path::Path::new(&format!("/elsewhere/{name}")), 3, std::time::SystemTime::UNIX_EPOCH, "/elsewhere", 0)
}

#[test]
fn copying_report_pdf_into_a_folder_with_report_pdf_and_report_copy_pdf_suggests_report_2_pdf_within_80_ms() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report.pdf"), b"old").unwrap();
    std::fs::write(dir.path().join("report (copy).pdf"), b"older").unwrap();
    let t = Instant::now();
    let cd = dialog_for(dir.path(), "report.pdf");
    assert!(t.elapsed().as_millis() < 80, "the suggestion is there within the instant token: {:?}", t.elapsed());
    assert_eq!(cd.rename_text, "report (2).pdf", "the extension stays at the end, the first free number");
    assert!(!cd.rename_edited && !cd.rename_focus, "an untouched suggestion (drawn in text_secondary)");
    assert!(cd.rename_valid(&cd.rename_text));
    // with no (copy) yet, "(copy)" is the suggestion
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("notes.txt"), b"x").unwrap();
    assert_eq!(dialog_for(other.path(), "notes.txt").rename_text, "notes (copy).txt");
    // the colour of the untouched suggestion is the spec's token
    assert_eq!(crate::bl3449_rename_suggestion::SUGGESTION_COLOUR_TOKEN, "text_secondary");
}

#[test]
fn typing_replaces_the_suggestion_a_taken_name_is_not_valid_and_backspace_edits() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report.pdf"), b"old").unwrap();
    let mut cd = dialog_for(dir.path(), "report.pdf");
    cd.rename_type("report-final.pdf");
    assert_eq!(cd.rename_text, "report-final.pdf", "the first key replaces the suggestion");
    assert!(cd.rename_edited);
    assert!(cd.rename_valid("report-final.pdf"));
    assert!(!cd.rename_valid("report.pdf"), "that name is taken");
    assert!(!cd.rename_valid(""));
    assert!(!cd.rename_valid("a/b"));
    assert!(!cd.rename_valid(".."));
    cd.rename_backspace();
    assert_eq!(cd.rename_text, "report-final.pd");
}

#[test]
fn the_suggestion_is_saved_when_rename_is_chosen_and_the_edit_is_saved_when_it_was_edited() {
    for edit in [None, Some("report-final.pdf")] {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("report.pdf"), b"new_pdf").unwrap();
        std::fs::write(dst.path().join("report.pdf"), b"old_pdf").unwrap();
        std::fs::write(dst.path().join("report (copy).pdf"), b"older_pdf").unwrap();
        let mut model = FileModel::new();
        model.navigate_to(dst.path().to_str().unwrap());
        model.clipboard = vec![src.path().join("report.pdf")];
        model.clip_op = Some(ClipOp::Copy);
        model.paste_with_progress();
        match model.active_dialog.as_mut() {
            Some(ActiveDialog::Conflict(cd)) => {
                assert_eq!(cd.rename_text, "report (2).pdf", "the field arrives filled in");
                if let Some(text) = edit {
                    cd.rename_type(text);
                }
            }
            other => panic!("the conflict dialog: {other:?}"),
        }
        model.resolve_conflict(ConflictAction::Rename);
        let want = edit.unwrap_or("report (2).pdf");
        assert_eq!(std::fs::read_to_string(dst.path().join(want)).unwrap(), "new_pdf", "saved as {want}");
        assert_eq!(std::fs::read_to_string(dst.path().join("report.pdf")).unwrap(), "old_pdf", "the original is untouched");
        assert_eq!(std::fs::read_to_string(dst.path().join("report (copy).pdf")).unwrap(), "older_pdf");
    }
}

#[test]
fn a_taken_name_typed_in_the_field_falls_back_to_the_next_free_name_not_over_a_file() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    std::fs::write(src.path().join("a.txt"), b"incoming").unwrap();
    std::fs::write(dst.path().join("a.txt"), b"mine").unwrap();
    std::fs::write(dst.path().join("b.txt"), b"other").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dst.path().to_str().unwrap());
    model.clipboard = vec![src.path().join("a.txt")];
    model.clip_op = Some(ClipOp::Copy);
    model.paste_with_progress();
    if let Some(ActiveDialog::Conflict(cd)) = model.active_dialog.as_mut() {
        cd.rename_type("b.txt");
    }
    model.resolve_conflict(ConflictAction::Rename);
    assert_eq!(std::fs::read_to_string(dst.path().join("b.txt")).unwrap(), "other", "nothing was overwritten");
    assert_eq!(std::fs::read_to_string(dst.path().join("a.txt")).unwrap(), "mine");
    // BL3220: the next free name is "a (copy).txt", the one the dialog suggests
    assert_eq!(std::fs::read_to_string(dst.path().join("a (copy).txt")).unwrap(), "incoming", "the next free name instead");
}
