//! BL3540: Logs Viewer leftover features from BL2838/BL2839.
//!
//! Implements five pieces left unbuilt:
//! 1. Custom date-range dialog for the time-range menu (section 2)
//! 2. App icon in the app selector's 16 px slot (from .desktop file)
//! 3. Per-app log retention control (default 7 days, options 1/7/30/90)
//! 4. Export save dialog with format picker (saves to Downloads)
//! 5. Vertical scrolling of the detail pane's message (4 px scrollbar)
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// 1. Custom date-range dialog
// ---------------------------------------------------------------------------

/// BL3540: state for the custom date-range dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomDateRange {
    /// Start date as "YYYY-MM-DD" string.
    pub start_date: String,
    /// End date as "YYYY-MM-DD" string.
    pub end_date: String,
    /// Whether the dialog is currently open.
    pub open: bool,
}

impl CustomDateRange {
    pub fn new() -> Self {
        Self {
            start_date: String::new(),
            end_date: String::new(),
            open: false,
        }
    }

    /// Open the dialog with today as default end date.
    pub fn open_dialog(&mut self) {
        self.open = true;
        if self.end_date.is_empty() {
            self.end_date = today_date_string();
        }
    }

    /// Close the dialog without applying.
    pub fn cancel(&mut self) {
        self.open = false;
    }

    /// Apply the date range and close the dialog. Returns (start, end) if valid.
    pub fn apply(&mut self) -> Option<(String, String)> {
        if self.start_date.is_empty() || self.end_date.is_empty() {
            return None;
        }
        if !is_valid_date(&self.start_date) || !is_valid_date(&self.end_date) {
            return None;
        }
        self.open = false;
        Some((self.start_date.clone(), self.end_date.clone()))
    }

    /// Set the start date field.
    pub fn set_start(&mut self, date: &str) {
        self.start_date = date.to_string();
    }

    /// Set the end date field.
    pub fn set_end(&mut self, date: &str) {
        self.end_date = date.to_string();
    }
}

impl Default for CustomDateRange {
    fn default() -> Self {
        Self::new()
    }
}

/// Format today's date as "YYYY-MM-DD".
fn today_date_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = secs / 86400;
    days_to_ymd(days)
}

/// Convert days since Unix epoch to "YYYY-MM-DD" string.
fn days_to_ymd(days: u64) -> String {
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
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// "YYYY-MM-DD" (UTC) to microseconds since the epoch at 00:00:00; None for a date that does not exist.
pub fn date_to_us(s: &str) -> Option<u64> {
    if !is_valid_date(s) {
        return None;
    }
    let p: Vec<i64> = s.split('-').filter_map(|x| x.parse().ok()).collect();
    let (y, m, d) = (p[0], p[1], p[2]);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    u64::try_from(days).ok().map(|d| d * 86_400 * 1_000_000)
}

/// Microseconds since the epoch to "YYYY-MM-DD" (UTC).
pub fn us_to_date(us: u64) -> String {
    days_to_ymd(us / 86_400_000_000)
}

/// Validate a "YYYY-MM-DD" date string.
fn is_valid_date(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return false;
    }
    let year: u32 = match parts[0].parse() {
        Ok(y) if y >= 1970 && y <= 2100 => y,
        _ => return false,
    };
    let month: u32 = match parts[1].parse() {
        Ok(m) if m >= 1 && m <= 12 => m,
        _ => return false,
    };
    let day: u32 = match parts[2].parse() {
        Ok(d) if d >= 1 && d <= 31 => d,
        _ => return false,
    };
    let max_day = match month {
        2 => if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) { 29 } else { 28 },
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= max_day
}

// ---------------------------------------------------------------------------
// 2. App icon resolution from .desktop file
// ---------------------------------------------------------------------------

/// BL3540: resolve the icon name from a .desktop file for the app selector's 16 px slot.
pub fn app_icon_from_desktop(desktop_id: &str) -> Option<String> {
    app_icon_in(&desktop_search_paths(), desktop_id)
}

/// The Icon= of `desktop_id` in the first of `dirs` that has it.
pub fn app_icon_in(paths: &[PathBuf], desktop_id: &str) -> Option<String> {
    for dir in paths {
        let path = dir.join(desktop_id);
        if let Some(icon) = read_desktop_icon(&path) {
            return Some(icon);
        }
    }
    None
}

