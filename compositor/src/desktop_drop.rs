//! BL2772: Drag files to desktop surface.
//!
//! Dragging a file from Files onto the desktop copies it to `~/Desktop/`
//! (not move) with a "Copy to Desktop" drag cursor label. Dropping on an
//! existing file prompts Replace/Skip/Rename. The desktop refreshes within
//! one frame. When desktop icons are disabled (`show_icons == false`),
//! drops are rejected with a "not allowed" cursor and no file copy.
//!
//! Design decision: copy semantics match macOS Finder; reject when icons
//! off to prevent invisible file accumulation.

use std::path::{Path, PathBuf};

/// Drag cursor label shown while hovering over the desktop.
pub const COPY_CURSOR_LABEL: &str = "Copy to Desktop";

/// Conflict resolution choices when dropping onto an existing file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictAction {
    /// Overwrite the existing file.
    Replace,
    /// Do nothing; leave both files as-is.
    Skip,
    /// Rename the incoming file to avoid collision.
    Rename,
}

impl ConflictAction {
    /// All options in display order for the prompt dialog.
    pub const ALL: [ConflictAction; 3] = [
        ConflictAction::Replace,
        ConflictAction::Skip,
        ConflictAction::Rename,
    ];

    /// Human-readable label for the conflict prompt.
    pub fn label(&self) -> &'static str {
        match self {
            ConflictAction::Replace => "Replace",
            ConflictAction::Skip => "Skip",
            ConflictAction::Rename => "Rename",
        }
    }
}

/// Result of evaluating a drop operation on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropResult {
    /// Icons are disabled; drop rejected.
    Rejected,
    /// No conflict; file can be copied directly.
    CopyDirect { source: PathBuf, dest: PathBuf },
    /// Destination exists; user must choose a conflict action.
    Conflict {
        source: PathBuf,
        dest: PathBuf,
        existing_name: String,
    },
    /// File was copied successfully (post-action).
    Copied { dest: PathBuf },
    /// User chose Skip; no action taken.
    Skipped,
    /// File was renamed to avoid conflict (post-action).
    Renamed { original: PathBuf, new_name: String, dest: PathBuf },
}

/// Compute the destination path for a file dropped onto the desktop.
/// Returns `~/Desktop/<filename>`.
pub fn desktop_dest_for(source: &Path) -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/root"));
    let filename = source.file_name().unwrap_or_default();
    home.join("Desktop").join(filename)
}

/// Evaluate whether a drop should proceed, given the current icons state
/// and whether the destination already exists.
pub fn evaluate_drop(
    source: &Path,
    icons_enabled: bool,
    dest_exists: bool,
) -> DropResult {
    if !icons_enabled {
        return DropResult::Rejected;
    }
    let dest = desktop_dest_for(source);
    if dest_exists {
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        DropResult::Conflict {
            source: source.to_path_buf(),
            dest,
            existing_name: name,
        }
    } else {
        DropResult::CopyDirect {
            source: source.to_path_buf(),
            dest,
        }
    }
}

/// Generate a non-conflicting filename by appending " (N)" before the extension.
/// E.g., "report.pdf" → "report (1).pdf" → "report (2).pdf".
pub fn unique_name(base_name: &str, exists: impl Fn(&str) -> bool) -> String {
    let stem = Path::new(base_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| base_name.to_string());
    let ext = Path::new(base_name)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    let mut n = 1u32;
    loop {
        let candidate = format!("{stem} ({n}){ext}");
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
        if n > 9999 {
            // Safety valve: extremely unlikely to hit.
            return format!("{stem} ({n}){ext}");
        }
    }
}

