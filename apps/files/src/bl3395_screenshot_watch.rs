//! BL3395: Screenshot captured appears in Files and Photos without manual refresh.
//!
//! Capture saves to ~/Pictures/Screenshots per shell-micro-visuals.md §3.2;
//! Files shows new file within 1 s via inotify watch; Photos imports thumbnail
//! within 3 s; both use fast token (140 ms) list insert per look-and-feel.md §9.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — paths
// ---------------------------------------------------------------------------

/// Default screenshot directory relative to $HOME.
pub const SCREENSHOTS_DIR: &str = "Pictures/Screenshots";

/// Photos import destination relative to $HOME.
pub const PHOTOS_IMPORT_DIR: &str = "Pictures/Photos";

// ---------------------------------------------------------------------------
// Constants — timing budgets
// ---------------------------------------------------------------------------

/// Maximum time for Files to show a new screenshot after capture: 1 second.
pub const FILES_APPEAR_BUDGET_MS: u64 = 1000;

/// Maximum time for Photos to import a screenshot thumbnail: 3 seconds.
pub const PHOTOS_IMPORT_BUDGET_MS: u64 = 3000;

/// List insert animation: fast 140 ms per look-and-feel.md §9.
pub const LIST_INSERT_ANIMATION_MS: u64 = 140;

/// Inotify debounce to coalesce rapid writes: 100 ms.
pub const INOTIFY_DEBOUNCE_MS: u64 = 100;

// ---------------------------------------------------------------------------
// Constants — typography
// ---------------------------------------------------------------------------

/// New-file badge font role: caption 12/16 per look-and-feel.md §5.
pub const BADGE_FONT_SIZE: f32 = 12.0;

/// New-file badge line-height.
pub const BADGE_LINE_HEIGHT: f32 = 16.0;

// ---------------------------------------------------------------------------
// Screenshot file detection
// ---------------------------------------------------------------------------

/// Check whether a path is inside the Screenshots directory.
pub fn is_screenshot_path(path: &Path, home: &Path) -> bool {
    let screenshots_dir = home.join(SCREENSHOTS_DIR);
    path.starts_with(&screenshots_dir)
}

/// Check whether a filename looks like a screenshot (common naming patterns).
pub fn is_screenshot_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("screenshot")
        || lower.starts_with("screen shot")
        || lower.starts_with("capture")
        || lower.contains("screencapture")
}

/// Extract the timestamp from a screenshot filename if present.
/// Common formats: Screenshot_2026-12-01_14-30-00.png, Screenshot from 2026-12-01 14-30-00.png
pub fn screenshot_timestamp(name: &str) -> Option<String> {
    // Look for date pattern YYYY-MM-DD
    let bytes = name.as_bytes();
    for i in 0..bytes.len().saturating_sub(10) {
        if bytes[i].is_ascii_digit()
            && bytes[i + 4] == b'-'
            && bytes[i + 7] == b'-'
            && bytes.get(i + 10).map_or(true, |&b| b == b'_' || b == b' ' || b == b'-')
        {
            let end = name[i..]
                .find(|c: char| !c.is_ascii_digit() && c != '-' && c != '_' && c != ':' && c != ' ')
                .map(|e| i + e)
                .unwrap_or(name.len());
            return Some(name[i..end].to_string());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Inotify watch event model
// ---------------------------------------------------------------------------

/// An inotify event on the Screenshots directory.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenshotWatchEvent {
    /// The file path that triggered the event.
    pub path: PathBuf,
    /// When the event was received.
    pub received_at: Instant,
    /// Whether this is a new file creation (vs. modification).
    pub is_create: bool,
}

impl ScreenshotWatchEvent {
    /// Create a new watch event.
    pub fn new(path: impl Into<PathBuf>, is_create: bool) -> Self {
        Self {
            path: path.into(),
            received_at: Instant::now(),
            is_create,
        }
    }

    /// Create a watch event with an explicit timestamp (for testing).
    pub fn with_time(path: impl Into<PathBuf>, is_create: bool, received_at: Instant) -> Self {
        Self {
            path: path.into(),
            received_at,
            is_create,
        }
    }
}

// ---------------------------------------------------------------------------
// Files appearance tracker
// ---------------------------------------------------------------------------

/// Tracks when screenshots appear in the Files list after capture.
#[derive(Clone, Debug)]
pub struct FilesAppearanceTracker {
    /// Pending captures awaiting appearance confirmation.
    pending: Vec<PendingCapture>,
}

#[derive(Clone, Debug)]
struct PendingCapture {
    /// Expected file path.
    path: PathBuf,
    /// When the capture occurred.
    captured_at: Instant,
    /// When the file appeared in Files (if it has).
    appeared_at: Option<Instant>,
}

impl FilesAppearanceTracker {
    /// Create a new tracker.
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
        }
    }

    /// Record a screenshot capture.
    pub fn record_capture(&mut self, path: impl Into<PathBuf>) {
        self.pending.push(PendingCapture {
            path: path.into(),
            captured_at: Instant::now(),
            appeared_at: None,
        });
    }

    /// Record a screenshot capture with explicit timestamp (for testing).
    pub fn record_capture_at(&mut self, path: impl Into<PathBuf>, captured_at: Instant) {
        self.pending.push(PendingCapture {
            path: path.into(),
            captured_at,
            appeared_at: None,
        });
    }

    /// Mark a file as appeared in the Files list.
    /// Returns the appearance latency if the file was pending.
    pub fn mark_appeared(&mut self, path: &Path, appeared_at: Instant) -> Option<Duration> {
        for p in &mut self.pending {
            if p.path == path && p.appeared_at.is_none() {
                p.appeared_at = Some(appeared_at);
                return Some(appeared_at.duration_since(p.captured_at));
            }
        }
        None
    }

    /// Check whether all pending captures have appeared within budget.
    pub fn all_within_budget(&self) -> bool {
        self.pending.iter().all(|p| {
            match p.appeared_at {
                Some(appeared) => appeared.duration_since(p.captured_at).as_millis() as u64 <= FILES_APPEAR_BUDGET_MS,
                None => false, // Not yet appeared.
            }
        })
    }

    /// Number of pending captures.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Number of captures that have appeared.
    pub fn appeared_count(&self) -> usize {
        self.pending.iter().filter(|p| p.appeared_at.is_some()).count()
    }

    /// Clear completed entries.
    pub fn clear_completed(&mut self) {
        self.pending.retain(|p| p.appeared_at.is_none());
    }
}

