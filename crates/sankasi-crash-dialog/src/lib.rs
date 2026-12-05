//! BL2835: Crash dialog layout and content contract.
//!
//! Crash dialog appears within 500 ms of app crash: 480×320 px popover per
//! depth-text-glass-rev1.md §2.1, title "{AppName} stopped unexpectedly"
//! (`title3` 18/24 w650 `text_primary`), body "A crash report has been prepared.
//! You can review it before sending." (`body` 13/18 `text_secondary`), buttons
//! "Don't Send" (secondary), "Preview Report" (secondary), "Send Report"
//! (`accent` fill); dialog does not steal focus if crash occurred in background app.
//!
//! BL2836: Report preview pane — sanitized crash dump display with stack trace,
//! system info, loaded libraries, user comment field, and clipboard copy.

/// Dialog width in logical pixels.
pub const DIALOG_WIDTH_PX: u32 = 480;

/// Dialog height in logical pixels.
pub const DIALOG_HEIGHT_PX: u32 = 320;

/// Maximum time in milliseconds for the dialog to appear after crash.
pub const APPEARANCE_TIMEOUT_MS: u64 = 500;

/// Title font size in px.
pub const TITLE_FONT_SIZE_PX: u32 = 18;

/// Title line height in px.
pub const TITLE_LINE_HEIGHT_PX: u32 = 24;

/// Title font weight.
pub const TITLE_FONT_WEIGHT: u32 = 650;

/// Title colour token reference.
pub const TITLE_COLOUR_TOKEN: &str = "text_primary";

/// Title style name per look-and-feel spec.
pub const TITLE_STYLE: &str = "title3";

/// Body font size in px.
pub const BODY_FONT_SIZE_PX: u32 = 13;

/// Body line height in px.
pub const BODY_LINE_HEIGHT_PX: u32 = 18;

/// Body font weight (normal).
pub const BODY_FONT_WEIGHT: u32 = 400;

/// Body colour token reference.
pub const BODY_COLOUR_TOKEN: &str = "text_secondary";

/// Body style name per look-and-feel spec.
pub const BODY_STYLE: &str = "body";

/// Body text displayed in the crash dialog.
pub const BODY_TEXT: &str = "A crash report has been prepared. You can review it before sending.";

/// Button labels in display order.
pub const BUTTON_DONT_SEND: &str = "Don't Send";
pub const BUTTON_PREVIEW_REPORT: &str = "Preview Report";
pub const BUTTON_SEND_REPORT: &str = "Send Report";

/// The primary action button uses accent fill.
pub const PRIMARY_BUTTON_LABEL: &str = BUTTON_SEND_REPORT;

/// Primary button fill colour token.
pub const PRIMARY_BUTTON_FILL_TOKEN: &str = "accent";

/// Secondary buttons use secondary styling (no accent fill).
pub const SECONDARY_BUTTON_FILL_TOKEN: &str = "secondary";

// ---------------------------------------------------------------------------
// BL2836: Report preview pane constants
// ---------------------------------------------------------------------------

/// Preview pane maximum height in logical pixels (scrollable).
pub const PREVIEW_MAX_HEIGHT_PX: u32 = 400;

/// Stack trace font size in px (monospace).
pub const PREVIEW_STACKTRACE_FONT_SIZE_PX: u32 = 12;

/// Stack trace colour token.
pub const PREVIEW_STACKTRACE_COLOUR_TOKEN: &str = "text_primary";

/// User comment field font size in px.
pub const PREVIEW_COMMENT_FONT_SIZE_PX: u32 = 13;

/// User comment field line height in px.
pub const PREVIEW_COMMENT_LINE_HEIGHT_PX: u32 = 18;

/// User comment field height in px.
pub const PREVIEW_COMMENT_HEIGHT_PX: u32 = 80;

/// User comment placeholder text.
pub const PREVIEW_COMMENT_PLACEHOLDER: &str = "What were you doing when this happened?";