/// Execute a conflict resolution action. Returns the resulting DropResult.
/// `copy_fn` performs the actual file copy; `exists_fn` checks if a name is taken.
pub fn resolve_conflict(
    source: &Path,
    dest: &Path,
    action: ConflictAction,
    mut copy_fn: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    exists_fn: impl Fn(&Path) -> bool,
) -> DropResult {
    match action {
        ConflictAction::Replace => match copy_fn(source, dest) {
            Ok(()) => DropResult::Copied {
                dest: dest.to_path_buf(),
            },
            Err(_) => DropResult::Skipped, // treat copy failure as skip
        },
        ConflictAction::Skip => DropResult::Skipped,
        ConflictAction::Rename => {
            let base = dest
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".to_string());
            let new_name = unique_name(&base, |name| {
                let candidate = dest.parent().unwrap_or(Path::new("/")).join(name);
                exists_fn(&candidate)
            });
            let new_dest = dest.parent().unwrap_or(Path::new("/")).join(&new_name);
            match copy_fn(source, &new_dest) {
                Ok(()) => DropResult::Renamed {
                    original: dest.to_path_buf(),
                    new_name,
                    dest: new_dest,
                },
                Err(_) => DropResult::Skipped,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2772_tests {
    use super::*;

    #[test]
    fn bl2772_copy_cursor_label_matches_spec() {
        assert_eq!(
            COPY_CURSOR_LABEL, "Copy to Desktop",
            "BL2772: drag cursor label must be 'Copy to Desktop'"
        );
    }

    #[test]
    fn bl2772_conflict_actions_have_three_options() {
        assert_eq!(
            ConflictAction::ALL.len(),
            3,
            "BL2772: must have 3 conflict actions"
        );
        assert_eq!(ConflictAction::ALL[0], ConflictAction::Replace);
        assert_eq!(ConflictAction::ALL[1], ConflictAction::Skip);
        assert_eq!(ConflictAction::ALL[2], ConflictAction::Rename);
    }

    #[test]
    fn bl2772_conflict_labels_are_human_readable() {
        assert_eq!(ConflictAction::Replace.label(), "Replace");
        assert_eq!(ConflictAction::Skip.label(), "Skip");
        assert_eq!(ConflictAction::Rename.label(), "Rename");
    }

    #[test]
    fn bl2772_drop_rejected_when_icons_disabled() {
        let src = Path::new("/tmp/test.txt");
        let result = evaluate_drop(src, false, false);
        assert_eq!(
            result,
            DropResult::Rejected,
            "BL2772: drop must be rejected when icons are disabled"
        );
    }

    #[test]
    fn bl2772_drop_rejected_even_when_no_conflict_and_icons_off() {
        let src = Path::new("/tmp/test.txt");
        let result = evaluate_drop(src, false, true);
        assert_eq!(
            result,
            DropResult::Rejected,
            "BL2772: drop must be rejected regardless of conflict when icons off"
        );
    }

    #[test]
    fn bl2772_copy_direct_when_icons_enabled_and_no_conflict() {
        let src = Path::new("/tmp/report.pdf");
        let result = evaluate_drop(src, true, false);
        match result {
            DropResult::CopyDirect { source, dest } => {
                assert_eq!(source, PathBuf::from("/tmp/report.pdf"));
                assert!(
                    dest.ends_with("Desktop/report.pdf"),
                    "BL2772: dest must be ~/Desktop/report.pdf, got {:?}",
                    dest
                );
            }
            other => panic!("BL2772: expected CopyDirect, got {:?}", other),
        }
    }

    #[test]
    fn bl2772_conflict_returned_when_dest_exists() {
        let src = Path::new("/tmp/report.pdf");
        let result = evaluate_drop(src, true, true);
        match result {
            DropResult::Conflict {
                source,
                existing_name,
                ..
            } => {
                assert_eq!(source, PathBuf::from("/tmp/report.pdf"));
                assert_eq!(existing_name, "report.pdf");
            }
            other => panic!("BL2772: expected Conflict, got {:?}", other),
        }
    }

    #[test]
    fn bl2772_unique_name_appends_counter_before_extension() {
        let taken = |name: &str| matches!(name, "report.pdf" | "report (1).pdf" | "report (2).pdf");
        assert_eq!(unique_name("report.pdf", taken), "report (3).pdf");
    }

    #[test]
    fn bl2772_unique_name_handles_no_extension() {
        let taken = |name: &str| matches!(name, "README" | "README (1)");
        assert_eq!(unique_name("README", taken), "README (2)");
    }

    #[test]
    fn bl2772_unique_name_first_available_when_none_taken() {
        let taken = |_name: &str| false;
        assert_eq!(unique_name("file.txt", taken), "file (1).txt");
    }

    #[test]
    fn bl2772_resolve_replace_copies_over_existing() {
        let src = Path::new("/tmp/a.txt");
        let dest = Path::new("/tmp/Desktop/a.txt");
        let mut copied = false;
        let result = resolve_conflict(
            src,
            dest,
            ConflictAction::Replace,
            |_, _| {
                copied = true;
                Ok(())
            },
            |_| true,
        );
        assert!(copied, "BL2772: Replace must invoke copy function");
        assert_eq!(
            result,
            DropResult::Copied {
                dest: dest.to_path_buf()
            }
        );
    }

    #[test]
    fn bl2772_resolve_skip_does_not_copy() {
        let src = Path::new("/tmp/a.txt");
        let dest = Path::new("/tmp/Desktop/a.txt");
        let mut copied = false;
        let result = resolve_conflict(
            src,
            dest,
            ConflictAction::Skip,
            |_, _| {
                copied = true;
                Ok(())
            },
            |_| true,
        );
        assert!(!copied, "BL2772: Skip must not invoke copy function");
        assert_eq!(result, DropResult::Skipped);
    }

    #[test]
    fn bl2772_resolve_rename_creates_unique_dest() {
        let src = Path::new("/tmp/a.txt");
        let dest = Path::new("/tmp/Desktop/a.txt");
        let mut copy_dest = None;
        let result = resolve_conflict(
            src,
            dest,
            ConflictAction::Rename,
            |_, d| {
                copy_dest = Some(d.to_path_buf());
                Ok(())
            },
            |p| p == Path::new("/tmp/Desktop/a.txt"),
        );
        match result {
            DropResult::Renamed { new_name, dest, .. } => {
                assert_eq!(new_name, "a (1).txt", "BL2772: renamed file must have unique name");
                assert_eq!(dest, PathBuf::from("/tmp/Desktop/a (1).txt"));
                assert_eq!(copy_dest, Some(PathBuf::from("/tmp/Desktop/a (1).txt")));
            }
            other => panic!("BL2772: expected Renamed, got {:?}", other),
        }
    }

    #[test]
    fn bl2772_desktop_dest_uses_home_desktop_directory() {
        let src = Path::new("/home/user/Downloads/photo.jpg");
        let dest = desktop_dest_for(src);
        assert!(
            dest.ends_with("Desktop/photo.jpg"),
            "BL2772: dest must be under ~/Desktop/, got {:?}",
            dest
        );
    }
}