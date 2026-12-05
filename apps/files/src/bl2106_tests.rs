//! BL2106: the Files workflow templates are wired into the UI via the command
//! registry and the Tools menu. Each command is enabled only for a valid
//! selection and opens its prompt before running.

use crate::commands::{Facts, Id};

/// BL2106: the command registry offers all three workflow commands.
#[test]
fn bl2106_workflow_commands_exist_in_registry() {
    let ids: Vec<Id> = Id::ALL.to_vec();
    assert!(ids.contains(&Id::CompressEncryptSend), "BL2106: CompressEncryptSend must be in the command registry");
    assert!(ids.contains(&Id::BackupFolders), "BL2106: BackupFolders must be in the command registry");
    assert!(ids.contains(&Id::OpenEncryptedArchive), "BL2106: OpenEncryptedArchive must be in the command registry");
}

/// BL2106: CompressEncryptSend is enabled only when at least one item is selected.
#[test]
fn bl2106_compress_encrypt_send_enabled_for_selection() {
    let no_sel = Facts { count: 0, dirs: 0, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::CompressEncryptSend.enabled(&no_sel).is_err(), "BL2106: CompressEncryptSend must be disabled with no selection");

    let has_sel = Facts { count: 2, dirs: 1, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::CompressEncryptSend.enabled(&has_sel).is_ok(), "BL2106: CompressEncryptSend must be enabled with a selection");
}

/// BL2106: BackupFolders is enabled only when at least one folder is selected.
#[test]
fn bl2106_backup_folders_enabled_for_folder_selection() {
    let files_only = Facts { count: 2, dirs: 0, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::BackupFolders.enabled(&files_only).is_err(), "BL2106: BackupFolders must be disabled when no folders are selected");

    let has_folder = Facts { count: 1, dirs: 1, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::BackupFolders.enabled(&has_folder).is_ok(), "BL2106: BackupFolders must be enabled when a folder is selected");
}

/// BL2106: OpenEncryptedArchive is enabled only for exactly one non-directory file.
#[test]
fn bl2106_open_encrypted_archive_enabled_for_single_file() {
    let no_sel = Facts { count: 0, dirs: 0, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::OpenEncryptedArchive.enabled(&no_sel).is_err(), "BL2106: OpenEncryptedArchive must be disabled with no selection");

    let two_files = Facts { count: 2, dirs: 0, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::OpenEncryptedArchive.enabled(&two_files).is_err(), "BL2106: OpenEncryptedArchive must be disabled with two files");

    let one_dir = Facts { count: 1, dirs: 1, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::OpenEncryptedArchive.enabled(&one_dir).is_err(), "BL2106: OpenEncryptedArchive must be disabled for a directory");

    let one_file = Facts { count: 1, dirs: 0, entries: 5, clipboard: false, can_undo: false, archive: false };
    assert!(Id::OpenEncryptedArchive.enabled(&one_file).is_ok(), "BL2106: OpenEncryptedArchive must be enabled for exactly one file");
}

/// BL2106: the Tools menu includes all three workflow commands.
#[test]
fn bl2106_tools_menu_contains_workflow_commands() {
    let menu = crate::batch4::app_menu();
    let tools = menu.iter().find(|g| g.title == "Tools").expect("BL2106: Tools menu group must exist");
    let labels: Vec<&str> = tools.items.iter().map(|i| i.label).collect();
    assert!(labels.contains(&"Compress, encrypt and send"), "BL2106: Tools menu must contain Compress, encrypt and send");
    assert!(labels.contains(&"Back up folders"), "BL2106: Tools menu must contain Back up folders");
    assert!(labels.contains(&"Open encrypted archive"), "BL2106: Tools menu must contain Open encrypted archive");
}