/// Copy to clipboard button label.
pub const PREVIEW_COPY_BUTTON_LABEL: &str = "Copy to Clipboard";

/// Format the crash dialog title for a given app name.
pub fn format_title(app_name: &str) -> String {
    format!("{} stopped unexpectedly", app_name)
}

/// A crash dialog button descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashDialogButton {
    /// Display label.
    pub label: &'static str,
    /// Whether this is the primary (accent-filled) button.
    pub is_primary: bool,
    /// Fill colour token reference.
    pub fill_token: &'static str,
}

impl CrashDialogButton {
    /// All three buttons in display order.
    pub fn all() -> Vec<Self> {
        vec![
            Self {
                label: BUTTON_DONT_SEND,
                is_primary: false,
                fill_token: SECONDARY_BUTTON_FILL_TOKEN,
            },
            Self {
                label: BUTTON_PREVIEW_REPORT,
                is_primary: false,
                fill_token: SECONDARY_BUTTON_FILL_TOKEN,
            },
            Self {
                label: BUTTON_SEND_REPORT,
                is_primary: true,
                fill_token: PRIMARY_BUTTON_FILL_TOKEN,
            },
        ]
    }
}

/// Typography specification for a text element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typography {
    pub font_size_px: u32,
    pub line_height_px: u32,
    pub font_weight: u32,
    pub colour_token: &'static str,
    pub style_name: &'static str,
}

/// Complete crash dialog specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashDialogSpec {
    pub width_px: u32,
    pub height_px: u32,
    pub appearance_timeout_ms: u64,
    pub title_typography: Typography,
    pub body_typography: Typography,
    pub body_text: &'static str,
    pub buttons: Vec<CrashDialogButton>,
    pub steals_focus: bool,
}

impl CrashDialogSpec {
    /// Create the standard BL2835 crash dialog specification.
    pub fn new() -> Self {
        Self {
            width_px: DIALOG_WIDTH_PX,
            height_px: DIALOG_HEIGHT_PX,
            appearance_timeout_ms: APPEARANCE_TIMEOUT_MS,
            title_typography: Typography {
                font_size_px: TITLE_FONT_SIZE_PX,
                line_height_px: TITLE_LINE_HEIGHT_PX,
                font_weight: TITLE_FONT_WEIGHT,
                colour_token: TITLE_COLOUR_TOKEN,
                style_name: TITLE_STYLE,
            },
            body_typography: Typography {
                font_size_px: BODY_FONT_SIZE_PX,
                line_height_px: BODY_LINE_HEIGHT_PX,
                font_weight: BODY_FONT_WEIGHT,
                colour_token: BODY_COLOUR_TOKEN,
                style_name: BODY_STYLE,
            },
            body_text: BODY_TEXT,
            buttons: CrashDialogButton::all(),
            steals_focus: false,
        }
    }
}

impl Default for CrashDialogSpec {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL2836: Report preview model — parsed crash report for display
// ---------------------------------------------------------------------------

/// A parsed crash report ready for preview display.
///
/// Sensitive paths are masked to "~/..." to protect user privacy.
/// The stack trace is displayed in monospace 12 px `text_primary`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewReport {
    /// Application identifier that crashed.
    pub app_id: String,
    /// Timestamp string from the report header.
    pub timestamp: String,
    /// Sanitized backtrace lines (paths masked).
    pub backtrace_lines: Vec<String>,
    /// System information section (OS version, kernel, GPU driver).
    pub system_info: Vec<String>,
    /// Loaded libraries list extracted from the report.
    pub loaded_libraries: Vec<String>,
    /// Raw log tail lines (sanitized).
    pub log_tail_lines: Vec<String>,
    /// User-editable comment (initially empty).
    pub user_comment: String,
}

