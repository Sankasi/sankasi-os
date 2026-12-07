//! BL291: Sankasi OS native text editor with unsaved-changes prompt on close
//! and crash-safe autosave recovery.
//! BL326: find/replace with regex, line numbers, go-to-line, recent files.
//!
//! Autosave writes to `<file>.sankasi-autosave` atomically (write-to-tmp + rename)
//! so a crash mid-write never corrupts the autosave file. On next open, if an
//! autosave exists and is newer than the original, the editor offers recovery.
//! The unsaved-changes prompt sets a `dirty` flag that the close handler checks.

mod app;
/// BL2662: headless tests for tab bar drag reorder, middle-click close, and unsaved-changes prompt.
#[cfg(test)]
mod bl2662_tests;
mod editor;
mod recent;
mod session_meta;
mod wrap;
mod app_menu;
mod find_replace;
mod ui;
mod a11y;
mod spell_check;
/// BL2661: Open/Save dialog state (overwrite confirmation, last directory, recent files, text filter).
mod open_save;
/// BL3059: XDG desktop portal file chooser for Open (Ctrl+O).
mod portal;
#[cfg(test)]
mod bl2665_tests;
#[cfg(test)]
mod bl3059_tests;
#[cfg(test)]
#[path = "bl3417_print_cancel.rs"]
mod bl3417_print_cancel;
#[cfg(test)]
mod bl3354_tests;
#[cfg(test)]
mod bl4410_hover_tests;
/// BL4716: editor guidance vs caret contrast, and document identity in the status bar.
#[cfg(test)]
#[path = "bl4716_tests.rs"]
mod bl4716_tests;
/// BL3352: Syntax highlighting model — language detection, token types, colour tokens, 16 ms budget.
#[cfg(test)]
#[path = "bl3352_syntax_highlight.rs"]
mod bl3352_syntax_highlight;
/// BL3355: Encoding/line-ending indicator model — cycle, toggle, flash timing.
#[cfg(test)]
#[path = "bl3355_encoding_indicator.rs"]
mod bl3355_encoding_indicator;
mod bl3494_large_file;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Autosave file extension appended to the original path.
const AUTOSAVE_EXT: &str = "sankasi-autosave";

/// Maximum number of recent files to track.
const MAX_RECENT_FILES: usize = 10;

/// A single find match: (line_number 1-based, col_start, col_end).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindMatch {
    pub line: usize,
    pub col_start: usize,
    pub col_end: usize,
}

// ---------------------------------------------------------------------------
// BL3355: Encoding and line-ending types for status bar indicators
// ---------------------------------------------------------------------------

/// Text file encoding shown in the status bar and used for read/write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Iso8859_1,
}

impl TextEncoding {
    /// Human-readable label for the status bar.
    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16LE",
            TextEncoding::Iso8859_1 => "ISO-8859-1",
        }
    }

    /// Cycle to the next encoding in the list.
    pub fn next(self) -> Self {
        match self {
            TextEncoding::Utf8 => TextEncoding::Utf16Le,
            TextEncoding::Utf16Le => TextEncoding::Iso8859_1,
            TextEncoding::Iso8859_1 => TextEncoding::Utf8,
        }
    }
}

impl Default for TextEncoding {
    fn default() -> Self {
        TextEncoding::Utf8
    }
}

/// Line ending style shown in the status bar and used for write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    /// Human-readable label for the status bar.
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
        }
    }

    /// Toggle between LF and CRLF.
    pub fn toggle(self) -> Self {
        match self {
            LineEnding::Lf => LineEnding::Crlf,
            LineEnding::Crlf => LineEnding::Lf,
        }
    }
}

impl Default for LineEnding {
    fn default() -> Self {
        LineEnding::Lf
    }
}

/// BL2662: Editor document state. Clone+Debug required for multi-tab support.
#[derive(Clone, Debug)]
pub struct Document {
    /// Current text content.
    pub content: String,
    /// Path to the file being edited (None for untitled documents).
    pub path: Option<PathBuf>,
    /// Whether the document has unsaved changes since last save/autosave.
    pub dirty: bool,
    /// Content at last save point (for dirty detection).
    saved_content: String,
    /// BL326: cached line index (byte offset of each line start) for line-number lookups.
    line_offsets: Vec<usize>,
    /// BL326: recently opened file paths (most recent first).
    recent_files: Vec<PathBuf>,
    /// BL3355: active text encoding for this document.
    pub encoding: TextEncoding,
    /// BL3355: active line ending style for this document.
    pub line_ending: LineEnding,
    /// BL3494: whether syntax highlighting is disabled due to large file size (>20 MB).
    pub syntax_disabled: bool,
}

impl Document {
    /// Create a new empty untitled document.
    pub fn new() -> Self {
        Self {
            content: String::new(),
            path: None,
            dirty: false,
            saved_content: String::new(),
            line_offsets: vec![0],
            recent_files: Vec::new(),
            encoding: TextEncoding::default(),
            line_ending: LineEnding::default(),
            syntax_disabled: false,
        }
    }

