//! BL3014: tests for delete-to-trash, confirmation dialog animation, undo toast,
//! and restore. All tests use a temporary directory as the home Trash base so
//! they are hermetic and do not touch the real ~/.local/share/Trash.

use super::*;

/// Create a temp dir and override HOME so trash_base_dir() points there.
fn with_temp_trash<F: FnOnce(&std::path::Path)>(f: F) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let trash_dir = tmp.path().join(".local/share/Trash");
    std::fs::create_dir_all(trash_dir.join("files")).unwrap();
    std::fs::create_dir_all(trash_dir.join("info")).unwrap();
    // Override HOME for the duration of the test.
    let original_home = std::env::var("HOME").ok();
    unsafe {
        std::env::set_var("HOME", tmp.path());
    }
    f(tmp.path());
    // Restore HOME.
    unsafe {
        match original_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }
}

#[test]
fn bl3014_trash_single_file_creates_trash_and_info() {
    with_temp_trash(|tmp| {
        // Create a test photo.
        let photo_dir = tmp.join("photos");
        std::fs::create_dir_all(&photo_dir).unwrap();
        let photo = photo_dir.join("sunset.png");
        std::fs::write(&photo, b"fake-png-data").unwrap();

        let (trash_path, info_path) = trash_single_file(&photo).expect("trash should succeed");

        // Original is gone.
        assert!(!photo.exists(), "BL3014: original file must be removed after trash");
        // Trash file exists with same content.
        assert!(trash_path.exists(), "BL3014: trash file must exist");
        assert_eq!(
            std::fs::read(&trash_path).unwrap(),
            b"fake-png-data",
            "BL3014: trash file content must match original"
        );
        // .trashinfo exists and contains Path= pointing to original.
        assert!(info_path.exists(), "BL3014: .trashinfo must exist");
        let info = std::fs::read_to_string(&info_path).unwrap();
        assert!(
            info.contains("[Trash Info]"),
            "BL3014: .trashinfo must have header"
        );
        assert!(
            info.contains("Path="),
            "BL3014: .trashinfo must have Path= line"
        );
        assert!(
            info.contains("DeletionDate="),
            "BL3014: .trashinfo must have DeletionDate= line"
        );
        // Parse back the original path.
        let parsed = parse_trashinfo_original(&info_path)
            .expect("BL3014: must parse original path from .trashinfo");
        assert_eq!(parsed, photo, "BL3014: parsed path must match original");
    });
}

#[test]
fn bl3014_trash_two_photos_both_in_trash_with_valid_info() {
    with_temp_trash(|tmp| {
        let photo_dir = tmp.join("album");
        std::fs::create_dir_all(&photo_dir).unwrap();
        let p1 = photo_dir.join("a.png");
        let p2 = photo_dir.join("b.jpg");
        std::fs::write(&p1, b"data-a").unwrap();
        std::fs::write(&p2, b"data-b").unwrap();

        let (t1, i1) = trash_single_file(&p1).unwrap();
        let (t2, i2) = trash_single_file(&p2).unwrap();

        assert!(!p1.exists() && !p2.exists(), "BL3014: both originals removed");
        assert!(t1.exists() && t2.exists(), "BL3014: both trash files exist");
        assert!(i1.exists() && i2.exists(), "BL3014: both .trashinfo exist");

        // Validate .trashinfo content for both.
        for (info_path, orig) in [(&i1, &p1), (&i2, &p2)] {
            let parsed = parse_trashinfo_original(info_path)
                .expect("BL3014: must parse .trashinfo");
            assert_eq!(&parsed, orig, "BL3014: .trashinfo must point to correct original");
        }
    });
}

