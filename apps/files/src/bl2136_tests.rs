/// BL2136: Real undo after move across windows.
///
/// Ctrl+Z after a real move between two Files windows restores the file in place,
/// refuses honestly when the destination changed, and explains the limit for remote providers.
use super::*;
use crate::model::{FileModel, UndoAction};
use std::path::Path;

fn model_at(path: &Path) -> FileModel {
    let mut m = FileModel::new();
    m.navigate_to(path.to_str().unwrap());
    m
}

fn select_by_name(model: &mut FileModel, name: &str) {
    let idx = model
        .entries()
        .iter()
        .position(|e| e.name == name)
        .unwrap_or_else(|| panic!("entry '{name}' not found"));
    model.select_index(idx);
}

/// BL2136 part 1: Ctrl+Z after a real move between two Files windows restores the file in place.
/// Uses a single model navigating between source and destination to simulate cross-window move
/// (the OS clipboard is shared between windows; in tests one model carries the clipboard state).
#[test]
fn bl2136_undo_after_cross_window_move_restores_file() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("window_a");
    let dst_dir = dir.path().join("window_b");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    let file = src_dir.join("report.txt");
    std::fs::write(&file, "quarterly data").unwrap();

    // Navigate to source, select the file, cut it.
    let mut m = model_at(&src_dir);
    select_by_name(&mut m, "report.txt");
    m.cut_selected();

    // Navigate to destination and paste (real move).
    m.navigate_to(dst_dir.to_str().unwrap());
    m.paste();

    assert!(dst_dir.join("report.txt").exists(), "file must exist at destination after move");
    assert!(!file.exists(), "file must not exist at source after move");

    // Undo the move.
    assert!(m.undo(), "undo must succeed");
    assert!(file.exists(), "BL2136: file must be restored at source after undo");
    assert!(!dst_dir.join("report.txt").exists(), "BL2136: file must not remain at destination after undo");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "quarterly data");
}

/// BL2136 part 2: undo refuses honestly when the source location is occupied, with nothing altered.
#[test]
fn bl2136_undo_refuses_when_destination_changed() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("a");
    let dst_dir = dir.path().join("b");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    let file = src_dir.join("notes.md");
    std::fs::write(&file, "original").unwrap();

    // Move the file from A to B.
    let mut m = model_at(&src_dir);
    select_by_name(&mut m, "notes.md");
    m.cut_selected();
    m.navigate_to(dst_dir.to_str().unwrap());
    m.paste();
    assert!(dst_dir.join("notes.md").exists(), "file must exist at destination after move");

    // Put something at the original source location so undo cannot restore there.
    std::fs::write(&file, "something else took this spot").unwrap();

    // Undo must refuse with a named error and leave both files untouched.
    assert!(!m.undo(), "BL2136: undo must refuse when source location is occupied");
    assert!(
        m.error_message.as_deref().unwrap_or("").contains("already exists where it came from"),
        "BL2136: refusal must name the reason, got {:?}",
        m.error_message
    );
    // Nothing altered: destination still has the moved content, source still has the blocker.
    assert!(dst_dir.join("notes.md").exists(), "destination file must remain after refused undo");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "something else took this spot");
}

/// BL2136 part 3: an SFTP fixture shows the limit text for remote providers.
/// Remote providers without atomic_move cannot reliably undo a move because the
/// operation used copy-verify-delete and the original may have changed.
#[test]
fn bl2136_sftp_fixture_shows_undo_limit_text() {
    let dir = tempfile::tempdir().unwrap();
    // Simulate an SFTP mount path that capabilities::detect classifies as SFTP.
    let sftp_dir = dir.path().join("gvfs").join("sftp:host=example.com,user=me");
    std::fs::create_dir_all(&sftp_dir).unwrap();
    let file = sftp_dir.join("remote.txt");
    std::fs::write(&file, "data").unwrap();

    let mut m = model_at(&sftp_dir);
    // Verify the path is detected as SFTP (the capability check depends on this).
    let kind = crate::capabilities::detect(&sftp_dir);
    assert_eq!(kind.label(), "this SFTP location", "BL2136: fixture path must be detected as SFTP");

    // Push a synthetic Move undo entry (simulating a completed move on this provider).
    let dest = sftp_dir.join("moved.txt");
    std::fs::rename(&file, &dest).unwrap();
    m.push_undo(UndoAction::Move {
        source: file.clone(),
        destination: dest.clone(),
    });

    // Undo must refuse with the SFTP limit text and restore the undo entry.
    assert!(!m.undo(), "BL2136: undo on SFTP must refuse");
    let msg = m.error_message.as_deref().expect("BL2136: error_message must be set on refusal");
    assert!(
        msg.contains("this SFTP location") && msg.contains("copy-verify-delete"),
        "BL2136: SFTP refusal must name the provider and explain the limit, got: {msg}"
    );
    // The undo entry must be preserved so the user can retry or dismiss.
    assert_eq!(m.undo_stack_len(), 1, "BL2136: undo entry must be re-pushed after refusal");
    // Files unchanged.
    assert!(dest.exists(), "destination must still exist after refused undo");
    assert!(!file.exists(), "source must not be recreated after refused undo");
}