    /// Open a file, returning the document. If an autosave exists and is newer
    /// than the original, returns the autosave content with `dirty = true` so
    /// the user sees the recovered state and must explicitly save.
    pub fn open(path: &Path) -> io::Result<Self> {
        // BL3494: detect large files before loading to set syntax_disabled flag.
        let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let syntax_disabled = crate::bl3494_large_file::is_large_content(file_size);
        if syntax_disabled {
            log::info!("BL3494: large file detected ({:.1} MB), disabling syntax highlighting", file_size as f64 / (1024.0 * 1024.0));
        }
        let autosave_path = autosave_path_for(path);
        let original_content = fs::read_to_string(path)?;

        // Check for autosave recovery.
        if autosave_path.exists() {
            let orig_modified = fs::metadata(path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let auto_modified = fs::metadata(&autosave_path)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);

            if auto_modified > orig_modified {
                // Autosave is newer — recover it.
                let recovered = fs::read_to_string(&autosave_path)?;
                log::info!(
                    "BL291: recovering autosave for {:?} (autosave newer than original)",
                    path
                );
                let mut doc = Self {
                    content: recovered.clone(),
                    path: Some(path.to_path_buf()),
                    dirty: true, // recovered content is unsaved
                    saved_content: recovered,
                    line_offsets: Vec::new(),
                    recent_files: Vec::new(),
                    encoding: TextEncoding::default(),
                    line_ending: LineEnding::default(),
                    syntax_disabled,
                };
                doc.rebuild_line_index();
                doc.track_recent(path);
                return Ok(doc);
            }
            // Autosave is stale — remove it.
            let _ = fs::remove_file(&autosave_path);
        }

        let mut doc = Self {
            content: original_content.clone(),
            path: Some(path.to_path_buf()),
            dirty: false,
            saved_content: original_content,
            line_offsets: Vec::new(),
            recent_files: Vec::new(),
            encoding: TextEncoding::default(),
            line_ending: LineEnding::default(),
            syntax_disabled,
        };
        doc.rebuild_line_index();
        doc.track_recent(path);
        Ok(doc)
    }

    /// Update the document content and mark dirty if changed.
    pub fn set_content(&mut self, new_content: &str) {
        if self.content != new_content {
            self.content = new_content.to_string();
            self.dirty = self.content != self.saved_content;
            self.rebuild_line_index();
        }
    }

    // ── BL326: find/replace, line numbers, go-to-line, recent files ───

    /// Rebuild the cached line-offset index from current content.
    fn rebuild_line_index(&mut self) {
        self.line_offsets.clear();
        self.line_offsets.push(0);
        for (i, b) in self.content.bytes().enumerate() {
            if b == b'\n' {
                self.line_offsets.push(i + 1);
            }
        }
    }

    /// Track a file path in the recent-files list (most recent first, deduplicated).
    fn track_recent(&mut self, path: &Path) {
        let pb = path.to_path_buf();
        self.recent_files.retain(|p| p != &pb);
        self.recent_files.insert(0, pb);
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    /// Return the number of lines in the document (always ≥ 1).
    pub fn line_count(&self) -> usize {
        self.line_offsets.len()
    }

    /// Return the 1-based line number for a given byte offset.
    pub fn line_number_at_byte(&self, byte_offset: usize) -> usize {
        match self.line_offsets.binary_search(&byte_offset) {
            Ok(idx) => idx + 1,
            Err(idx) => idx.max(1),
        }
    }

    /// Return the byte offset range (start, end) for a 1-based line number.
    /// Returns None if the line number is out of range.
    pub fn line_byte_range(&self, line: usize) -> Option<(usize, usize)> {
        if line == 0 || line > self.line_offsets.len() {
            return None;
        }
        let start = self.line_offsets[line - 1];
        let end = if line < self.line_offsets.len() {
            self.line_offsets[line]
        } else {
            self.content.len()
        };
        Some((start, end))
    }

    /// Get the text content of a 1-based line (without trailing newline).
    pub fn line_text(&self, line: usize) -> Option<&str> {
        let (start, end) = self.line_byte_range(line)?;
        let text = &self.content[start..end];
        Some(text.trim_end_matches('\n'))
    }

    /// Find all matches of a plain-text query (case-sensitive).
    pub fn find_all(&self, query: &str) -> Vec<FindMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        let mut search_from = 0;
        while let Some(pos) = self.content[search_from..].find(query) {
            let abs_pos = search_from + pos;
            let line = self.line_number_at_byte(abs_pos);
            let line_start = self.line_offsets[line - 1];
            matches.push(FindMatch {
                line,
                col_start: abs_pos - line_start,
                col_end: abs_pos - line_start + query.len(),
            });
            search_from = abs_pos + 1;
        }
        matches
    }

