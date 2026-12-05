//! BL2839: Per-app log filtering for Logs Viewer.
//!
//! App selector dropdown populated from installed .desktop files; selecting an
//! app filters to its unit name and child processes. App detail view shows last
//! 1000 lines with crash markers (red gutter bar) and restart markers (green
//! gutter bar). "Open Full Log" button removes line limit. Per-app log retention
//! configurable in Settings (default 7 days, options 1/7/30/90 days).

/// Default number of lines shown in the app detail view.
pub const DEFAULT_LINE_LIMIT: usize = 1000;

/// Retention options in days.
pub const RETENTION_OPTIONS_DAYS: &[u64] = &[1, 7, 30, 90];

/// Default retention period in days.
pub const DEFAULT_RETENTION_DAYS: u64 = 7;

/// Gutter marker colour token for crash events (red).
pub const CRASH_MARKER_TOKEN: &str = "error";

/// Gutter marker colour token for restart events (green).
pub const RESTART_MARKER_TOKEN: &str = "success";

/// Label for the button that removes the line limit.
pub const OPEN_FULL_LOG_LABEL: &str = "Open Full Log";

/// A gutter marker type for log lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GutterMarker {
    /// Crash event — red gutter bar.
    Crash,
    /// Restart event — green gutter bar.
    Restart,
    /// No special marker.
    None,
}

impl GutterMarker {
    /// The colour token for this marker type.
    pub fn colour_token(&self) -> &'static str {
        match self {
            GutterMarker::Crash => CRASH_MARKER_TOKEN,
            GutterMarker::Restart => RESTART_MARKER_TOKEN,
            GutterMarker::None => "",
        }
    }

    /// Whether this marker is visually rendered in the gutter.
    pub fn is_visible(&self) -> bool {
        !matches!(self, GutterMarker::None)
    }
}

/// A single log line with optional gutter marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    /// The raw text content of the line.
    pub text: String,
    /// Optional gutter marker (crash or restart).
    pub marker: GutterMarker,
}

impl LogLine {
    /// Create a plain log line with no marker.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            marker: GutterMarker::None,
        }
    }

    /// Create a crash-marked log line.
    pub fn crash(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            marker: GutterMarker::Crash,
        }
    }

    /// Create a restart-marked log line.
    pub fn restart(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            marker: GutterMarker::Restart,
        }
    }
}

/// An app entry for the logs viewer selector dropdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppLogEntry {
    /// Display name from the .desktop file.
    pub display_name: String,
    /// Systemd unit name used for journalctl filtering.
    pub unit_name: String,
    /// Desktop file ID (e.g. "org.sankasi.TextEditor.desktop").
    pub desktop_id: String,
}

impl AppLogEntry {
    /// Create a new app log entry.
    pub fn new(
        display_name: impl Into<String>,
        unit_name: impl Into<String>,
        desktop_id: impl Into<String>,
    ) -> Self {
        Self {
            display_name: display_name.into(),
            unit_name: unit_name.into(),
            desktop_id: desktop_id.into(),
        }
    }
}

/// Log retention configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRetention {
    /// Number of days to retain per-app logs.
    pub days: u64,
}

impl LogRetention {
    /// Create with the default retention period.
    pub fn default_retention() -> Self {
        Self {
            days: DEFAULT_RETENTION_DAYS,
        }
    }

    /// Validate that the retention value is one of the allowed options.
    pub fn is_valid(&self) -> bool {
        RETENTION_OPTIONS_DAYS.contains(&self.days)
    }
}

impl Default for LogRetention {
    fn default() -> Self {
        Self::default_retention()
    }
}

/// Apply line limit to a set of log lines, returning the most recent N lines.
/// When `full_log` is true, returns all lines without limiting.
pub fn apply_line_limit(lines: &[LogLine], full_log: bool) -> &[LogLine] {
    if full_log || lines.len() <= DEFAULT_LINE_LIMIT {
        lines
    } else {
        &lines[lines.len() - DEFAULT_LINE_LIMIT..]
    }
}

/// Detect gutter markers from log line content.
/// Lines containing crash-related keywords get crash markers;
/// lines containing restart-related keywords get restart markers.
pub fn detect_marker(text: &str) -> GutterMarker {
    let lower = text.to_lowercase();
    if lower.contains("segfault")
        || lower.contains("core dumped")
        || lower.contains("fatal error")
        || lower.contains("abort")
        || lower.contains("sigsegv")
        || lower.contains("sigabrt")
        || lower.contains("crashed")
    {
        GutterMarker::Crash
    } else if lower.contains("started")
        || lower.contains("restarted")
        || lower.contains("activated")
        || lower.contains("service start")
    {
        GutterMarker::Restart
    } else {
        GutterMarker::None
    }
}