#[test]
fn bl3014_restore_returns_photo_to_original_location() {
    with_temp_trash(|tmp| {
        let photo_dir = tmp.join("restore-test");
        std::fs::create_dir_all(&photo_dir).unwrap();
        let photo = photo_dir.join("flower.png");
        std::fs::write(&photo, b"flower-data").unwrap();

        let (trash_path, info_path) = trash_single_file(&photo).unwrap();
        assert!(!photo.exists());

        let item = TrashedPhoto {
            original_path: photo.clone(),
            trash_path,
            info_path,
        };
        restore_trashed(&item).expect("BL3014: restore must succeed");

        assert!(photo.exists(), "BL3014: photo must be restored to original location");
        assert_eq!(
            std::fs::read(&photo).unwrap(),
            b"flower-data",
            "BL3014: restored content must match"
        );
        assert!(!item.trash_path.exists(), "BL3014: trash file removed after restore");
        assert!(!item.info_path.exists(), "BL3014: .trashinfo removed after restore");
    });
}

#[test]
fn bl3014_delete_confirm_anim_ms_is_360() {
    assert_eq!(
        DELETE_CONFIRM_ANIM_MS, 360,
        "BL3014: confirmation dialog enter animation must be 360 ms (slow token)"
    );
}

#[test]
fn bl3014_undo_toast_lifetime_is_5000ms() {
    assert_eq!(
        UNDO_TOAST_LIFETIME_MS, 5000,
        "BL3014: undo toast must be visible for 5 seconds"
    );
}

#[test]
fn bl3014_undo_toast_dismiss_is_80ms() {
    assert_eq!(
        UNDO_TOAST_DISMISS_MS, 80,
        "BL3014: undo toast dismiss must be 80 ms (instant token)"
    );
}

#[test]
fn bl3014_dialog_state_entering_is_visible() {
    let s = DeleteDialogState::Entering { elapsed_ms: 100 };
    assert!(s.is_visible(), "BL3014: entering dialog must be visible");
}

#[test]
fn bl3014_dialog_state_hidden_not_visible() {
    let s = DeleteDialogState::Hidden;
    assert!(!s.is_visible(), "BL3014: hidden dialog must not be visible");
}

#[test]
fn bl3014_undo_toast_visible_within_lifetime() {
    let s = UndoToastState::Visible { elapsed_ms: 4999 };
    assert!(s.is_visible(), "BL3014: toast at 4999 ms must be visible");
}

#[test]
fn bl3014_undo_toast_expired_after_lifetime() {
    let s = UndoToastState::Visible { elapsed_ms: 5000 };
    assert!(!s.is_visible(), "BL3014: toast at 5000 ms must not be visible");
}

#[test]
fn bl3014_undo_toast_dismissing_within_duration() {
    let s = UndoToastState::Dismissing { elapsed_ms: 79 };
    assert!(s.is_visible(), "BL3014: dismissing toast at 79 ms must still be visible");
}

#[test]
fn bl3014_undo_toast_dismissed_after_duration() {
    let s = UndoToastState::Dismissing { elapsed_ms: 80 };
    assert!(!s.is_visible(), "BL3014: dismissing toast at 80 ms must not be visible");
}

#[test]
fn bl3014_percent_encode_decode_roundtrip() {
    let path = "/home/user/Photos/my picture (1).png";
    let encoded = percent_encode_path(path);
    let decoded = percent_decode(&encoded);
    assert_eq!(decoded, path, "BL3014: encode/decode must roundtrip");
}

#[test]
fn bl3014_trash_handles_name_collision() {
    with_temp_trash(|tmp| {
        let photo_dir = tmp.join("collision-test");
        std::fs::create_dir_all(&photo_dir).unwrap();
        let p1 = photo_dir.join("dup.png");
        let p2 = photo_dir.join("dup.png"); // same name, will be recreated
        std::fs::write(&p1, b"first").unwrap();

        let (_t1, _i1) = trash_single_file(&p1).unwrap();

        // Recreate with same name.
        std::fs::write(&p2, b"second").unwrap();
        let (t2, i2) = trash_single_file(&p2).unwrap();

        assert!(t2.exists(), "BL3014: second trash file must exist despite name collision");
        assert!(i2.exists(), "BL3014: second .trashinfo must exist despite name collision");
        assert_eq!(
            std::fs::read(&t2).unwrap(),
            b"second",
            "BL3014: second trash file has correct content"
        );
    });
}