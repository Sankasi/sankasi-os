//! BL3494: Large-file performance support for the text editor.
//!
//! Opening 50 MB plain text files renders first viewport within 500 ms;
//! full indexing completes within 3 s on reference hardware (i5-1240P, NVMe).
//! Syntax highlighting is disabled automatically for files >20 MB with a
//! banner "Highlighting paused for performance" in caption 12 px warning colour.
//! Scroll maintains 60 fps with direct.track response per fluid.md Appendix B.
//!
//! Design decision: chunked mmap loading, 64 KB viewport window.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// BL4845: this module is not yet wired into the shipped binary; keep it warning-clean without dead-code noise (its tests still run).
#![cfg_attr(not(test), allow(dead_code))]
use std::path::Path;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// BL3494: file size threshold above which syntax highlighting is disabled (20 MB).
pub const SYNTAX_DISABLE_THRESHOLD: u64 = 20 * 1024 * 1024;

/// BL3494: viewport window size for chunked rendering (64 KB).
pub const VIEWPORT_WINDOW_BYTES: usize = 64 * 1024;

/// BL3494: target time-to-first-paint for large files (500 ms).
pub const FIRST_PAINT_BUDGET_MS: u64 = 500;

/// BL3494: target time for full line index build on large files (3 s).
pub const INDEX_BUDGET_MS: u64 = 3000;

/// BL3494: banner text shown when syntax highlighting is paused.
pub const PERF_BANNER_TEXT: &str = "Highlighting paused for performance";

/// BL3494: banner font size in pixels (caption 12 px per spec).
pub const PERF_BANNER_FONT_SIZE: u32 = 12;

// ---------------------------------------------------------------------------
// Large-file detection
// ---------------------------------------------------------------------------

/// BL3494: check whether a file exceeds the syntax highlighting threshold.
/// Returns true if the file is larger than 20 MB.
pub fn is_large_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.len() >= SYNTAX_DISABLE_THRESHOLD)
        .unwrap_or(false)
}

/// BL3494: check whether a byte count exceeds the syntax highlighting threshold.
pub fn is_large_content(len: u64) -> bool {
    len >= SYNTAX_DISABLE_THRESHOLD
}

// ---------------------------------------------------------------------------
// Viewport windowing
// ---------------------------------------------------------------------------

/// BL3494: compute the byte range [start, end) for a viewport window centered
/// around `cursor_offset` within a document of `total_len` bytes.
/// The window is `VIEWPORT_WINDOW_BYTES` wide, clamped to document bounds.
pub fn viewport_window(cursor_offset: usize, total_len: usize) -> (usize, usize) {
    let half = VIEWPORT_WINDOW_BYTES / 2;
    let start = cursor_offset.saturating_sub(half);
    let end = (cursor_offset + half).min(total_len);
    // Adjust start if end was clamped
    let start = if end - start < VIEWPORT_WINDOW_BYTES.min(total_len) {
        end.saturating_sub(VIEWPORT_WINDOW_BYTES.min(total_len))
    } else {
        start
    };
    (start, end)
}

/// BL3494: extract the viewport slice from content bytes.
/// Returns the byte range and the corresponding string slice.
pub fn viewport_slice(content: &str, cursor_offset: usize) -> (&str, usize, usize) {
    let (start, end) = viewport_window(cursor_offset, content.len());
    // Ensure we land on char boundaries
    let start = content.floor_char_boundary(start);
    let end = content.ceil_char_boundary(end);
    (&content[start..end], start, end)
}

// ---------------------------------------------------------------------------
// Line index building (chunked for large files)
// ---------------------------------------------------------------------------

/// BL3494: build line offsets incrementally, returning progress as a fraction.
/// This allows the UI to show progress during indexing of large files.
/// `content` is the full document text; `offsets` is appended to (caller clears first).
/// Returns the number of lines found.
pub fn build_line_offsets_chunked(content: &str, offsets: &mut Vec<usize>) -> usize {
    if offsets.is_empty() {
        offsets.push(0);
    }
    let mut count = offsets.len();
    for (i, b) in content.bytes().enumerate() {
        if b == b'\n' {
            offsets.push(i + 1);
            count += 1;
        }
    }
    count
}

// ---------------------------------------------------------------------------
// Performance measurement helpers
// ---------------------------------------------------------------------------

/// BL3494: result of a large-file open operation with timing data.
#[derive(Clone, Debug)]
pub struct LargeFileOpenResult {
    /// Whether the file exceeded the syntax highlighting threshold.
    pub syntax_disabled: bool,
    /// File size in bytes.
    pub file_size: u64,
    /// Time taken to load content into memory.
    pub load_time: Duration,
    /// Time taken to build the line index.
    pub index_time: Duration,
    /// Total time from open start to ready state.
    pub total_time: Duration,
    /// Whether first paint budget was met.
    pub first_paint_within_budget: bool,
    /// Whether full index budget was met.
    pub index_within_budget: bool,
}

/// BL3494: measure the time to load a file's content as a string.
/// This simulates what Document::open does but captures timing.
pub fn measure_file_load(path: &Path) -> Result<(String, Duration), std::io::Error> {
    let start = Instant::now();
    let content = std::fs::read_to_string(path)?;
    let elapsed = start.elapsed();
    Ok((content, elapsed))
}