/// Mask sensitive filesystem paths in a string, replacing home directory
/// prefixes with "~/". This prevents leaking usernames and directory structures
/// in crash reports.
///
/// # Examples
/// ```
/// # use sankasi_crash_dialog::mask_sensitive_paths;
/// let input = "at /home/alice/.local/share/app/foo.rs:42";
/// let masked = mask_sensitive_paths(input);
/// assert!(masked.contains("~/"));
/// assert!(!masked.contains("/home/alice"));
/// ```
pub fn mask_sensitive_paths(line: &str) -> String {
    // Match common home directory patterns: /home/<user>, /root, /Users/<user>
    // Replace with ~/ to preserve path structure without leaking identity.
    let mut result = String::with_capacity(line.len());
    let mut i = 0;
    let bytes = line.as_bytes();

    while i < bytes.len() {
        // Check for /home/<username>/ pattern
        if bytes[i..].starts_with(b"/home/") {
            // Find the end of the username component
            let after_home = i + 6; // skip "/home/"
            if let Some(slash_pos) = line[after_home..].find('/') {
                let username_end = after_home + slash_pos;
                result.push_str("~/");
                i = username_end + 1; // skip past "/home/<user>/"
                continue;
            } else {
                // /home/<user> at end of string
                result.push_str("~/");
                break;
            }
        }
        // Check for /root/ pattern
        if bytes[i..].starts_with(b"/root/") {
            result.push_str("~/");
            i += 6; // skip "/root/"
            continue;
        }
        if &bytes[i..] == b"/root" {
            result.push_str("~");
            break;
        }
        // Check for /Users/<username>/ pattern (macOS-style, unlikely but safe)
        if bytes[i..].starts_with(b"/Users/") {
            let after_users = i + 7;
            if let Some(slash_pos) = line[after_users..].find('/') {
                let username_end = after_users + slash_pos;
                result.push_str("~/");
                i = username_end + 1;
                continue;
            } else {
                result.push_str("~/");
                break;
            }
        }
        result.push(line[i..].chars().next().unwrap());
        i += 1;
    }
    result
}

/// Parse a raw crash report string into a structured [`PreviewReport`].
///
/// The report format (written by `compositor::session::crash_report::save_crash_report`) is:
/// ```text
/// app_id: <name>
/// timestamp: <YYYYMMDD-HHMMSS>
/// --- backtrace ---
/// <backtrace lines>
/// --- log tail (last N KiB) ---
/// <log lines>
/// ```
///
/// All paths in the output are sanitized via [`mask_sensitive_paths`].
pub fn parse_crash_report(raw: &str) -> PreviewReport {
    let mut app_id = String::new();
    let mut timestamp = String::new();
    let mut backtrace_lines = Vec::new();
    let mut log_tail_lines = Vec::new();
    let mut system_info = Vec::new();
    let mut loaded_libraries = Vec::new();

    #[derive(PartialEq)]
    enum Section {
        Header,
        Backtrace,
        LogTail,
    }
    let mut section = Section::Header;

    for line in raw.lines() {
        // Detect section boundaries
        if line.starts_with("--- backtrace ---") {
            section = Section::Backtrace;
            continue;
        }
        if line.starts_with("--- log tail") {
            section = Section::LogTail;
            continue;
        }

        match section {
            Section::Header => {
                if let Some(val) = line.strip_prefix("app_id:") {
                    app_id = val.trim().to_string();
                } else if let Some(val) = line.strip_prefix("timestamp:") {
                    timestamp = val.trim().to_string();
                }
            }
            Section::Backtrace => {
                let masked = mask_sensitive_paths(line);
                // Extract system info hints from backtrace (e.g., OS, kernel lines)
                if masked.contains("uname") || masked.contains("Linux") || masked.contains("kernel") {
                    system_info.push(masked.clone());
                }
                // Extract loaded library references (shared object paths)
                if masked.contains(".so") || masked.contains(".dylib") || masked.contains(".dll") {
                    loaded_libraries.push(masked.clone());
                }
                backtrace_lines.push(masked);
            }
            Section::LogTail => {
                let masked = mask_sensitive_paths(line);
                log_tail_lines.push(masked);
            }
        }
    }

    PreviewReport {
        app_id,
        timestamp,
        backtrace_lines,
        system_info,
        loaded_libraries,
        log_tail_lines,
        user_comment: String::new(),
    }
}