/// Standard XDG directories to search for .desktop files.
fn desktop_search_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        paths.push(PathBuf::from(&home).join(".local/share/applications"));
    }
    paths.push(PathBuf::from("/usr/share/applications"));
    paths.push(PathBuf::from("/usr/local/share/applications"));
    paths
}

/// Read the Icon= line from a .desktop file.
fn read_desktop_icon(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if let Some(value) = line.strip_prefix("Icon=") {
            let v = value.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// BL3540: the logs-viewer's own icon name from its .desktop file.
pub const LOGS_VIEWER_ICON: &str = "sankasi-logs-viewer";

// ---------------------------------------------------------------------------
// 3. Per-app log retention control
// ---------------------------------------------------------------------------

/// BL3540: allowed retention options in days (1, 7, 30, 90).
pub const RETENTION_OPTIONS: &[u64] = &[1, 7, 30, 90];

/// BL3540: default retention period in days.
pub const DEFAULT_RETENTION_DAYS: u64 = 7;

/// BL3540: display labels for retention options.
pub const RETENTION_LABELS: &[&str] = &["1 day", "7 days", "30 days", "90 days"];

/// BL3540: save retention setting to the config file.
pub fn save_retention(path: &Path, days: u64) -> Result<(), String> {
    if !RETENTION_OPTIONS.contains(&days) {
        return Err(format!("Invalid retention value: {} (must be one of {:?})", days, RETENTION_OPTIONS));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {}", e))?;
    }
    let json = serde_json::json!({ "retention_days": days });
    std::fs::write(path, serde_json::to_string_pretty(&json).unwrap())
        .map_err(|e| format!("Failed to write config: {}", e))
}

/// BL3540: get the index into RETENTION_OPTIONS for a given days value.
pub fn retention_option_index(days: u64) -> usize {
    RETENTION_OPTIONS.iter().position(|&d| d == days).unwrap_or(1)
}

// ---------------------------------------------------------------------------
// 4. Export save dialog with format picker
// ---------------------------------------------------------------------------

/// BL3540: export format options for the save dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportDialogFormat {
    Text,
    Json,
}

impl ExportDialogFormat {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Text => "Plain text (.txt)",
            Self::Json => "JSON (.json)",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Text => "txt",
            Self::Json => "json",
        }
    }
}

/// BL3540: state for the export save dialog.
#[derive(Clone, Debug)]
pub struct ExportSaveDialog {
    pub open: bool,
    pub format: ExportDialogFormat,
    pub filename: String,
    pub directory: PathBuf,
}

impl ExportSaveDialog {
    pub fn new() -> Self {
        Self {
            open: false,
            format: ExportDialogFormat::Text,
            filename: default_export_filename(),
            directory: export_directory(),
        }
    }

    pub fn open_dialog(&mut self) {
        self.open = true;
        self.filename = default_export_filename();
        self.directory = export_directory();
    }

    pub fn cancel(&mut self) {
        self.open = false;
    }

    pub fn confirm(&mut self) -> Option<PathBuf> {
        if !self.open {
            return None;
        }
        self.open = false;
        Some(self.directory.join(&self.filename))
    }

    pub fn toggle_format(&mut self) {
        self.format = match self.format {
            ExportDialogFormat::Text => ExportDialogFormat::Json,
            ExportDialogFormat::Json => ExportDialogFormat::Text,
        };
        if let Some(stem) = self.filename.rsplit_once('.').map(|(s, _)| s) {
            self.filename = format!("{}.{}", stem, self.format.extension());
        }
    }

    pub fn set_format(&mut self, format: ExportDialogFormat) {
        self.format = format;
        if let Some(stem) = self.filename.rsplit_once('.').map(|(s, _)| s) {
            self.filename = format!("{}.{}", stem, format.extension());
        }
    }
}

impl Default for ExportSaveDialog {
    fn default() -> Self {
        Self::new()
    }
}

fn default_export_filename() -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("logs-export-{}.txt", ts)
}

fn export_directory() -> PathBuf {
    std::env::var_os("XDG_DOWNLOAD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join("Downloads")
        })
}

// ---------------------------------------------------------------------------
// 5. Detail pane vertical scroll
// ---------------------------------------------------------------------------

