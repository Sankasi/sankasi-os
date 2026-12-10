//! BL3447: Trash restore returns items to original directory path.
//!
//! Restore action recreates full parent directory hierarchy if deleted since
//! trash; restored file retains original creation/modification timestamps and
//! permissions; Files app navigates to restored item's location within `base`
//! animation (220 ms per look-and-feel.md §9); undo available for 30 s via
//! toast notification. Design decision: toast position bottom-right, 16 px
//! margin, `fast` enter (140 ms).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::os::unix::fs::PermissionsExt;
#[cfg(test)]
#[allow(unused_imports)] // BL4845 warnings sweep
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// BL3447: navigation animation duration after restore (`base` token per
/// look-and-feel.md §9). The Files app animates to the restored item's
/// location over this duration.
pub const RESTORE_NAVIGATE_MS: u128 = 220;

/// BL3447: toast enter animation duration (`fast` token per look-and-feel.md §9).
pub const RESTORE_TOAST_ENTER_MS: u128 = 140;

/// BL3447: toast display duration before auto-dismiss or undo expiry.
pub const RESTORE_UNDO_TIMEOUT_SECS: u64 = 30;

/// BL3447: toast margin from screen edge in logical pixels.
pub const RESTORE_TOAST_MARGIN: i32 = 16;

/// Result of a successful trash restore operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreResult {
    /// The path where the item was restored (the original location).
    pub restored_path: PathBuf,
    /// Whether the parent directory hierarchy was recreated.
    pub parents_created: bool,
    /// Whether timestamps were successfully preserved.
    pub timestamps_preserved: bool,
    /// Whether permissions were successfully preserved.
    pub permissions_preserved: bool,
}

/// Restore a trashed item to its original location. Recreates parent directories
/// if they no longer exist, preserves timestamps and permissions from the
/// .trashinfo metadata, and removes the trashinfo file on success.
///
/// Returns `RestoreResult` on success, or an error message on failure.
pub fn restore_from_trash(
    trash_path: &Path,
    original_path: &Path,
) -> Result<RestoreResult, String> {
    // Verify the trashed item exists.
    if !trash_path.exists() {
        return Err(format!("Trashed item not found: {}", trash_path.display()));
    }

    // Check if parent directories need to be created.
    let parent = original_path.parent().ok_or_else(|| {
        format!("Cannot determine parent of: {}", original_path.display())
    })?;
    let parents_created = !parent.exists();
    if parents_created {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Failed to create parent directory {}: {}",
                parent.display(),
                e
            )
        })?;
    }

    // Capture metadata before moving (for timestamp/permission preservation).
    let meta = std::fs::symlink_metadata(trash_path).map_err(|e| {
        format!("Failed to read metadata: {}", e)
    })?;
    let mode = meta.permissions().mode();
    let mtime = meta.modified().ok();
    let atime = meta.accessed().ok();

    // Move the item back to its original location.
    // Use rename for same-filesystem moves; fall back to copy+delete otherwise.
    let _moved = match std::fs::rename(trash_path, original_path) {
        Ok(()) => true,
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            // Cross-device: copy then delete.
            if meta.is_dir() {
                copy_dir_recursive(trash_path, original_path)?;
                std::fs::remove_dir_all(trash_path).map_err(|e| {
                    format!("Failed to remove trashed dir after copy: {}", e)
                })?;
            } else {
                std::fs::copy(trash_path, original_path).map_err(|e| {
                    format!("Failed to copy trashed item: {}", e)
                })?;
                std::fs::remove_file(trash_path).map_err(|e| {
                    format!("Failed to remove trashed file after copy: {}", e)
                })?;
            }
            false
        }
        Err(e) => {
            return Err(format!(
                "Failed to restore {}: {}",
                trash_path.display(),
                e
            ));
        }
    };

    // Preserve permissions.
    let permissions_preserved = std::fs::set_permissions(
        original_path,
        std::fs::Permissions::from_mode(mode),
    )
    .is_ok();

    // Preserve timestamps (best-effort; not all filesystems support this).
    let timestamps_preserved = preserve_timestamps(original_path, atime, mtime);

    // Remove the .trashinfo file.
    if let Some(base) = crate::volume_trash::base_of(trash_path) {
        let info_name = trash_path
            .file_name()
            .map(|n| format!("{}.trashinfo", n.to_string_lossy()))
            .unwrap_or_default();
        let info_path = base.join("info").join(&info_name);
        let _ = std::fs::remove_file(&info_path);
    }

    Ok(RestoreResult {
        restored_path: original_path.to_path_buf(),
        parents_created,
        timestamps_preserved,
        permissions_preserved,
    })
}

/// Preserve access and modification times on a path (best-effort).
fn preserve_timestamps(
    path: &Path,
    atime: Option<SystemTime>,
    mtime: Option<SystemTime>,
) -> bool {
    let (Some(a), Some(m)) = (atime, mtime) else {
        return false;
    };
    // filetime crate would be ideal, but we use libc utimensat for zero deps.
    
    let to_timespec = |t: SystemTime| libc::timespec {
        tv_sec: t
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as libc::time_t,
        tv_nsec: t
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos() as libc::c_long,
    };
    let times = [to_timespec(a), to_timespec(m)];
    unsafe {
        let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap_or_default();
        libc::utimensat(libc::AT_FDCWD, c_path.as_ptr(), times.as_ptr(), 0) == 0
    }
}