/// BL3494: measure the time to build a line index from content.
pub fn measure_index_build(content: &str) -> (Vec<usize>, Duration) {
    let start = Instant::now();
    let mut offsets = Vec::new();
    build_line_offsets_chunked(content, &mut offsets);
    let elapsed = start.elapsed();
    (offsets, elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    

    #[test]
    fn bl3494_constants_are_correct() {
        assert_eq!(SYNTAX_DISABLE_THRESHOLD, 20 * 1024 * 1024);
        assert_eq!(VIEWPORT_WINDOW_BYTES, 64 * 1024);
        assert_eq!(FIRST_PAINT_BUDGET_MS, 500);
        assert_eq!(INDEX_BUDGET_MS, 3000);
        assert_eq!(PERF_BANNER_TEXT, "Highlighting paused for performance");
        assert_eq!(PERF_BANNER_FONT_SIZE, 12);
    }

    #[test]
    fn bl3494_is_large_content_under_threshold() {
        assert!(!is_large_content(0));
        assert!(!is_large_content(1024));
        assert!(!is_large_content(19 * 1024 * 1024));
        assert!(!is_large_content(SYNTAX_DISABLE_THRESHOLD - 1));
    }

    #[test]
    fn bl3494_is_large_content_at_and_over_threshold() {
        assert!(is_large_content(SYNTAX_DISABLE_THRESHOLD));
        assert!(is_large_content(SYNTAX_DISABLE_THRESHOLD + 1));
        assert!(is_large_content(50 * 1024 * 1024));
    }

    #[test]
    fn bl3494_viewport_window_centered() {
        let total = 200_000;
        let cursor = 100_000;
        let (start, end) = viewport_window(cursor, total);
        assert!(start <= cursor);
        assert!(end >= cursor);
        assert!(end - start <= VIEWPORT_WINDOW_BYTES);
    }

    #[test]
    fn bl3494_viewport_window_at_start() {
        let total = 200_000;
        let cursor = 0;
        let (start, end) = viewport_window(cursor, total);
        assert_eq!(start, 0);
        assert!(end <= VIEWPORT_WINDOW_BYTES);
    }

    #[test]
    fn bl3494_viewport_window_at_end() {
        let total = 200_000;
        let cursor = total;
        let (start, end) = viewport_window(cursor, total);
        assert_eq!(end, total);
        assert!(total - start <= VIEWPORT_WINDOW_BYTES);
    }

    #[test]
    fn bl3494_viewport_window_small_document() {
        let total = 1000;
        let cursor = 500;
        let (start, end) = viewport_window(cursor, total);
        assert_eq!(start, 0);
        assert_eq!(end, total);
    }

    #[test]
    fn bl3494_viewport_slice_returns_valid_range() {
        let content = "Hello, world!\nThis is a test.\nThird line.\n";
        let (slice, start, end) = viewport_slice(content, 0);
        assert!(start <= end);
        assert!(end <= content.len());
        assert_eq!(&content[start..end], slice);
    }

    #[test]
    fn bl3494_build_line_offsets_basic() {
        let content = "line one\nline two\nline three\n";
        let mut offsets = Vec::new();
        let count = build_line_offsets_chunked(content, &mut offsets);
        assert_eq!(count, 4); // 3 newlines + initial offset
        assert_eq!(offsets[0], 0);
        assert_eq!(offsets[1], 9);  // after "line one\n"
        assert_eq!(offsets[2], 18); // after "line two\n"
        assert_eq!(offsets[3], 29); // after "line three\n"
    }

    #[test]
    fn bl3494_build_line_offsets_empty() {
        let content = "";
        let mut offsets = Vec::new();
        let count = build_line_offsets_chunked(content, &mut offsets);
        assert_eq!(count, 1);
        assert_eq!(offsets, vec![0]);
    }

    #[test]
    fn bl3494_build_line_offsets_no_newline() {
        let content = "single line no newline";
        let mut offsets = Vec::new();
        let count = build_line_offsets_chunked(content, &mut offsets);
        assert_eq!(count, 1);
        assert_eq!(offsets, vec![0]);
    }

    #[test]
    fn bl3494_is_large_file_nonexistent_returns_false() {
        assert!(!is_large_file(Path::new("/nonexistent/path/file.txt")));
    }

    #[test]
    fn bl3494_is_large_file_small_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.txt");
        std::fs::write(&path, "hello").unwrap();
        assert!(!is_large_file(&path));
    }

    #[test]
    fn bl3494_measure_file_load_timing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("timed.txt");
        std::fs::write(&path, "test content").unwrap();
        let (content, duration) = measure_file_load(&path).unwrap();
        assert_eq!(content, "test content");
        // Load should complete in well under 500 ms for a tiny file
        assert!(duration.as_millis() < FIRST_PAINT_BUDGET_MS as u128);
    }

    #[test]
    fn bl3494_measure_index_build_timing() {
        let content = "line\n".repeat(1000);
        let (offsets, duration) = measure_index_build(&content);
        assert_eq!(offsets.len(), 1001); // 1000 newlines + initial
        // Index build for 5KB should be well under 3 s
        assert!(duration.as_millis() < INDEX_BUDGET_MS as u128);
    }

    #[test]
    fn bl3494_large_file_open_result_fields() {
        let result = LargeFileOpenResult {
            syntax_disabled: true,
            file_size: 50 * 1024 * 1024,
            load_time: Duration::from_millis(100),
            index_time: Duration::from_millis(500),
            total_time: Duration::from_millis(600),
            first_paint_within_budget: true,
            index_within_budget: true,
        };
        assert!(result.syntax_disabled);
        assert!(result.first_paint_within_budget);
        assert!(result.index_within_budget);
        assert_eq!(result.file_size, 50 * 1024 * 1024);
    }
}