/// BL3540: scrollbar width in pixels.
pub const SCROLLBAR_WIDTH_PX: u32 = 4;
/// BL3540: scrollbar track colour token.
pub const SCROLLBAR_TRACK_TOKEN: &str = "border";
/// BL3540: scrollbar thumb colour token.
pub const SCROLLBAR_THUMB_TOKEN: &str = "text_muted";

/// BL3540: vertical scroll state for the detail pane's message area.
#[derive(Clone, Debug, Default)]
pub struct DetailScroll {
    pub offset: usize,
    pub total_lines: usize,
    pub visible_lines: usize,
}

impl DetailScroll {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, total_lines: usize, visible_lines: usize) {
        self.total_lines = total_lines;
        self.visible_lines = visible_lines.max(1);
        self.clamp();
    }

    pub fn scroll_up(&mut self, n: usize) {
        self.offset = self.offset.saturating_sub(n);
    }

    pub fn scroll_down(&mut self, n: usize) {
        self.offset = self.offset.saturating_add(n);
        self.clamp();
    }

    pub fn reset(&mut self) {
        self.offset = 0;
    }

    pub fn needs_scroll(&self) -> bool {
        self.total_lines > self.visible_lines
    }

    pub fn visible_fraction(&self) -> f64 {
        if self.total_lines == 0 { 1.0 } else { (self.visible_lines as f64 / self.total_lines as f64).min(1.0) }
    }

    pub fn scroll_progress(&self) -> f64 {
        let max_offset = self.total_lines.saturating_sub(self.visible_lines);
        if max_offset == 0 { 0.0 } else { self.offset as f64 / max_offset as f64 }
    }

    pub fn thumb_rect(&self, container_height: u32) -> (u32, u32) {
        if !self.needs_scroll() { return (0, container_height); }
        let thumb_h = ((self.visible_fraction() * container_height as f64).round() as u32).max(20);
        let track_space = container_height.saturating_sub(thumb_h);
        let thumb_y = (self.scroll_progress() * track_space as f64).round() as u32;
        (thumb_y, thumb_h)
    }

    fn clamp(&mut self) {
        let max = self.total_lines.saturating_sub(self.visible_lines);
        self.offset = self.offset.min(max);
    }
}

#[cfg(test)]
mod bl3540_tests {
    use super::*;

    #[test]
    fn bl3540_custom_date_range_opens_and_closes() {
        let mut dr = CustomDateRange::new();
        assert!(!dr.open);
        dr.open_dialog();
        assert!(dr.open);
        assert!(!dr.end_date.is_empty());
        dr.cancel();
        assert!(!dr.open);
    }

    #[test]
    fn bl3540_custom_date_range_apply_validates() {
        let mut dr = CustomDateRange::new();
        dr.open_dialog();
        assert!(dr.apply().is_none());
        dr.set_start("2026-11-01");
        dr.set_end("2026-11-30");
        let result = dr.apply();
        assert!(result.is_some());
        let (s, e) = result.unwrap();
        assert_eq!(s, "2026-11-01");
        assert_eq!(e, "2026-11-30");
        assert!(!dr.open);
    }

    #[test]
    fn bl3540_custom_date_range_rejects_invalid() {
        let mut dr = CustomDateRange::new();
        dr.open_dialog();
        dr.set_start("not-a-date");
        dr.set_end("2026-11-30");
        assert!(dr.apply().is_none());
    }

    #[test]
    fn bl3540_date_validation() {
        assert!(is_valid_date("2026-01-01"));
        assert!(is_valid_date("2024-02-29"));
        assert!(!is_valid_date("2025-02-29"));
        assert!(!is_valid_date("2026-13-01"));
        assert!(!is_valid_date("2026-00-01"));
        assert!(!is_valid_date("abc"));
    }

    #[test]
    fn bl3540_logs_viewer_icon_constant() {
        assert_eq!(LOGS_VIEWER_ICON, "sankasi-logs-viewer");
    }

    #[test]
    fn bl3540_app_icon_nonexistent_returns_none() {
        assert!(app_icon_from_desktop("nonexistent-app.desktop").is_none());
    }

