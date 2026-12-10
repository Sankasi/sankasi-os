//! BL2661: Open/Save dialog state for the text editor.
//!
//! - Open dialog filters to text/plain by default and remembers last directory per session.
//! - Save As shows overwrite confirmation with file size and mtime when target exists.
//! - Recent files list capped at 10 entries.
//! - Dialog dimensions: 520 × 400 px (logical).
//! - Overwrite confirmation uses material.popover glass per depth-text-glass-rev1.md §2.1.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Maximum number of recent files tracked per session.
pub const RECENT_FILES_CAP: usize = 10;

/// Dialog dimensions in logical pixels.
pub const DIALOG_WIDTH: u32 = 520;
pub const DIALOG_HEIGHT: u32 = 400;

/// Metadata about an existing file shown in the overwrite confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverwriteMeta {
    /// File size in bytes.
    pub size_bytes: u64,
    /// Last modification time.
    pub modified: SystemTime,
    /// Human-readable size string (e.g., "1.2 KB").
    pub size_display: String,
    /// Human-readable mtime string (e.g., "2024-11-30 14:23").
    pub mtime_display: String,
}

/// Gather overwrite metadata for an existing file. Returns None if the path
/// does not exist or metadata cannot be read.
pub fn overwrite_meta(path: &Path) -> Option<OverwriteMeta> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let size_bytes = meta.len();
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Some(OverwriteMeta {
        size_bytes,
        modified,
        size_display: format_size(size_bytes),
        mtime_display: format_mtime(modified),
    })
}

/// Format a byte count as a human-readable size string.
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// Format a SystemTime as a human-readable date-time string.
pub fn format_mtime(t: SystemTime) -> String {
    let duration = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();
    // Simple UTC formatting without chrono dependency.
    let days = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let minutes = (time_secs % 3600) / 60;

    // Days since epoch to Y-M-D (simplified Gregorian).
    let (y, m, d) = days_to_ymd(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, hours, minutes)
}

