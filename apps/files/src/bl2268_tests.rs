//! BL2268: immutable retention display. Files under a retention or litigation hold show a locked indicator with the policy name and end
//! date; delete, rename and overwrite are refused with the reason; an unheld file is unaffected.
use crate::policy::{HeldFile, PolicyProvider};
use std::path::PathBuf;
use std::rc::Rc;

struct FakeRetention {
    held: Vec<HeldFile>,
}

impl PolicyProvider for FakeRetention {
    fn managed(&self) -> Vec<crate::policy::ManagedFile> {
        Vec::new()
    }
    fn held(&self) -> Vec<HeldFile> {
        self.held.clone()
    }
    fn wipe_requested(&self) -> bool {
        false
    }
    fn wipe_done(&self) {}
}

fn setup() -> (tempfile::TempDir, Rc<FakeRetention>) {
    let dir = tempfile::tempdir().unwrap();
    let retained = dir.path().join("contract.pdf");
    let held_lit = dir.path().join("evidence.docx");
    let free = dir.path().join("notes.txt");
    std::fs::write(&retained, "retained content").unwrap();
    std::fs::write(&held_lit, "litigation content").unwrap();
    std::fs::write(&free, "free content").unwrap();
    let fake = Rc::new(FakeRetention {
        held: vec![
            HeldFile {
                path: retained,
                kind: "retention".into(),
                policy: "Finance 7yr".into(),
                end_date: "2027-06-30".into(),
            },
            HeldFile {
                path: held_lit,
                kind: "litigation-hold".into(),
                policy: "Case #4419".into(),
                end_date: "2028-01-15".into(),
            },
        ],
    });
    crate::policy::set_provider(Some(fake.clone()));
    (dir, fake)
}

#[test]
fn bl2268_retention_and_hold_badges_show_policy_name_and_end_date() {
    let (dir, _fake) = setup();
    let retained = dir.path().join("contract.pdf");
    let held_lit = dir.path().join("evidence.docx");
    let free = dir.path().join("notes.txt");

    let badge_r = crate::policy::retention_badge_for(&retained).expect("retained file has badge");
    assert!(badge_r.contains("Finance 7yr"), "badge must name the policy: {badge_r}");
    assert!(badge_r.contains("2027-06-30"), "badge must show end date: {badge_r}");
    assert!(badge_r.contains('\u{1f512}'), "badge must show locked indicator: {badge_r}");

    let badge_h = crate::policy::retention_badge_for(&held_lit).expect("held file has badge");
    assert!(badge_h.contains("Case #4419"), "badge must name the hold policy: {badge_h}");
    assert!(badge_h.contains("2028-01-15"), "badge must show hold end date: {badge_h}");

    assert_eq!(
        crate::policy::retention_badge_for(&free),
        None,
        "unheld file must have no retention badge"
    );
    crate::policy::set_provider(None);
}

#[test]
fn bl2268_delete_is_refused_with_reason_for_retained_and_held_files() {
    let (dir, _fake) = setup();
    let retained = dir.path().join("contract.pdf");
    let held_lit = dir.path().join("evidence.docx");
    let free = dir.path().join("notes.txt");

    let block_r = crate::policy::retention_block(&retained).expect("retained file is blocked");
    assert!(block_r.contains("retention"), "reason must name the kind: {block_r}");
    assert!(block_r.contains("Finance 7yr"), "reason must name the policy: {block_r}");
    assert!(block_r.contains("2027-06-30"), "reason must name the end date: {block_r}");

    let block_h = crate::policy::retention_block(&held_lit).expect("held file is blocked");
    assert!(block_h.contains("litigation-hold"), "reason must name the hold kind: {block_h}");
    assert!(block_h.contains("Case #4419"), "reason must name the hold policy: {block_h}");

    assert_eq!(
        crate::policy::retention_block(&free),
        None,
        "unheld file must not be blocked from delete"
    );
    crate::policy::set_provider(None);
}

#[test]
fn bl2268_rename_is_refused_with_reason_for_retained_and_held_files() {
    use crate::batch2_harness::Win;

    let (dir, _fake) = setup();
    let retained = dir.path().join("contract.pdf");
    let held_lit = dir.path().join("evidence.docx");
    let free = dir.path().join("notes.txt");

    // Rename via the model: select the file by name, then call rename_selected.
    let mut w = Win::new(dir.path());

    w.select("contract.pdf");
    w.model.rename_selected("renamed.pdf");
    let err = w.model.error_message.clone().expect("rename of retained file must set error");
    assert!(err.contains("retention") && err.contains("Finance 7yr"), "rename refusal must name retention policy: {err}");
    assert!(retained.exists(), "retained file must still exist after refused rename");

    // Select held file.
    w.select("evidence.docx");
    w.model.error_message = None;
    w.model.rename_selected("renamed.docx");
    let err = w.model.error_message.clone().expect("rename of held file must set error");
    assert!(err.contains("litigation-hold") && err.contains("Case #4419"), "rename refusal must name hold policy: {err}");
    assert!(held_lit.exists(), "held file must still exist after refused rename");

    // Unheld file renames successfully.
    w.select("notes.txt");
    w.model.error_message = None;
    w.model.rename_selected("renamed_notes.txt");
    assert!(w.model.error_message.is_none(), "rename of unheld file must succeed: {:?}", w.model.error_message);
    assert!(dir.path().join("renamed_notes.txt").exists(), "unheld file must be renamed");
    assert!(!free.exists(), "original unheld file must be gone after rename");

    crate::policy::set_provider(None);
}