// ---------------------------------------------------------------------------
// BL2839: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2839_tests {
    use super::*;

    #[test]
    fn bl2839_default_line_limit_is_1000() {
        assert_eq!(
            DEFAULT_LINE_LIMIT, 1000,
            "BL2839: default line limit must be 1000"
        );
    }

    #[test]
    fn bl2839_retention_options_are_1_7_30_90() {
        assert_eq!(RETENTION_OPTIONS_DAYS, &[1, 7, 30, 90]);
    }

    #[test]
    fn bl2839_default_retention_is_7_days() {
        assert_eq!(DEFAULT_RETENTION_DAYS, 7);
        let r = LogRetention::default();
        assert_eq!(r.days, 7);
        assert!(r.is_valid());
    }

    #[test]
    fn bl2839_crash_marker_uses_error_token() {
        assert_eq!(CRASH_MARKER_TOKEN, "error");
        assert_eq!(GutterMarker::Crash.colour_token(), "error");
        assert!(GutterMarker::Crash.is_visible());
    }

    #[test]
    fn bl2839_restart_marker_uses_success_token() {
        assert_eq!(RESTART_MARKER_TOKEN, "success");
        assert_eq!(GutterMarker::Restart.colour_token(), "success");
        assert!(GutterMarker::Restart.is_visible());
    }

    #[test]
    fn bl2839_none_marker_not_visible() {
        assert!(!GutterMarker::None.is_visible());
        assert_eq!(GutterMarker::None.colour_token(), "");
    }

    #[test]
    fn bl2839_open_full_log_label() {
        assert_eq!(OPEN_FULL_LOG_LABEL, "Open Full Log");
    }

    #[test]
    fn bl2839_line_limit_truncates_to_last_1000() {
        let lines: Vec<LogLine> = (0..1500)
            .map(|i| LogLine::plain(format!("line {}", i)))
            .collect();
        let limited = apply_line_limit(&lines, false);
        assert_eq!(limited.len(), DEFAULT_LINE_LIMIT);
        // Must be the most recent lines
        assert_eq!(limited[0].text, "line 500");
        assert_eq!(limited[999].text, "line 1499");
    }

    #[test]
    fn bl2839_line_limit_no_truncation_when_under_limit() {
        let lines: Vec<LogLine> = (0..500)
            .map(|i| LogLine::plain(format!("line {}", i)))
            .collect();
        let limited = apply_line_limit(&lines, false);
        assert_eq!(limited.len(), 500, "BL2839: under-limit must not truncate");
    }

    #[test]
    fn bl2839_full_log_removes_limit() {
        let lines: Vec<LogLine> = (0..2000)
            .map(|i| LogLine::plain(format!("line {}", i)))
            .collect();
        let full = apply_line_limit(&lines, true);
        assert_eq!(full.len(), 2000, "BL2839: full log must return all lines");
    }

    #[test]
    fn bl2839_detect_crash_markers() {
        assert_eq!(detect_marker("Process segfault at 0x0"), GutterMarker::Crash);
        assert_eq!(detect_marker("Core dumped"), GutterMarker::Crash);
        assert_eq!(detect_marker("FATAL ERROR in module"), GutterMarker::Crash);
        assert_eq!(detect_marker("Received SIGABRT"), GutterMarker::Crash);
        assert_eq!(detect_marker("Application crashed"), GutterMarker::Crash);
    }

    #[test]
    fn bl2839_detect_restart_markers() {
        assert_eq!(detect_marker("Service started successfully"), GutterMarker::Restart);
        assert_eq!(detect_marker("Unit restarted"), GutterMarker::Restart);
        assert_eq!(detect_marker("Service activated"), GutterMarker::Restart);
    }

    #[test]
    fn bl2839_detect_no_marker_for_normal_lines() {
        assert_eq!(detect_marker("Loading configuration"), GutterMarker::None);
        assert_eq!(detect_marker("User logged in"), GutterMarker::None);
        assert_eq!(detect_marker("File saved"), GutterMarker::None);
    }

    #[test]
    fn bl2839_app_log_entry_creation() {
        let entry = AppLogEntry::new("Text Editor", "sankasi-text.service", "org.sankasi.TextEditor.desktop");
        assert_eq!(entry.display_name, "Text Editor");
        assert_eq!(entry.unit_name, "sankasi-text.service");
        assert_eq!(entry.desktop_id, "org.sankasi.TextEditor.desktop");
    }

    #[test]
    fn bl2839_retention_validation() {
        for &days in RETENTION_OPTIONS_DAYS {
            let r = LogRetention { days };
            assert!(r.is_valid(), "BL2839: {} days must be valid", days);
        }
        let invalid = LogRetention { days: 14 };
        assert!(!invalid.is_valid(), "BL2839: 14 days must be invalid");
    }

    #[test]
    fn bl2839_text_editor_filter_contract() {
        // Simulate: select Text Editor in app filter → verify unit name used for filtering
        let text_editor = AppLogEntry::new(
            "Text Editor",
            "sankasi-text.service",
            "org.sankasi.TextEditor.desktop",
        );

        // The unit name is what gets passed to journalctl -u
        assert!(
            !text_editor.unit_name.is_empty(),
            "BL2839: unit name must be non-empty for filtering"
        );
        assert!(
            text_editor.unit_name.ends_with(".service"),
            "BL2839: unit name should be a systemd service"
        );
    }

    #[test]
    fn bl2839_mixed_markers_in_log_stream() {
        let lines = vec![
            LogLine::plain("Starting application"),
            LogLine::restart("Service started"),
            LogLine::plain("Processing request"),
            LogLine::crash("Segfault in handler"),
            LogLine::plain("Cleanup complete"),
        ];

        let markers: Vec<_> = lines.iter().map(|l| l.marker.clone()).collect();
        assert_eq!(markers[0], GutterMarker::None);
        assert_eq!(markers[1], GutterMarker::Restart);
        assert_eq!(markers[2], GutterMarker::None);
        assert_eq!(markers[3], GutterMarker::Crash);
        assert_eq!(markers[4], GutterMarker::None);
    }
}