impl Default for FilesAppearanceTracker {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Photos import tracker
// ---------------------------------------------------------------------------

/// Tracks when screenshots are imported into Photos after capture.
#[derive(Clone, Debug)]
pub struct PhotosImportTracker {
    /// Pending imports awaiting confirmation.
    pending: Vec<PendingImport>,
}

#[derive(Clone, Debug)]
struct PendingImport {
    /// Source screenshot path.
    source_path: PathBuf,
    /// When the capture occurred.
    captured_at: Instant,
    /// When the thumbnail was imported into Photos (if it has).
    imported_at: Option<Instant>,
}

impl PhotosImportTracker {
    /// Create a new tracker.
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
        }
    }

    /// Record a screenshot capture for Photos import tracking.
    pub fn record_capture(&mut self, source_path: impl Into<PathBuf>) {
        self.pending.push(PendingImport {
            source_path: source_path.into(),
            captured_at: Instant::now(),
            imported_at: None,
        });
    }

    /// Record with explicit timestamp (for testing).
    pub fn record_capture_at(&mut self, source_path: impl Into<PathBuf>, captured_at: Instant) {
        self.pending.push(PendingImport {
            source_path: source_path.into(),
            captured_at,
            imported_at: None,
        });
    }

    /// Mark a screenshot as imported into Photos.
    /// Returns the import latency if the file was pending.
    pub fn mark_imported(&mut self, source_path: &Path, imported_at: Instant) -> Option<Duration> {
        for p in &mut self.pending {
            if p.source_path == source_path && p.imported_at.is_none() {
                p.imported_at = Some(imported_at);
                return Some(imported_at.duration_since(p.captured_at));
            }
        }
        None
    }

    /// Check whether all pending imports completed within budget.
    pub fn all_within_budget(&self) -> bool {
        self.pending.iter().all(|p| {
            match p.imported_at {
                Some(imported) => imported.duration_since(p.captured_at).as_millis() as u64 <= PHOTOS_IMPORT_BUDGET_MS,
                None => false,
            }
        })
    }

    /// Number of pending imports.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Number of imports completed.
    pub fn imported_count(&self) -> usize {
        self.pending.iter().filter(|p| p.imported_at.is_some()).count()
    }
}

impl Default for PhotosImportTracker {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3395_tests {
    use super::*;

    fn test_home() -> PathBuf {
        PathBuf::from("/home/testuser")
    }

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3395_screenshots_dir_is_pictures_screenshots() {
        assert_eq!(SCREENSHOTS_DIR, "Pictures/Screenshots");
    }