#[test]
fn bl2268_overwrite_is_refused_with_reason_for_retained_and_held_files() {
    use crate::batch2_harness::Win;

    let (dir, _fake) = setup();
    let retained = dir.path().join("contract.pdf");
    let held_lit = dir.path().join("evidence.docx");
    let free = dir.path().join("notes.txt");

    // Create a source directory with a replacement file to copy over the targets.
    let src_dir = tempfile::tempdir().unwrap();
    let src_retained = src_dir.path().join("contract.pdf");
    let src_held = src_dir.path().join("evidence.docx");
    let src_free = src_dir.path().join("notes.txt");
    std::fs::write(&src_retained, "new retained").unwrap();
    std::fs::write(&src_held, "new held").unwrap();
    std::fs::write(&src_free, "new free").unwrap();

    // --- Overwrite retained file ---
    // Navigate to source, select and copy the matching file, navigate to dest, paste to trigger conflict, resolve with Replace.
    let mut w = Win::new(src_dir.path());
    w.select("contract.pdf");
    w.model.copy_selected();
    w.model.navigate_to(dir.path().to_str().unwrap());
    w.model.paste_with_progress();
    // A conflict dialog should now be open for contract.pdf.
    assert!(matches!(w.model.active_dialog, Some(crate::dialogs::ActiveDialog::Conflict(_))), "expected conflict dialog for retained file");
    w.model.resolve_conflict(crate::dialogs::ConflictAction::Replace);
    let err = w.model.error_message.clone().expect("overwrite of retained file must set error");
    assert!(err.contains("retention") && err.contains("Finance 7yr"), "overwrite refusal must name retention policy: {err}");
    let content = std::fs::read_to_string(&retained).unwrap();
    assert_eq!(content, "retained content", "retained file must not be overwritten");

    // --- Overwrite held file ---
    w.model.error_message = None;
    w.model.navigate_to(src_dir.path().to_str().unwrap());
    w.select("evidence.docx");
    w.model.copy_selected();
    w.model.navigate_to(dir.path().to_str().unwrap());
    w.model.paste_with_progress();
    assert!(matches!(w.model.active_dialog, Some(crate::dialogs::ActiveDialog::Conflict(_))), "expected conflict dialog for held file");
    w.model.resolve_conflict(crate::dialogs::ConflictAction::Replace);
    let err = w.model.error_message.clone().expect("overwrite of held file must set error");
    assert!(err.contains("litigation-hold") && err.contains("Case #4419"), "overwrite refusal must name hold policy: {err}");
    let content = std::fs::read_to_string(&held_lit).unwrap();
    assert_eq!(content, "litigation content", "held file must not be overwritten");

    // --- Overwrite unheld file succeeds ---
    w.model.error_message = None;
    w.model.navigate_to(src_dir.path().to_str().unwrap());
    w.select("notes.txt");
    w.model.copy_selected();
    w.model.navigate_to(dir.path().to_str().unwrap());
    w.model.paste_with_progress();
    assert!(matches!(w.model.active_dialog, Some(crate::dialogs::ActiveDialog::Conflict(_))), "expected conflict dialog for free file");
    w.model.resolve_conflict(crate::dialogs::ConflictAction::Replace);
    assert!(w.model.error_message.is_none(), "overwrite of unheld file must succeed: {:?}", w.model.error_message);
    let content = std::fs::read_to_string(&free).unwrap();
    assert_eq!(content, "new free", "unheld file must be overwritten");

    crate::policy::set_provider(None);
}

#[test]
fn bl2268_trash_selected_sets_error_for_retained_file_and_leaves_it() {
    use crate::batch2_harness::Win;

    let (dir, _fake) = setup();
    let retained = dir.path().join("contract.pdf");

    let mut w = Win::new(dir.path());
    w.select("contract.pdf");
    w.model.trash_selected();
    let err = w.model.error_message.clone().expect("trash of retained file must set error");
    assert!(err.contains("retention") && err.contains("Finance 7yr"), "trash refusal must name retention policy: {err}");
    assert!(retained.exists(), "retained file must still exist after refused trash");

    crate::policy::set_provider(None);
}