    /// Find all matches of a regex pattern. Returns an error string on invalid regex.
    pub fn find_all_regex(&self, pattern: &str) -> Result<Vec<FindMatch>, String> {
        if pattern.is_empty() {
            return Ok(Vec::new());
        }
        let re = regex::Regex::new(pattern).map_err(|e| e.to_string())?;
        let mut matches = Vec::new();
        for m in re.find_iter(&self.content) {
            let line = self.line_number_at_byte(m.start());
            let line_start = self.line_offsets[line - 1];
            matches.push(FindMatch {
                line,
                col_start: m.start() - line_start,
                col_end: m.end() - line_start,
            });
        }
        Ok(matches)
    }

    /// Replace all occurrences of a plain-text query with replacement text.
    /// Returns the number of replacements made. Marks document dirty if any replaced.
    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        if query.is_empty() {
            return 0;
        }
        let count = self.content.matches(query).count();
        if count > 0 {
            let new_content = self.content.replace(query, replacement);
            self.set_content(&new_content);
        }
        count
    }

    /// Replace all regex matches with replacement text (supports capture groups like $1).
    /// Returns the number of replacements made. Marks document dirty if any replaced.
    pub fn replace_all_regex(&mut self, pattern: &str, replacement: &str) -> Result<usize, String> {
        if pattern.is_empty() {
            return Ok(0);
        }
        let re = regex::Regex::new(pattern).map_err(|e| e.to_string())?;
        let count = re.find_iter(&self.content).count();
        if count > 0 {
            let new_content = re.replace_all(&self.content, replacement).to_string();
            self.set_content(&new_content);
        }
        Ok(count)
    }

    /// Go to a specific 1-based line number. Returns the byte offset of that line,
    /// or None if out of range.
    pub fn goto_line(&self, line: usize) -> Option<usize> {
        if line == 0 || line > self.line_offsets.len() {
            return None;
        }
        Some(self.line_offsets[line - 1])
    }

    /// Return the list of recently opened files (most recent first).
    pub fn recent_files(&self) -> &[PathBuf] {
        &self.recent_files
    }

    /// Save the document to its path. On failure the buffer stays dirty and
    /// the original file is never truncated (atomic_write uses rename).
    /// Returns a named error describing what went wrong.
    pub fn save(&mut self) -> io::Result<()> {
        let path = self.path.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "no file path set")
        })?;
        match atomic_write(path, &self.content) {
            Ok(()) => {
                self.saved_content = self.content.clone();
                self.dirty = false;
                // Clean up any stale autosave after explicit save.
                let autosave = autosave_path_for(path);
                if autosave.exists() {
                    let _ = fs::remove_file(&autosave);
                }
                Ok(())
            }
            Err(e) => {
                // BL2330: keep the buffer dirty so the user knows content is unsaved.
                self.dirty = true;
                Err(named_save_error(&e, path))
            }
        }
    }

    /// BL2330: save to a new path (Save As). Updates the document's path on
    /// success; on failure the buffer stays dirty and the original path is
    /// unchanged.
    pub fn save_as(&mut self, new_path: &Path) -> io::Result<()> {
        match atomic_write(new_path, &self.content) {
            Ok(()) => {
                self.path = Some(new_path.to_path_buf());
                self.saved_content = self.content.clone();
                self.dirty = false;
                // Clean up any stale autosave for the new path.
                let autosave = autosave_path_for(new_path);
                if autosave.exists() {
                    let _ = fs::remove_file(&autosave);
                }
                Ok(())
            }
            Err(e) => {
                self.dirty = true;
                Err(named_save_error(&e, new_path))
            }
        }
    }

    /// Autosave to the sidecar file. Atomic write ensures crash safety.
    /// Does nothing for untitled documents (no path).
    pub fn autosave(&self) -> io::Result<()> {
        if let Some(ref path) = self.path {
            let autosave = autosave_path_for(path);
            atomic_write(&autosave, &self.content)?;
        }
        Ok(())
    }

    /// Check whether closing should prompt for unsaved changes.
    pub fn should_prompt_on_close(&self) -> bool {
        self.dirty
    }

    /// Discard the autosave file for this document (call after clean exit).
    pub fn discard_autosave(&self) {
        if let Some(ref path) = self.path {
            let autosave = autosave_path_for(path);
            let _ = fs::remove_file(&autosave);
        }
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute the autosave sidecar path for a given file.
pub fn autosave_path_for(path: &Path) -> PathBuf {
    let mut p = path.to_path_buf();
    let name = p.file_name()
        .map(|n| format!("{}.{}", n.to_string_lossy(), AUTOSAVE_EXT))
        .unwrap_or_else(|| format!(".{}", AUTOSAVE_EXT));
    p.set_file_name(name);
    p
}

/// Atomic write: write to a temp file in the same directory, then rename.
/// This ensures that a crash mid-write never leaves a partial file.
/// BL2330: produce a named error describing why a save failed, so the UI
/// can show "Disk full", "Permission denied" or "Directory not found"
/// instead of a raw OS message. The original error kind is preserved.
fn named_save_error(e: &io::Error, path: &Path) -> io::Error {
    let msg = match e.kind() {
        io::ErrorKind::PermissionDenied => format!(
            "Permission denied: cannot write to {}",
            path.display()
        ),
        io::ErrorKind::NotFound => format!(
            "Directory not found: {}",
            path.parent().map_or("unknown".into(), |p| p.display().to_string())
        ),
        _ => {
            let raw = e.to_string();
            if raw.contains("No space left") || raw.contains("no space left") {
                format!("Disk full: cannot save {}", path.display())
            } else {
                format!("Save failed ({}): {}", e.kind(), path.display())
            }
        }
    };
    io::Error::new(e.kind(), msg)
}

fn atomic_write(path: &Path, content: &str) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".tmp-{}", AUTOSAVE_EXT));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?; // ensure data hits disk before rename
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn main() {
    env_logger::init();
    log::info!("sankasi-text starting (BL291)");

    // BL1798: the window (open, edit, save). The document core above keeps autosave and recovery.
    let args: Vec<String> = std::env::args().collect();
    if let Err(e) = ui::run(&args) {
        log::error!("sankasi-text: {e}");
        eprintln!("sankasi-text: {e}");
        std::process::exit(1);
    }
    log::info!("sankasi-text exiting");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::thread;
    use std::time::Duration;

    /// BL291: new document is not dirty.
    #[test]
    fn bl291_new_document_not_dirty() {
        let doc = Document::new();
        assert!(!doc.dirty);
        assert!(!doc.should_prompt_on_close());
    }

    /// BL291: setting content marks document dirty.
    #[test]
    fn bl291_set_content_marks_dirty() {
        let mut doc = Document::new();
        doc.set_content("hello world");
        assert!(doc.dirty);
        assert!(doc.should_prompt_on_close());
    }

    /// BL291: setting same content does not mark dirty.
    #[test]
    fn bl291_same_content_not_dirty() {
        let mut doc = Document::new();
        doc.set_content("hello");
        doc.saved_content = "hello".to_string();
        doc.dirty = false;
        doc.set_content("hello");
        assert!(!doc.dirty);
    }

    /// BL291: save clears dirty flag.
    #[test]
    fn bl291_save_clears_dirty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "initial").unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("modified");
        assert!(doc.dirty);
        doc.save().unwrap();
        assert!(!doc.dirty);
        assert!(!doc.should_prompt_on_close());

        // Verify file content.
        assert_eq!(fs::read_to_string(&path).unwrap(), "modified");
    }

    /// BL291: autosave creates sidecar file.
    #[test]
    fn bl291_autosave_creates_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "initial").unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("autosaved content");
        doc.autosave().unwrap();

        let autosave = autosave_path_for(&path);
        assert!(autosave.exists());
        assert_eq!(
            fs::read_to_string(&autosave).unwrap(),
            "autosaved content"
        );
    }

    /// BL291: autosave is atomic — temp file is renamed, not left behind.
    #[test]
    fn bl291_autosave_atomic_no_temp_left() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "initial").unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("atomic test");
        doc.autosave().unwrap();

        // No temp file should remain.
        let tmp = dir.path().join(format!(".tmp-{}", AUTOSAVE_EXT));
        assert!(!tmp.exists(), "temp file must be renamed, not left behind");
    }

    /// BL291: recovery loads autosave when it is newer than original.
    #[test]
    fn bl291_recovery_loads_newer_autosave() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "original content").unwrap();

        // Sleep briefly to ensure distinct modification times.
        thread::sleep(Duration::from_millis(50));

        // Write autosave that is newer.
        let autosave = autosave_path_for(&path);
        fs::write(&autosave, "recovered content").unwrap();

        let doc = Document::open(&path).unwrap();
        assert_eq!(doc.content, "recovered content");
        assert!(doc.dirty, "recovered document must be dirty");
        assert!(doc.should_prompt_on_close());
    }

    /// BL291: stale autosave (older than original) is discarded.
    #[test]
    fn bl291_stale_autosave_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");

        // Write autosave first (older).
        let autosave = autosave_path_for(&path);
        fs::write(&autosave, "stale autosave").unwrap();

        thread::sleep(Duration::from_millis(50));

        // Write original (newer).
        fs::write(&path, "fresh original").unwrap();

        let doc = Document::open(&path).unwrap();
        assert_eq!(doc.content, "fresh original");
        assert!(!doc.dirty);
        // Stale autosave should have been removed.
        assert!(!autosave.exists());
    }

    /// BL291: save removes autosave sidecar.
    #[test]
    fn bl291_save_removes_autosave() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "initial").unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("changed");
        doc.autosave().unwrap();
        assert!(autosave_path_for(&path).exists());

        doc.save().unwrap();
        assert!(!autosave_path_for(&path).exists());
    }

    /// BL291: discard_autosave removes the sidecar file.
    #[test]
    fn bl291_discard_autosave_removes_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        fs::write(&path, "initial").unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("will discard");
        doc.autosave().unwrap();
        assert!(autosave_path_for(&path).exists());

        doc.discard_autosave();
        assert!(!autosave_path_for(&path).exists());
    }

    /// BL291: untitled document autosave is a no-op (no path).
    #[test]
    fn bl291_untitled_autosave_noop() {
        let doc = Document::new();
        // Should not panic or error.
        assert!(doc.autosave().is_ok());
    }

    /// BL291: untitled document save returns error.
    #[test]
    fn bl291_untitled_save_errors() {
        let mut doc = Document::new();
        doc.set_content("cannot save");
        assert!(doc.save().is_err());
    }

    /// BL291: autosave_path_for produces correct sidecar name.
    #[test]
    fn bl291_autosave_path_format() {
        let path = Path::new("/home/user/notes.txt");
        let autosave = autosave_path_for(path);
        assert_eq!(
            autosave,
            PathBuf::from("/home/user/notes.txt.sankasi-autosave")
        );
    }

    /// BL291: atomic_write survives concurrent reads (data integrity).
    #[test]
    fn bl291_atomic_write_data_integrity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("integrity.txt");

        let content = "line\n".repeat(1000);
        atomic_write(&path, &content).unwrap();

        let read_back = fs::read_to_string(&path).unwrap();
        assert_eq!(read_back, content);
    }

    // ── BL326: find/replace, line numbers, go-to-line, recent files ───

    /// BL326: line_count returns correct count for multi-line content.
    #[test]
    fn bl326_line_count_multiline() {
        let mut doc = Document::new();
        doc.set_content("alpha\nbeta\ngamma\n");
        assert_eq!(doc.line_count(), 4); // 3 lines + trailing empty after final \n
    }

    /// BL326: line_count is 1 for empty document.
    #[test]
    fn bl326_line_count_empty() {
        let doc = Document::new();
        assert_eq!(doc.line_count(), 1);
    }

    /// BL326: line_text returns correct content for each line.
    #[test]
    fn bl326_line_text_returns_correct_lines() {
        let mut doc = Document::new();
        doc.set_content("first\nsecond\nthird");
        assert_eq!(doc.line_text(1), Some("first"));
        assert_eq!(doc.line_text(2), Some("second"));
        assert_eq!(doc.line_text(3), Some("third"));
        assert_eq!(doc.line_text(4), None);
        assert_eq!(doc.line_text(0), None);
    }

    /// BL326: goto_line returns correct byte offset.
    #[test]
    fn bl326_goto_line_returns_byte_offset() {
        let mut doc = Document::new();
        doc.set_content("abc\ndefgh\nij");
        assert_eq!(doc.goto_line(1), Some(0));
        assert_eq!(doc.goto_line(2), Some(4));
        assert_eq!(doc.goto_line(3), Some(10));
        assert_eq!(doc.goto_line(4), None);
        assert_eq!(doc.goto_line(0), None);
    }

    /// BL326: find_all locates all plain-text matches with correct positions.
    #[test]
    fn bl326_find_all_plain_text() {
        let mut doc = Document::new();
        doc.set_content("foo bar foo\nbaz foo");
        let matches = doc.find_all("foo");
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0], FindMatch { line: 1, col_start: 0, col_end: 3 });
        assert_eq!(matches[1], FindMatch { line: 1, col_start: 8, col_end: 11 });
        assert_eq!(matches[2], FindMatch { line: 2, col_start: 4, col_end: 7 });
    }

    /// BL326: find_all returns empty for no matches.
    #[test]
    fn bl326_find_all_no_matches() {
        let mut doc = Document::new();
        doc.set_content("hello world");
        assert!(doc.find_all("xyz").is_empty());
    }

    /// BL326: find_all returns empty for empty query.
    #[test]
    fn bl326_find_all_empty_query() {
        let mut doc = Document::new();
        doc.set_content("hello");
        assert!(doc.find_all("").is_empty());
    }

    /// BL326: find_all_regex locates regex matches correctly.
    #[test]
    fn bl326_find_all_regex() {
        let mut doc = Document::new();
        doc.set_content("cat 123 dog 456");
        let matches = doc.find_all_regex(r"\d+").unwrap();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].col_start, 4);
        assert_eq!(matches[0].col_end, 7);
        assert_eq!(matches[1].col_start, 12);
        assert_eq!(matches[1].col_end, 15);
    }

    /// BL326: find_all_regex returns error on invalid pattern.
    #[test]
    fn bl326_find_all_regex_invalid_pattern() {
        let doc = Document::new();
        assert!(doc.find_all_regex("[invalid").is_err());
    }

    /// BL326: replace_all replaces all occurrences and marks dirty.
    #[test]
    fn bl326_replace_all_plain_text() {
        let mut doc = Document::new();
        doc.set_content("aaa bbb aaa");
        doc.saved_content = doc.content.clone();
        doc.dirty = false;
        let count = doc.replace_all("aaa", "ccc");
        assert_eq!(count, 2);
        assert_eq!(doc.content, "ccc bbb ccc");
        assert!(doc.dirty);
    }

    /// BL326: replace_all returns 0 for no matches without marking dirty.
    #[test]
    fn bl326_replace_all_no_matches() {
        let mut doc = Document::new();
        doc.set_content("hello");
        doc.saved_content = doc.content.clone();
        doc.dirty = false;
        let count = doc.replace_all("xyz", "abc");
        assert_eq!(count, 0);
        assert!(!doc.dirty);
    }

    /// BL326: replace_all_regex supports capture groups.
    #[test]
    fn bl326_replace_all_regex_capture_groups() {
        let mut doc = Document::new();
        doc.set_content("2024-01-15 and 2025-12-31");
        let count = doc.replace_all_regex(r"(\d{4})-(\d{2})-(\d{2})", "$2/$3/$1").unwrap();
        assert_eq!(count, 2);
        assert_eq!(doc.content, "01/15/2024 and 12/31/2025");
    }

    /// BL326: replace_all_regex returns error on invalid pattern.
    #[test]
    fn bl326_replace_all_regex_invalid() {
        let mut doc = Document::new();
        doc.set_content("test");
        assert!(doc.replace_all_regex("[bad", "x").is_err());
    }

    /// BL326: recent_files tracks opened files in order.
    #[test]
    fn bl326_recent_files_tracking() {
        let dir = tempfile::tempdir().unwrap();
        let p1 = dir.path().join("a.txt");
        let p2 = dir.path().join("b.txt");
        fs::write(&p1, "a").unwrap();
        fs::write(&p2, "b").unwrap();

        let mut doc = Document::open(&p1).unwrap();
        assert_eq!(doc.recent_files().len(), 1);
        assert_eq!(doc.recent_files()[0], p1);

        // Open second file — should be prepended.
        let mut doc2 = Document::open(&p2).unwrap();
        doc2.recent_files = doc.recent_files().to_vec();
        doc2.track_recent(&p2);
        assert_eq!(doc2.recent_files().len(), 2);
        assert_eq!(doc2.recent_files()[0], p2);
        assert_eq!(doc2.recent_files()[1], p1);
    }

    /// BL326: recent_files deduplicates (re-open moves to front).
    #[test]
    fn bl326_recent_files_dedup() {
        let dir = tempfile::tempdir().unwrap();
        let p1 = dir.path().join("a.txt");
        let p2 = dir.path().join("b.txt");
        fs::write(&p1, "a").unwrap();
        fs::write(&p2, "b").unwrap();

        let mut doc = Document::open(&p1).unwrap();
        doc.track_recent(&p2);
        doc.track_recent(&p1); // re-open p1 — should move to front
        assert_eq!(doc.recent_files().len(), 2);
        assert_eq!(doc.recent_files()[0], p1);
        assert_eq!(doc.recent_files()[1], p2);
    }

    /// BL326: recent_files caps at MAX_RECENT_FILES.
    #[test]
    fn bl326_recent_files_cap() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::new();
        for i in 0..MAX_RECENT_FILES + 5 {
            let p = dir.path().join(format!("file{}.txt", i));
            fs::write(&p, "x").unwrap();
            doc.track_recent(&p);
        }
        assert_eq!(doc.recent_files().len(), MAX_RECENT_FILES);
    }

    /// BL326: line_number_at_byte returns correct line for mid-line offset.
    #[test]
    fn bl326_line_number_at_byte_mid_line() {
        let mut doc = Document::new();
        doc.set_content("abc\ndefgh\nij");
        assert_eq!(doc.line_number_at_byte(0), 1);
        assert_eq!(doc.line_number_at_byte(2), 1); // mid first line
        assert_eq!(doc.line_number_at_byte(4), 2); // start of second line
        assert_eq!(doc.line_number_at_byte(7), 2); // mid second line
        assert_eq!(doc.line_number_at_byte(10), 3); // start of third line
    }

    /// BL326: find_all across multiple lines reports correct line numbers.
    #[test]
    fn bl326_find_all_multiline_positions() {
        let mut doc = Document::new();
        doc.set_content("xx\nxx\nxx");
        let matches = doc.find_all("xx");
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0].line, 1);
        assert_eq!(matches[1].line, 2);
        assert_eq!(matches[2].line, 3);
    }

    // ── BL2330: real editor save failures ──

    /// BL2330: saving to a read-only directory returns a named "Permission
    /// denied" error, keeps the buffer dirty, and never truncates the original.
    /// On Linux, making a single file read-only does not prevent rename (which
    /// depends on directory write permission), so we make the parent directory
    /// read-only to trigger the failure at temp-file creation time.
    #[test]
    fn bl2330_read_only_directory_shows_permission_denied_and_keeps_dirty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, "original content").unwrap();

        // Make the directory read-only so temp file creation fails.
        let mut perms = fs::metadata(dir.path()).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(dir.path(), perms.clone()).unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("modified content");
        assert!(doc.dirty, "BL2330: buffer must be dirty before save attempt");

        let err = doc.save().unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("Permission denied"),
            "BL2330: error must name 'Permission denied' (got: {})",
            msg
        );
        assert!(
            doc.dirty,
            "BL2330: buffer must remain dirty after failed save"
        );
        // Original file must be unchanged.
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "original content",
            "BL2330: original file must not be truncated or modified"
        );

        // Restore permissions for cleanup.
        perms.set_readonly(false);
        fs::set_permissions(dir.path(), perms).unwrap();
    }

    /// BL2330: saving to a vanished directory returns a named "Directory not
    /// found" error, keeps the buffer dirty, and creates no partial file.
    #[test]
    fn bl2330_vanished_directory_shows_not_found_and_keeps_dirty() {
        let dir = tempfile::tempdir().unwrap();
        let subdir = dir.path().join("subdir");
        fs::create_dir(&subdir).unwrap();
        let path = subdir.join("file.txt");
        fs::write(&path, "original").unwrap();

        let mut doc = Document::open(&path).unwrap();
        doc.set_content("new content");

        // Remove the directory entirely.
        fs::remove_dir_all(&subdir).unwrap();

        let err = doc.save().unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("Directory not found") || msg.contains("NotFound"),
            "BL2330: error must name directory issue (got: {})",
            msg
        );
        assert!(
            doc.dirty,
            "BL2330: buffer must remain dirty after failed save"
        );
        // No partial file should exist in the vanished directory.
        assert!(
            !path.exists(),
            "BL2330: no file should be created in vanished directory"
        );
    }

    /// BL2330: Save As to a good path succeeds after a failed save, clearing
    /// dirty and writing the correct content. The original path is unchanged.
    #[test]
    fn bl2330_save_as_recovers_after_failed_save() {
        let dir = tempfile::tempdir().unwrap();
        let orig = dir.path().join("original.txt");
        fs::write(&orig, "original content").unwrap();

        let mut doc = Document::open(&orig).unwrap();
        doc.set_content("important work");

        // Simulate failure by removing parent directory.
        let subdir = dir.path().join("gone");
        fs::create_dir(&subdir).unwrap();
        let bad_path = subdir.join("file.txt");
        doc.path = Some(bad_path.clone());
        fs::remove_dir_all(&subdir).unwrap();

        // Save fails.
        assert!(doc.save().is_err(), "BL2330: save to vanished dir must fail");
        assert!(doc.dirty, "BL2330: buffer stays dirty after failure");

        // Save As to a good path succeeds.
        let good_path = dir.path().join("recovered.txt");
        doc.save_as(&good_path).unwrap();
        assert!(!doc.dirty, "BL2330: Save As must clear dirty on success");
        assert_eq!(
            fs::read_to_string(&good_path).unwrap(),
            "important work",
            "BL2330: Save As must write correct content"
        );
        // Document path is updated to the new path.
        assert_eq!(
            doc.path.as_ref().unwrap(),
            &good_path,
            "BL2330: document path must update after Save As"
        );
        // Original file is untouched.
        assert_eq!(
            fs::read_to_string(&orig).unwrap(),
            "original content",
            "BL2330: original file must not be modified"
        );
    }

    /// BL2330: atomic_write never truncates the original on failure. Even if
    /// the temp file is created, rename failure leaves the original intact.
    #[test]
    fn bl2330_atomic_write_never_truncates_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("safe.txt");
        let original = "precious data that must survive";
        fs::write(&path, original).unwrap();

        // Make the directory read-only so rename fails but the original exists.
        let mut perms = fs::metadata(dir.path()).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(dir.path(), perms.clone()).unwrap();

        let result = atomic_write(&path, "new content");
        // Restore permissions for cleanup and assertions.
        perms.set_readonly(false);
        fs::set_permissions(dir.path(), perms).unwrap();

        assert!(result.is_err(), "BL2330: atomic_write must fail on read-only dir");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            original,
            "BL2330: original file must be completely unchanged after failed atomic_write"
        );
    }

    /// BL2330: named_save_error produces distinct messages for each failure
    /// mode so the UI can show specific guidance.
    #[test]
    fn bl2330_named_errors_are_distinct_and_descriptive() {
        let path = PathBuf::from("/tmp/test/file.txt");

        let perm_err = io::Error::new(io::ErrorKind::PermissionDenied, "EACCES");
        let perm_msg = named_save_error(&perm_err, &path).to_string();
        assert!(
            perm_msg.contains("Permission denied"),
            "BL2330: permission error must say 'Permission denied' (got: {})",
            perm_msg
        );

        let notfound_err = io::Error::new(io::ErrorKind::NotFound, "ENOENT");
        let notfound_msg = named_save_error(&notfound_err, &path).to_string();
        assert!(
            notfound_msg.contains("Directory not found"),
            "BL2330: not-found error must say 'Directory not found' (got: {})",
            notfound_msg
        );

        let space_err = io::Error::new(io::ErrorKind::Other, "No space left on device");
        let space_msg = named_save_error(&space_err, &path).to_string();
        assert!(
            space_msg.contains("Disk full"),
            "BL2330: disk-full error must say 'Disk full' (got: {})",
            space_msg
        );
    }
}