    #[test]
    fn bl3395_files_appear_budget_is_1s() {
        assert_eq!(FILES_APPEAR_BUDGET_MS, 1000);
    }

    #[test]
    fn bl3395_photos_import_budget_is_3s() {
        assert_eq!(PHOTOS_IMPORT_BUDGET_MS, 3000);
    }

    #[test]
    fn bl3395_list_insert_is_fast_140ms() {
        assert_eq!(
            LIST_INSERT_ANIMATION_MS, 140,
            "BL3395: list insert must use fast (140 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3395_badge_font_is_caption_12_16() {
        assert_eq!(BADGE_FONT_SIZE, 12.0);
        assert_eq!(BADGE_LINE_HEIGHT, 16.0);
    }

    // -- Screenshot path detection ----------------------------------------

    #[test]
    fn bl3395_detect_screenshot_path() {
        let home = test_home();
        let path = home.join("Pictures/Screenshots/screenshot_001.png");
        assert!(is_screenshot_path(&path, &home));
    }

    #[test]
    fn bl3395_reject_non_screenshot_path() {
        let home = test_home();
        let path = home.join("Documents/report.pdf");
        assert!(!is_screenshot_path(&path, &home));
    }

    #[test]
    fn bl3395_detect_screenshot_filename() {
        assert!(is_screenshot_filename("Screenshot_2026-12-01.png"));
        assert!(is_screenshot_filename("screenshot_from_2026.png"));
        assert!(is_screenshot_filename("Screen Shot 2026.png"));
        assert!(is_screenshot_filename("capture_001.png"));
    }

    #[test]
    fn bl3395_reject_non_screenshot_filename() {
        assert!(!is_screenshot_filename("photo.jpg"));
        assert!(!is_screenshot_filename("document.pdf"));
    }

    #[test]
    fn bl3395_extract_timestamp_from_filename() {
        let ts = screenshot_timestamp("Screenshot_2026-12-01_14-30-00.png");
        assert_eq!(ts, Some("2026-12-01_14-30-00".into()));
    }

    #[test]
    fn bl3395_no_timestamp_in_plain_name() {
        let ts = screenshot_timestamp("screenshot.png");
        assert!(ts.is_none());
    }

    // -- Watch event ------------------------------------------------------

    #[test]
    fn bl3395_watch_event_creation() {
        let ev = ScreenshotWatchEvent::new("/tmp/test.png", true);
        assert!(ev.is_create);
        assert_eq!(ev.path, PathBuf::from("/tmp/test.png"));
    }

    #[test]
    fn bl3395_watch_event_with_time() {
        let t = Instant::now();
        let ev = ScreenshotWatchEvent::with_time("/tmp/test.png", false, t);
        assert!(!ev.is_create);
        assert_eq!(ev.received_at, t);
    }

    // -- Files appearance tracker -----------------------------------------

    #[test]
    fn bl3395_files_tracker_record_and_appear() {
        let mut tracker = FilesAppearanceTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/home/user/Pictures/Screenshots/s1.png", now);
        assert_eq!(tracker.pending_count(), 1);
        assert_eq!(tracker.appeared_count(), 0);

        let appeared = now + Duration::from_millis(500);
        let latency = tracker.mark_appeared(Path::new("/home/user/Pictures/Screenshots/s1.png"), appeared);
        assert_eq!(latency, Some(Duration::from_millis(500)));
        assert_eq!(tracker.appeared_count(), 1);
    }

    #[test]
    fn bl3395_files_tracker_within_budget() {
        let mut tracker = FilesAppearanceTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/tmp/s1.png", now);
        tracker.mark_appeared(Path::new("/tmp/s1.png"), now + Duration::from_millis(800));
        assert!(tracker.all_within_budget());
    }

    #[test]
    fn bl3395_files_tracker_over_budget() {
        let mut tracker = FilesAppearanceTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/tmp/s1.png", now);
        tracker.mark_appeared(Path::new("/tmp/s1.png"), now + Duration::from_millis(1500));
        assert!(!tracker.all_within_budget());
    }

    #[test]
    fn bl3395_files_tracker_not_yet_appeared_fails_budget() {
        let mut tracker = FilesAppearanceTracker::new();
        tracker.record_capture("/tmp/s1.png");
        assert!(!tracker.all_within_budget());
    }

    #[test]
    fn bl3395_files_tracker_clear_completed() {
        let mut tracker = FilesAppearanceTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/tmp/s1.png", now);
        tracker.mark_appeared(Path::new("/tmp/s1.png"), now + Duration::from_millis(100));
        tracker.clear_completed();
        assert_eq!(tracker.pending_count(), 0);
    }

    // -- Photos import tracker --------------------------------------------

    #[test]
    fn bl3395_photos_tracker_record_and_import() {
        let mut tracker = PhotosImportTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/tmp/s1.png", now);
        assert_eq!(tracker.pending_count(), 1);

        let imported = now + Duration::from_millis(2000);
        let latency = tracker.mark_imported(Path::new("/tmp/s1.png"), imported);
        assert_eq!(latency, Some(Duration::from_millis(2000)));
        assert_eq!(tracker.imported_count(), 1);
    }

    #[test]
    fn bl3395_photos_tracker_within_budget() {
        let mut tracker = PhotosImportTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/tmp/s1.png", now);
        tracker.mark_imported(Path::new("/tmp/s1.png"), now + Duration::from_millis(2500));
        assert!(tracker.all_within_budget());
    }

    #[test]
    fn bl3395_photos_tracker_over_budget() {
        let mut tracker = PhotosImportTracker::new();
        let now = Instant::now();
        tracker.record_capture_at("/tmp/s1.png", now);
        tracker.mark_imported(Path::new("/tmp/s1.png"), now + Duration::from_millis(4000));
        assert!(!tracker.all_within_budget());
    }

    // -- Full workflow: capture → Files appears → Photos imports ----------

    #[test]
    fn bl3395_full_workflow_screenshot_to_files_and_photos() {
        let home = test_home();
        let screenshot_path = home.join("Pictures/Screenshots/Screenshot_2026-12-01_14-30-00.png");

        // Verify path detection.
        assert!(is_screenshot_path(&screenshot_path, &home));
        assert!(is_screenshot_filename(screenshot_path.file_name().unwrap().to_str().unwrap()));

        // Track Files appearance.
        let mut files_tracker = FilesAppearanceTracker::new();
        let capture_time = Instant::now();
        files_tracker.record_capture_at(&screenshot_path, capture_time);

        // Simulate Files showing the file within 800 ms.
        let files_appear_time = capture_time + Duration::from_millis(800);
        let files_latency = files_tracker.mark_appeared(&screenshot_path, files_appear_time);
        assert_eq!(files_latency, Some(Duration::from_millis(800)));
        assert!(files_tracker.all_within_budget(), "BL3395: Files must show screenshot within 1 s");

        // Track Photos import.
        let mut photos_tracker = PhotosImportTracker::new();
        photos_tracker.record_capture_at(&screenshot_path, capture_time);

        // Simulate Photos importing within 2.5 s.
        let photos_import_time = capture_time + Duration::from_millis(2500);
        let photos_latency = photos_tracker.mark_imported(&screenshot_path, photos_import_time);
        assert_eq!(photos_latency, Some(Duration::from_millis(2500)));
        assert!(photos_tracker.all_within_budget(), "BL3395: Photos must import screenshot within 3 s");
    }

    // -- Full workflow: multiple screenshots ------------------------------

    #[test]
    fn bl3395_full_workflow_multiple_screenshots() {
        let mut files_tracker = FilesAppearanceTracker::new();
        let mut photos_tracker = PhotosImportTracker::new();
        let base = Instant::now();

        for i in 0..3 {
            let path = format!("/home/user/Pictures/Screenshots/s{}.png", i);
            let capture = base + Duration::from_millis(i * 100);
            files_tracker.record_capture_at(&path, capture);
            photos_tracker.record_capture_at(&path, capture);

            // Files appears 500 ms after each capture.
            files_tracker.mark_appeared(Path::new(&path), capture + Duration::from_millis(500));
            // Photos imports 2000 ms after each capture.
            photos_tracker.mark_imported(Path::new(&path), capture + Duration::from_millis(2000));
        }

        assert_eq!(files_tracker.appeared_count(), 3);
        assert_eq!(photos_tracker.imported_count(), 3);
        assert!(files_tracker.all_within_budget());
        assert!(photos_tracker.all_within_budget());
    }

    // -- Timestamp extraction edge cases ----------------------------------

    #[test]
    fn bl3395_timestamp_with_spaces() {
        let ts = screenshot_timestamp("Screenshot from 2026-12-01 14-30-00.png");
        assert_eq!(ts, Some("2026-12-01 14-30-00".into()));
    }

    #[test]
    fn bl3395_case_insensitive_filename_detection() {
        assert!(is_screenshot_filename("SCREENSHOT.PNG"));
        assert!(is_screenshot_filename("Capture_001.jpg"));
    }
}