/// Convert days since Unix epoch to (year, month, day).
fn days_to_ymd(days: u64) -> (i64, u32, u32) {
    // Algorithm from Howard Hinnant.
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

/// Session-scoped state for the open/save dialog.
#[derive(Debug, Clone)]
pub struct DialogState {
    /// Last directory used in the open/save dialog (per session).
    pub last_directory: Option<PathBuf>,
    /// Recently opened/saved files (most recent first, capped at RECENT_FILES_CAP).
    pub recent_files: Vec<PathBuf>,
}

impl DialogState {
    pub fn new() -> Self {
        Self {
            last_directory: None,
            recent_files: Vec::new(),
        }
    }

    /// Record a file access (open or save), updating last directory and recent list.
    pub fn record_access(&mut self, path: &Path) {
        // Update last directory.
        if let Some(parent) = path.parent() {
            self.last_directory = Some(parent.to_path_buf());
        }

        // Update recent files list (deduplicate, most recent first, capped).
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(RECENT_FILES_CAP);
    }

    /// The default directory for the open dialog: last used, or current directory.
    pub fn default_open_directory(&self) -> PathBuf {
        self.last_directory
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")))
    }
}

/// Check whether a path matches the text/plain filter for the open dialog.
/// Accepts common text file extensions and files without extension.
pub fn is_text_file(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(
            ext.to_lowercase().as_str(),
            "txt" | "md" | "rs" | "py" | "js" | "ts" | "json" | "yaml" | "yml"
                | "toml" | "xml" | "html" | "css" | "sh" | "bash" | "zsh"
                | "c" | "cpp" | "h" | "hpp" | "java" | "go" | "rb" | "pl"
                | "lua" | "sql" | "csv" | "log" | "conf" | "cfg" | "ini"
                | "makefile" | "dockerfile" | "gitignore" | "env"
        ),
        // Files without extension are accepted (could be scripts, config, etc.)
        None => true,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2661_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn bl2661_overwrite_meta_returns_correct_size_and_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("existing.txt");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"hello world").unwrap(); // 11 bytes
        drop(f);

        let meta = overwrite_meta(&path).expect("BL2661: must return metadata for existing file");
        assert_eq!(meta.size_bytes, 11, "BL2661: size must match written content");
        assert_eq!(meta.size_display, "11 B", "BL2661: size display must be correct");
        assert!(!meta.mtime_display.is_empty(), "BL2661: mtime display must not be empty");
        assert!(meta.mtime_display.contains("-"), "BL2661: mtime must contain date separator");
    }

    #[test]
    fn bl2661_overwrite_meta_returns_none_for_nonexistent() {
        let meta = overwrite_meta(Path::new("/no/such/file/bl2661.txt"));
        assert!(meta.is_none(), "BL2661: nonexistent file must return None");
    }

    #[test]
    fn bl2661_overwrite_meta_returns_none_for_directory() {
        let dir = tempfile::tempdir().unwrap();
        let meta = overwrite_meta(dir.path());
        assert!(meta.is_none(), "BL2661: directory must return None");
    }

    #[test]
    fn bl2661_format_size_handles_all_ranges() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(1048576), "1.0 MB");
        assert_eq!(format_size(1073741824), "1.0 GB");
    }

    #[test]
    fn bl2661_recent_files_capped_at_10() {
        let mut state = DialogState::new();
        for i in 0..15 {
            state.record_access(&PathBuf::from(format!("/tmp/file{}.txt", i)));
        }
        assert_eq!(
            state.recent_files.len(),
            RECENT_FILES_CAP,
            "BL2661: recent files must be capped at {}",
            RECENT_FILES_CAP
        );
        // Most recent must be first.
        assert_eq!(
            state.recent_files[0],
            PathBuf::from("/tmp/file14.txt"),
            "BL2661: most recent file must be first"
        );
    }

    #[test]
    fn bl2661_recent_files_deduplicates_on_reaccess() {
        let mut state = DialogState::new();
        state.record_access(&PathBuf::from("/tmp/a.txt"));
        state.record_access(&PathBuf::from("/tmp/b.txt"));
        state.record_access(&PathBuf::from("/tmp/a.txt")); // re-access a
        assert_eq!(state.recent_files.len(), 2, "BL2661: re-access must not duplicate");
        assert_eq!(
            state.recent_files[0],
            PathBuf::from("/tmp/a.txt"),
            "BL2661: re-accessed file must move to front"
        );
        assert_eq!(state.recent_files[1], PathBuf::from("/tmp/b.txt"));
    }

    #[test]
    fn bl2661_last_directory_updates_on_access() {
        let mut state = DialogState::new();
        assert!(state.last_directory.is_none(), "BL2661: starts with no last directory");
        state.record_access(&PathBuf::from("/home/user/docs/notes.txt"));
        assert_eq!(
            state.last_directory.as_deref(),
            Some(Path::new("/home/user/docs")),
            "BL2661: last directory must update to parent"
        );
        state.record_access(&PathBuf::from("/tmp/other.txt"));
        assert_eq!(
            state.last_directory.as_deref(),
            Some(Path::new("/tmp")),
            "BL2661: last directory must update on subsequent access"
        );
    }

    #[test]
    fn bl2661_is_text_file_accepts_common_extensions() {
        assert!(is_text_file(Path::new("readme.txt")));
        assert!(is_text_file(Path::new("main.rs")));
        assert!(is_text_file(Path::new("config.json")));
        assert!(is_text_file(Path::new("script.py")));
        assert!(is_text_file(Path::new("style.css")));
        assert!(is_text_file(Path::new("Makefile")));
    }

    #[test]
    fn bl2661_is_text_file_accepts_no_extension() {
        assert!(is_text_file(Path::new("README")));
        assert!(is_text_file(Path::new("/usr/bin/script")));
    }

    #[test]
    fn bl2661_is_text_file_rejects_binary_extensions() {
        assert!(!is_text_file(Path::new("photo.png")));
        assert!(!is_text_file(Path::new("archive.zip")));
        assert!(!is_text_file(Path::new("binary.exe")));
        assert!(!is_text_file(Path::new("video.mp4")));
    }

    #[test]
    fn bl2661_dialog_dimensions_match_spec() {
        assert_eq!(DIALOG_WIDTH, 520, "BL2661: dialog width must be 520 px");
        assert_eq!(DIALOG_HEIGHT, 400, "BL2661: dialog height must be 400 px");
    }

    #[test]
    fn bl2661_format_mtime_produces_readable_timestamp() {
        let epoch = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let s = format_mtime(epoch);
        assert!(s.contains("2023"), "BL2661: 1.7e9 epoch must be in 2023: {}", s);
        assert!(s.contains(":"), "BL2661: mtime must contain time separator: {}", s);
    }
}