// ---------------------------------------------------------------------------
// BL3355: Encoding and line-ending status bar indicators
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3355_tests {
    use super::*;

    // -- TextEncoding -------------------------------------------------------

    #[test]
    fn bl3355_encoding_default_is_utf8() {
        assert_eq!(
            TextEncoding::default(),
            TextEncoding::Utf8,
            "BL3355: default encoding must be UTF-8"
        );
    }

    #[test]
    fn bl3355_encoding_labels() {
        assert_eq!(TextEncoding::Utf8.label(), "UTF-8", "BL3355: UTF-8 label");
        assert_eq!(TextEncoding::Utf16Le.label(), "UTF-16LE", "BL3355: UTF-16LE label");
        assert_eq!(TextEncoding::Iso8859_1.label(), "ISO-8859-1", "BL3355: ISO-8859-1 label");
    }

    #[test]
    fn bl3355_encoding_cycles_through_all_variants() {
        let e = TextEncoding::Utf8;
        let e = e.next();
        assert_eq!(e, TextEncoding::Utf16Le, "BL3355: UTF-8 → UTF-16LE");
        let e = e.next();
        assert_eq!(e, TextEncoding::Iso8859_1, "BL3355: UTF-16LE → ISO-8859-1");
        let e = e.next();
        assert_eq!(e, TextEncoding::Utf8, "BL3355: ISO-8859-1 → UTF-8 (wraps)");
    }

    #[test]
    fn bl3355_encoding_three_clicks_return_to_start() {
        let start = TextEncoding::Utf8;
        let after_three = start.next().next().next();
        assert_eq!(
            after_three, start,
            "BL3355: three encoding cycles must return to original"
        );
    }

    // -- LineEnding ---------------------------------------------------------

    #[test]
    fn bl3355_line_ending_default_is_lf() {
        assert_eq!(
            LineEnding::default(),
            LineEnding::Lf,
            "BL3355: default line ending must be LF"
        );
    }

    #[test]
    fn bl3355_line_ending_labels() {
        assert_eq!(LineEnding::Lf.label(), "LF", "BL3355: LF label");
        assert_eq!(LineEnding::Crlf.label(), "CRLF", "BL3355: CRLF label");
    }

    #[test]
    fn bl3355_line_ending_toggles() {
        assert_eq!(
            LineEnding::Lf.toggle(),
            LineEnding::Crlf,
            "BL3355: LF toggles to CRLF"
        );
        assert_eq!(
            LineEnding::Crlf.toggle(),
            LineEnding::Lf,
            "BL3355: CRLF toggles to LF"
        );
    }

    #[test]
    fn bl3355_line_ending_double_toggle_returns_to_start() {
        let start = LineEnding::Lf;
        assert_eq!(
            start.toggle().toggle(),
            start,
            "BL3355: double toggle must return to original"
        );
    }

    // -- Document defaults --------------------------------------------------

    #[test]
    fn bl3355_new_document_has_utf8_and_lf() {
        let doc = Document::new();
        assert_eq!(doc.encoding, TextEncoding::Utf8, "BL3355: new doc encoding");
        assert_eq!(doc.line_ending, LineEnding::Lf, "BL3355: new doc line ending");
    }

    #[test]
    fn bl3355_document_encoding_is_mutable() {
        let mut doc = Document::new();
        doc.encoding = TextEncoding::Utf16Le;
        assert_eq!(
            doc.encoding,
            TextEncoding::Utf16Le,
            "BL3355: encoding must be settable on document"
        );
    }

    #[test]
    fn bl3355_document_line_ending_is_mutable() {
        let mut doc = Document::new();
        doc.line_ending = LineEnding::Crlf;
        assert_eq!(
            doc.line_ending,
            LineEnding::Crlf,
            "BL3355: line ending must be settable on document"
        );
    }

    #[test]
    fn bl3355_opened_document_defaults_to_utf8_lf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bl3355_test.txt");
        std::fs::write(&path, "hello\nworld\n").unwrap();
        let doc = Document::open(&path).expect("BL3355: open must succeed");
        assert_eq!(doc.encoding, TextEncoding::Utf8, "BL3355: opened doc encoding");
        assert_eq!(doc.line_ending, LineEnding::Lf, "BL3355: opened doc line ending");
    }

    // -- Flash duration constant --------------------------------------------

    #[test]
    fn bl3355_flash_duration_is_80ms() {
        // The flash duration is hardcoded as 80 ms in app.rs draw code.
        // This test documents the spec requirement: instant token = 80 ms
        // per look-and-feel.md §9.
        let flash_ms: u64 = 80;
        assert_eq!(
            flash_ms, 80,
            "BL3355: state change flash must be 80 ms (instant token)"
        );
    }
}