/// Build the full report text suitable for clipboard copy, including the
/// user's comment if non-empty.
pub fn format_full_report(report: &PreviewReport) -> String {
    let mut out = String::with_capacity(1024);
    out.push_str(&format!("app_id: {}\n", report.app_id));
    out.push_str(&format!("timestamp: {}\n", report.timestamp));
    if !report.user_comment.is_empty() {
        out.push_str(&format!("user_comment: {}\n", report.user_comment));
    }
    out.push_str("--- backtrace ---\n");
    for line in &report.backtrace_lines {
        out.push_str(line);
        out.push('\n');
    }
    if !report.system_info.is_empty() {
        out.push_str("--- system info ---\n");
        for line in &report.system_info {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !report.loaded_libraries.is_empty() {
        out.push_str("--- loaded libraries ---\n");
        for line in &report.loaded_libraries {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str("--- log tail ---\n");
    for line in &report.log_tail_lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------
// BL2835: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2835_tests {
    use super::*;

    #[test]
    fn bl2835_dialog_dimensions_match_spec() {
        assert_eq!(DIALOG_WIDTH_PX, 480, "BL2835: dialog must be 480 px wide");
        assert_eq!(DIALOG_HEIGHT_PX, 320, "BL2835: dialog must be 320 px tall");
    }

    #[test]
    fn bl2835_appearance_within_500ms() {
        assert_eq!(
            APPEARANCE_TIMEOUT_MS, 500,
            "BL2835: dialog must appear within 500 ms of crash"
        );
    }

    #[test]
    fn bl2835_title_format_includes_app_name() {
        let title = format_title("Files");
        assert_eq!(title, "Files stopped unexpectedly");

        let title2 = format_title("Terminal");
        assert_eq!(title2, "Terminal stopped unexpectedly");
    }

    #[test]
    fn bl2835_title_typography() {
        assert_eq!(TITLE_STYLE, "title3");
        assert_eq!(TITLE_FONT_SIZE_PX, 18, "BL2835: title 18 px");
        assert_eq!(TITLE_LINE_HEIGHT_PX, 24, "BL2835: title 24 px line-height");
        assert_eq!(TITLE_FONT_WEIGHT, 650, "BL2835: title weight 650");
        assert_eq!(TITLE_COLOUR_TOKEN, "text_primary");
    }

    #[test]
    fn bl2835_body_text_and_typography() {
        assert_eq!(
            BODY_TEXT,
            "A crash report has been prepared. You can review it before sending."
        );
        assert_eq!(BODY_STYLE, "body");
        assert_eq!(BODY_FONT_SIZE_PX, 13, "BL2835: body 13 px");
        assert_eq!(BODY_LINE_HEIGHT_PX, 18, "BL2835: body 18 px line-height");
        assert_eq!(BODY_FONT_WEIGHT, 400, "BL2835: body weight 400");
        assert_eq!(BODY_COLOUR_TOKEN, "text_secondary");
    }

    #[test]
    fn bl2835_three_buttons_in_order() {
        let buttons = CrashDialogButton::all();
        assert_eq!(buttons.len(), 3, "BL2835: exactly three buttons");
        assert_eq!(buttons[0].label, "Don't Send");
        assert_eq!(buttons[1].label, "Preview Report");
        assert_eq!(buttons[2].label, "Send Report");
    }

    #[test]
    fn bl2835_send_report_is_primary_with_accent_fill() {
        let buttons = CrashDialogButton::all();
        let send = &buttons[2];
        assert!(send.is_primary, "BL2835: Send Report must be primary");
        assert_eq!(send.fill_token, "accent", "BL2835: primary button uses accent fill");
    }

    #[test]
    fn bl2835_dont_send_and_preview_are_secondary() {
        let buttons = CrashDialogButton::all();
        assert!(!buttons[0].is_primary, "BL2835: Don't Send must be secondary");
        assert_eq!(buttons[0].fill_token, "secondary");
        assert!(!buttons[1].is_primary, "BL2835: Preview Report must be secondary");
        assert_eq!(buttons[1].fill_token, "secondary");
    }

    #[test]
    fn bl2835_dialog_does_not_steal_focus_for_background_crash() {
        let spec = CrashDialogSpec::new();
        assert!(
            !spec.steals_focus,
            "BL2835: dialog must not steal focus if crash occurred in background app"
        );
    }

    #[test]
    fn bl2835_spec_defaults_match_constants() {
        let spec = CrashDialogSpec::new();
        assert_eq!(spec.width_px, DIALOG_WIDTH_PX);
        assert_eq!(spec.height_px, DIALOG_HEIGHT_PX);
        assert_eq!(spec.appearance_timeout_ms, APPEARANCE_TIMEOUT_MS);
        assert_eq!(spec.title_typography.font_size_px, TITLE_FONT_SIZE_PX);
        assert_eq!(spec.title_typography.line_height_px, TITLE_LINE_HEIGHT_PX);
        assert_eq!(spec.title_typography.font_weight, TITLE_FONT_WEIGHT);
        assert_eq!(spec.body_typography.font_size_px, BODY_FONT_SIZE_PX);
        assert_eq!(spec.body_typography.line_height_px, BODY_LINE_HEIGHT_PX);
        assert_eq!(spec.body_typography.font_weight, BODY_FONT_WEIGHT);
        assert_eq!(spec.body_text, BODY_TEXT);
        assert_eq!(spec.buttons.len(), 3);
    }

    #[test]
    fn bl2835_default_matches_new() {
        let from_new = CrashDialogSpec::new();
        let from_default = CrashDialogSpec::default();
        assert_eq!(from_new, from_default, "BL2835: Default impl must match new()");
    }

    #[test]
    fn bl2835_popover_material_contract() {
        // Per depth-text-glass-rev1.md §2.1, the crash dialog is a popover.
        // Verify dimensions are consistent with popover sizing.
        let spec = CrashDialogSpec::new();
        assert!(
            spec.width_px > 0 && spec.height_px > 0,
            "BL2835: popover must have positive dimensions"
        );
        // Popover should be reasonably sized for readable content
        assert!(
            spec.width_px >= 320 && spec.width_px <= 640,
            "BL2835: popover width {} out of reasonable range",
            spec.width_px
        );
        assert!(
            spec.height_px >= 200 && spec.height_px <= 480,
            "BL2835: popover height {} out of reasonable range",
            spec.height_px
        );
    }
}

// ---------------------------------------------------------------------------
// BL2836: Report preview tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2836_tests {
    use super::*;

    /// BL2836: preview pane max height matches spec (400 px).
    #[test]
    fn bl2836_preview_max_height() {
        assert_eq!(
            PREVIEW_MAX_HEIGHT_PX, 400,
            "BL2836: preview scrolls independently at max-height 400 px"
        );
    }

    /// BL2836: stack trace uses monospace 12 px text_primary.
    #[test]
    fn bl2836_stacktrace_typography() {
        assert_eq!(
            PREVIEW_STACKTRACE_FONT_SIZE_PX, 12,
            "BL2836: stack trace in monospace 12 px"
        );
        assert_eq!(
            PREVIEW_STACKTRACE_COLOUR_TOKEN, "text_primary",
            "BL2836: stack trace uses text_primary"
        );
    }

    /// BL2836: comment field dimensions and placeholder.
    #[test]
    fn bl2836_comment_field_spec() {
        assert_eq!(
            PREVIEW_COMMENT_FONT_SIZE_PX, 13,
            "BL2836: comment field body 13 px"
        );
        assert_eq!(
            PREVIEW_COMMENT_LINE_HEIGHT_PX, 18,
            "BL2836: comment field line height 18 px"
        );
        assert_eq!(
            PREVIEW_COMMENT_HEIGHT_PX, 80,
            "BL2836: comment field 80 px height"
        );
        assert_eq!(
            PREVIEW_COMMENT_PLACEHOLDER,
            "What were you doing when this happened?",
            "BL2836: placeholder text matches spec"
        );
    }

    /// BL2836: copy button label.
    #[test]
    fn bl2836_copy_button_label() {
        assert_eq!(PREVIEW_COPY_BUTTON_LABEL, "Copy to Clipboard");
    }

    /// BL2836: mask_sensitive_paths replaces /home/<user>/ with ~/.
    #[test]
    fn bl2836_mask_home_paths() {
        let input = "at /home/alice/.local/share/app/foo.rs:42";
        let masked = mask_sensitive_paths(input);
        assert!(
            masked.contains("~/"),
            "BL2836: must mask /home/alice to ~/, got: {}",
            masked
        );
        assert!(
            !masked.contains("/home/alice"),
            "BL2836: must not contain original home path, got: {}",
            masked
        );
        // Preserve the rest of the path
        assert!(
            masked.contains(".local/share/app/foo.rs:42"),
            "BL2836: must preserve path after home dir, got: {}",
            masked
        );
    }

    /// BL2836: mask_sensitive_paths replaces /root/ with ~/.
    #[test]
    fn bl2836_mask_root_paths() {
        let input = "loaded /root/.cargo/bin/myapp";
        let masked = mask_sensitive_paths(input);
        assert!(
            !masked.contains("/root/"),
            "BL2836: must mask /root/ path, got: {}",
            masked
        );
        assert!(
            masked.contains("~/"),
            "BL2836: must replace /root/ with ~/, got: {}",
            masked
        );
    }

    /// BL2836: mask_sensitive_paths handles multiple paths in one line.
    #[test]
    fn bl2836_mask_multiple_paths() {
        let input = "from /home/bob/lib/foo.so to /home/bob/lib/bar.so";
        let masked = mask_sensitive_paths(input);
        assert!(
            !masked.contains("/home/bob"),
            "BL2836: must mask all home paths, got: {}",
            masked
        );
        // Should have two ~/ replacements
        let tilde_count = masked.matches("~/").count();
        assert_eq!(
            tilde_count, 2,
            "BL2836: expected 2 masked paths, got {}: {}",
            tilde_count, masked
        );
    }

    /// BL2836: mask_sensitive_paths preserves lines without sensitive paths.
    #[test]
    fn bl2836_mask_no_op_for_safe_lines() {
        let input = "frame 0: main+0x42 at src/main.rs:10";
        let masked = mask_sensitive_paths(input);
        assert_eq!(masked, input, "BL2836: safe lines must be unchanged");
    }

    /// BL2836: parse_crash_report extracts app_id and timestamp from header.
    #[test]
    fn bl2836_parse_extracts_header() {
        let raw = "app_id: firefox\ntimestamp: 20261130-143022\n--- backtrace ---\nframe 0\n--- log tail (last 64 KiB) ---\nlog line";
        let report = parse_crash_report(raw);
        assert_eq!(report.app_id, "firefox");
        assert_eq!(report.timestamp, "20261130-143022");
    }

    /// BL2836: parse_crash_report separates backtrace and log tail sections.
    #[test]
    fn bl2836_parse_sections() {
        let raw = "app_id: test\ntimestamp: 20261130-000000\n--- backtrace ---\nbt line 1\nbt line 2\n--- log tail (last 64 KiB) ---\nlog line 1\nlog line 2";
        let report = parse_crash_report(raw);
        assert_eq!(report.backtrace_lines.len(), 2);
        assert_eq!(report.backtrace_lines[0], "bt line 1");
        assert_eq!(report.backtrace_lines[1], "bt line 2");
        assert_eq!(report.log_tail_lines.len(), 2);
        assert_eq!(report.log_tail_lines[0], "log line 1");
    }

    /// BL2836: parse_crash_report masks sensitive paths in backtrace.
    #[test]
    fn bl2836_parse_masks_paths() {
        let raw = "app_id: app\ntimestamp: t\n--- backtrace ---\nat /home/user/src/main.rs:10\n--- log tail (last 64 KiB) ---\nopened /home/user/.config/app.conf";
        let report = parse_crash_report(raw);
        assert!(
            !report.backtrace_lines[0].contains("/home/user"),
            "BL2836: backtrace paths must be masked"
        );
        assert!(
            report.backtrace_lines[0].contains("~/"),
            "BL2836: backtrace must contain masked path"
        );
        assert!(
            !report.log_tail_lines[0].contains("/home/user"),
            "BL2836: log tail paths must be masked"
        );
    }

    /// BL2836: parse_crash_report initializes user_comment as empty.
    #[test]
    fn bl2836_parse_empty_comment() {
        let raw = "app_id: x\ntimestamp: t\n--- backtrace ---\nbt\n--- log tail (last 64 KiB) ---\nlog";
        let report = parse_crash_report(raw);
        assert!(
            report.user_comment.is_empty(),
            "BL2836: user comment must start empty"
        );
    }

    /// BL2836: format_full_report includes user comment when set.
    #[test]
    fn bl2836_format_includes_comment() {
        let report = PreviewReport {
            app_id: "test-app".into(),
            timestamp: "20261130-120000".into(),
            backtrace_lines: vec!["frame 0".into()],
            system_info: vec![],
            loaded_libraries: vec![],
            log_tail_lines: vec!["log entry".into()],
            user_comment: "I was opening a file".into(),
        };
        let formatted = format_full_report(&report);
        assert!(
            formatted.contains("user_comment: I was opening a file"),
            "BL2836: formatted report must include user comment"
        );
        assert!(formatted.contains("app_id: test-app"));
        assert!(formatted.contains("frame 0"));
        assert!(formatted.contains("log entry"));
    }

    /// BL2836: format_full_report omits comment section when empty.
    #[test]
    fn bl2836_format_omits_empty_comment() {
        let report = PreviewReport {
            app_id: "app".into(),
            timestamp: "t".into(),
            backtrace_lines: vec!["bt".into()],
            system_info: vec![],
            loaded_libraries: vec![],
            log_tail_lines: vec![],
            user_comment: String::new(),
        };
        let formatted = format_full_report(&report);
        assert!(
            !formatted.contains("user_comment:"),
            "BL2836: empty comment must not appear in formatted report"
        );
    }

    /// BL2836: parse handles missing sections gracefully.
    #[test]
    fn bl2836_parse_missing_sections() {
        let raw = "app_id: minimal\ntimestamp: 20261130-000000\n";
        let report = parse_crash_report(raw);
        assert_eq!(report.app_id, "minimal");
        assert!(report.backtrace_lines.is_empty());
        assert!(report.log_tail_lines.is_empty());
    }

    /// BL2836: parse handles completely empty input.
    #[test]
    fn bl2836_parse_empty_input() {
        let report = parse_crash_report("");
        assert!(report.app_id.is_empty());
        assert!(report.timestamp.is_empty());
        assert!(report.backtrace_lines.is_empty());
    }

    /// BL2836: format_full_report round-trips through parse (minus comment).
    #[test]
    fn bl2836_roundtrip() {
        let raw = "app_id: roundtrip\ntimestamp: 20261130-150000\n--- backtrace ---\nframe 0: main\nframe 1: start\n--- log tail (last 64 KiB) ---\nsession started\napp launched";
        let report = parse_crash_report(raw);
        let formatted = format_full_report(&report);
        assert!(formatted.contains("app_id: roundtrip"));
        assert!(formatted.contains("frame 0: main"));
        assert!(formatted.contains("session started"));
    }
}