    #[test]
    fn bl3540_retention_options_are_correct() {
        assert_eq!(RETENTION_OPTIONS, &[1, 7, 30, 90]);
        assert_eq!(DEFAULT_RETENTION_DAYS, 7);
        assert_eq!(RETENTION_LABELS.len(), RETENTION_OPTIONS.len());
    }

    #[test]
    fn bl3540_retention_option_index() {
        assert_eq!(retention_option_index(1), 0);
        assert_eq!(retention_option_index(7), 1);
        assert_eq!(retention_option_index(30), 2);
        assert_eq!(retention_option_index(90), 3);
        assert_eq!(retention_option_index(14), 1);
    }

    #[test]
    fn bl3540_save_retention_validates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test-config.json");
        assert!(save_retention(&path, 7).is_ok());
        assert!(save_retention(&path, 14).is_err());
        assert!(save_retention(&path, 1).is_ok());
        assert!(save_retention(&path, 90).is_ok());
    }

    #[test]
    fn bl3540_save_retention_writes_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("retention.json");
        save_retention(&path, 30).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert_eq!(v["retention_days"], 30);
    }

    #[test]
    fn bl3540_export_dialog_opens_and_closes() {
        let mut dlg = ExportSaveDialog::new();
        assert!(!dlg.open);
        dlg.open_dialog();
        assert!(dlg.open);
        assert!(!dlg.filename.is_empty());
        dlg.cancel();
        assert!(!dlg.open);
    }

    #[test]
    fn bl3540_export_dialog_format_toggle() {
        let mut dlg = ExportSaveDialog::new();
        assert_eq!(dlg.format, ExportDialogFormat::Text);
        dlg.toggle_format();
        assert_eq!(dlg.format, ExportDialogFormat::Json);
        assert!(dlg.filename.ends_with(".json"));
        dlg.toggle_format();
        assert_eq!(dlg.format, ExportDialogFormat::Text);
        assert!(dlg.filename.ends_with(".txt"));
    }

    #[test]
    fn bl3540_export_dialog_confirm_returns_path() {
        let mut dlg = ExportSaveDialog::new();
        dlg.open_dialog();
        let path = dlg.confirm();
        assert!(path.is_some());
        assert!(!dlg.open);
    }

    #[test]
    fn bl3540_export_directory_is_downloads() {
        let dir = export_directory();
        assert!(dir.to_string_lossy().contains("Downloads") || dir.to_string_lossy().contains("/tmp"));
    }

    #[test]
    fn bl3540_detail_scroll_defaults() {
        let s = DetailScroll::new();
        assert_eq!(s.offset, 0);
        assert!(!s.needs_scroll());
    }

    #[test]
    fn bl3540_detail_scroll_no_scroll_when_fits() {
        let mut s = DetailScroll::new();
        s.update(5, 10);
        assert!(!s.needs_scroll());
        assert_eq!(s.scroll_progress(), 0.0);
    }

    #[test]
    fn bl3540_detail_scroll_when_content_exceeds() {
        let mut s = DetailScroll::new();
        s.update(20, 7);
        assert!(s.needs_scroll());
        assert_eq!(s.offset, 0);
        s.scroll_down(5);
        assert_eq!(s.offset, 5);
        s.scroll_down(100);
        assert_eq!(s.offset, 13);
        s.scroll_up(3);
        assert_eq!(s.offset, 10);
    }

    #[test]
    fn bl3540_detail_scroll_reset() {
        let mut s = DetailScroll::new();
        s.update(20, 7);
        s.scroll_down(10);
        assert!(s.offset > 0);
        s.reset();
        assert_eq!(s.offset, 0);
    }

    #[test]
    fn bl3540_detail_scroll_thumb_rect() {
        let mut s = DetailScroll::new();
        s.update(20, 7);
        let (y, h) = s.thumb_rect(100);
        assert!(h > 0);
        assert!(y + h <= 100);
        assert_eq!(y, 0);
        s.scroll_down(100);
        let (y2, h2) = s.thumb_rect(100);
        assert_eq!(h, h2);
        assert!(y2 > y);
    }

    #[test]
    fn bl3540_scrollbar_constants() {
        assert_eq!(SCROLLBAR_WIDTH_PX, 4);
        assert_eq!(SCROLLBAR_TRACK_TOKEN, "border");
        assert_eq!(SCROLLBAR_THUMB_TOKEN, "text_muted");
    }
}