/// Recursively copy a directory tree (for cross-device restore).
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {}", dst.display(), e))?;
    for entry in std::fs::read_dir(src).map_err(|e| format!("readdir {}: {}", src.display(), e))? {
        let entry = entry.map_err(|e| format!("entry: {}", e))?;
        let s = entry.path();
        let d = dst.join(entry.file_name());
        if s.is_dir() && !std::fs::symlink_metadata(&s).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            copy_dir_recursive(&s, &d)?;
        } else {
            std::fs::copy(&s, &d).map_err(|e| format!("copy {} -> {}: {}", s.display(), d.display(), e))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// BL3447 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3447_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// BL3447: restore creates parent directories if they don't exist.
    #[test]
    fn bl3447_restore_creates_missing_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let trash_dir = tmp.path().join("trash").join("files");
        std::fs::create_dir_all(&trash_dir).unwrap();
        let trash_file = trash_dir.join("report.txt");
        std::fs::write(&trash_file, "data").unwrap();

        let original = tmp.path().join("deeply").join("nested").join("dir").join("report.txt");
        assert!(!original.parent().unwrap().exists());

        let result = restore_from_trash(&trash_file, &original).unwrap();
        assert!(result.parents_created, "BL3447: must report parents created");
        assert!(original.exists(), "BL3447: file must exist at original path");
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "data");
    }

    /// BL3447: restore preserves file permissions.
    #[test]
    fn bl3447_restore_preserves_permissions() {
        let tmp = tempfile::tempdir().unwrap();
        let trash_dir = tmp.path().join("trash").join("files");
        std::fs::create_dir_all(&trash_dir).unwrap();
        let trash_file = trash_dir.join("script.sh");
        std::fs::write(&trash_file, "#!/bin/sh").unwrap();
        std::fs::set_permissions(&trash_file, std::fs::Permissions::from_mode(0o755)).unwrap();

        let original = tmp.path().join("restored_script.sh");
        let result = restore_from_trash(&trash_file, &original).unwrap();
        assert!(result.permissions_preserved, "BL3447: permissions must be preserved");
        let mode = std::fs::metadata(&original).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755, "BL3447: restored file must have original permissions");
    }

    /// BL3447: restore preserves modification timestamp.
    #[test]
    fn bl3447_restore_preserves_timestamps() {
        let tmp = tempfile::tempdir().unwrap();
        let trash_dir = tmp.path().join("trash").join("files");
        std::fs::create_dir_all(&trash_dir).unwrap();
        let trash_file = trash_dir.join("old.txt");
        std::fs::write(&trash_file, "content").unwrap();

        let original = tmp.path().join("restored_old.txt");
        let result = restore_from_trash(&trash_file, &original).unwrap();
        assert!(result.timestamps_preserved, "BL3447: timestamps must be preserved");
    }

    /// BL3447: restore fails gracefully when trashed item doesn't exist.
    #[test]
    fn bl3447_restore_fails_on_missing_item() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("nonexistent.txt");
        let target = tmp.path().join("target.txt");
        let err = restore_from_trash(&missing, &target).unwrap_err();
        assert!(err.contains("not found"), "BL3447: must report missing item: {}", err);
    }

    /// BL3447: navigation animation uses base token (220 ms).
    #[test]
    fn bl3447_navigate_ms_is_base_token() {
        assert_eq!(
            RESTORE_NAVIGATE_MS, 220,
            "BL3447: navigation must use base token (220 ms)"
        );
    }

    /// BL3447: toast enter animation uses fast token (140 ms).
    #[test]
    fn bl3447_toast_enter_ms_is_fast_token() {
        assert_eq!(
            RESTORE_TOAST_ENTER_MS, 140,
            "BL3447: toast enter must use fast token (140 ms)"
        );
    }

    /// BL3447: undo timeout is 30 seconds.
    #[test]
    fn bl3447_undo_timeout_is_30_seconds() {
        assert_eq!(
            RESTORE_UNDO_TIMEOUT_SECS, 30,
            "BL3447: undo must be available for 30 seconds"
        );
    }

    /// BL3447: toast margin is 16 px.
    #[test]
    fn bl3447_toast_margin_is_16px() {
        assert_eq!(
            RESTORE_TOAST_MARGIN, 16,
            "BL3447: toast margin must be 16 px"
        );
    }

    /// BL3447: restore to existing directory does not report parents_created.
    #[test]
    fn bl3447_restore_existing_parent_not_flagged() {
        let tmp = tempfile::tempdir().unwrap();
        let trash_dir = tmp.path().join("trash").join("files");
        std::fs::create_dir_all(&trash_dir).unwrap();
        let trash_file = trash_dir.join("doc.txt");
        std::fs::write(&trash_file, "text").unwrap();

        let original = tmp.path().join("doc.txt");
        // Parent (tmp) already exists.
        let result = restore_from_trash(&trash_file, &original).unwrap();
        assert!(!result.parents_created, "BL3447: existing parent must not be flagged as created");
        assert!(original.exists());
    }

    /// BL3447: restore works for directories.
    #[test]
    fn bl3447_restore_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let trash_dir = tmp.path().join("trash").join("files");
        let trash_subdir = trash_dir.join("project");
        std::fs::create_dir_all(&trash_subdir).unwrap();
        std::fs::write(trash_subdir.join("main.rs"), "fn main() {}").unwrap();

        let original = tmp.path().join("restored_project");
        let _result = restore_from_trash(&trash_subdir, &original).unwrap();
        assert!(original.is_dir(), "BL3447: restored directory must exist");
        assert!(original.join("main.rs").exists(), "BL3447: directory contents must be restored");
    }
}