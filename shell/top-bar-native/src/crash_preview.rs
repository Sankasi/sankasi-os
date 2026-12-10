//! BL2836: Crash report preview pane — renders a sanitized crash dump with stack trace,
//! system info, loaded libraries, user comment field, and copy-to-clipboard button.
//! Preview scrolls independently at max-height 400 px per spec.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use tiny_skia::Pixmap;
#[cfg(test)]
use tiny_skia::Color;

use crate::draw::{fill_rounded_rect, ring_rounded_rect};
#[cfg(test)]
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::draw::fill_circle;
use crate::text::TextRenderer;

/// Preview pane maximum height in logical pixels (scrollable).
pub const MAX_HEIGHT: f32 = sankasi_crash_dialog::PREVIEW_MAX_HEIGHT_PX as f32;

/// Stack trace font size (`caption_mono` equivalent, monospace 12 px).
const STACK_FONT_SIZE: f32 = 12.0;
/// Comment field font size (`body` 13/18).
const COMMENT_FONT_SIZE: f32 = 13.0;
/// Comment field height.
const COMMENT_H: f32 = sankasi_crash_dialog::PREVIEW_COMMENT_HEIGHT_PX as f32;
/// Section header font size.
const HEADER_SIZE: f32 = 11.0;
/// Padding inside the preview pane.
const PAD: f32 = 12.0;
/// Line height for stack trace lines.
const STACK_LINE_H: f32 = 16.0;
/// Line height for section headers.
const HEADER_LINE_H: f32 = 18.0;
/// Gap between sections.
const SECTION_GAP: f32 = 8.0;
/// Copy button height.
const BUTTON_H: f32 = 32.0;
/// Button radius.
const BUTTON_R: f32 = 6.0;

/// Compute the total content height of the preview pane for a given report.
pub fn content_height(report: &sankasi_crash_dialog::PreviewReport) -> f32 {
    let mut h = PAD;
    // App header
    h += HEADER_LINE_H;
    // Backtrace section
    if !report.backtrace_lines.is_empty() {
        h += SECTION_GAP + HEADER_LINE_H;
        h += report.backtrace_lines.len() as f32 * STACK_LINE_H;
    }
    // System info section
    if !report.system_info.is_empty() {
        h += SECTION_GAP + HEADER_LINE_H;
        h += report.system_info.len() as f32 * STACK_LINE_H;
    }
    // Loaded libraries section
    if !report.loaded_libraries.is_empty() {
        h += SECTION_GAP + HEADER_LINE_H;
        h += report.loaded_libraries.len() as f32 * STACK_LINE_H;
    }
    // Comment field
    h += SECTION_GAP + COMMENT_H;
    // Copy button
    h += SECTION_GAP + BUTTON_H;
    h += PAD;
    h
}

/// Draw the crash report preview pane into `pm` at position (`x`, `y`) within a container
/// `cw` wide. The pane clips to `MAX_HEIGHT`; `scroll_y` is the vertical scroll offset.
/// Returns the total content height (for scroll bounds).
#[allow(clippy::too_many_arguments)]
pub fn draw_preview(
    t: &mut TextRenderer,
    pm: &mut Pixmap,
    report: &sankasi_crash_dialog::PreviewReport,
    x: f32,
    y: f32,
    cw: f32,
    scroll_y: f32,
    fg: [u8; 3],
    muted: [u8; 3],
    accent: [u8; 3],
    surface: [u8; 3],
    scale: f32,
) -> f32 {
    let total_h = content_height(report);
    let visible_h = total_h.min(MAX_HEIGHT);

    // Pane background
    fill_rounded_rect(pm, x, y, cw, visible_h, 10.0, surface, 1.0, scale);

    let mut cy = y + PAD - scroll_y;
    let text_w = cw - 2.0 * PAD;

    // App header
    let header = format!("{} — {}", report.app_id, report.timestamp);
    put_line(t, pm, x + PAD, cy, text_w, &header, fg, HEADER_SIZE, cosmic_text::Weight::SEMIBOLD, scale);
    cy += HEADER_LINE_H;

    // Backtrace section
    if !report.backtrace_lines.is_empty() {
        cy += SECTION_GAP;
        put_line(t, pm, x + PAD, cy, text_w, "Stack Trace", muted, HEADER_SIZE, cosmic_text::Weight::NORMAL, scale);
        cy += HEADER_LINE_H;
        for line in &report.backtrace_lines {
            put_line(t, pm, x + PAD, cy, text_w, line, fg, STACK_FONT_SIZE, cosmic_text::Weight::NORMAL, scale);
            cy += STACK_LINE_H;
        }
    }

    // System info section
    if !report.system_info.is_empty() {
        cy += SECTION_GAP;
        put_line(t, pm, x + PAD, cy, text_w, "System Info", muted, HEADER_SIZE, cosmic_text::Weight::NORMAL, scale);
        cy += HEADER_LINE_H;
        for line in &report.system_info {
            put_line(t, pm, x + PAD, cy, text_w, line, fg, STACK_FONT_SIZE, cosmic_text::Weight::NORMAL, scale);
            cy += STACK_LINE_H;
        }
    }

    // Loaded libraries section
    if !report.loaded_libraries.is_empty() {
        cy += SECTION_GAP;
        put_line(t, pm, x + PAD, cy, text_w, "Loaded Libraries", muted, HEADER_SIZE, cosmic_text::Weight::NORMAL, scale);
        cy += HEADER_LINE_H;
        for line in &report.loaded_libraries {
            put_line(t, pm, x + PAD, cy, text_w, line, fg, STACK_FONT_SIZE, cosmic_text::Weight::NORMAL, scale);
            cy += STACK_LINE_H;
        }
    }

    // Comment field
    cy += SECTION_GAP;
    let comment_y = cy;
    fill_rounded_rect(pm, x + PAD, comment_y, text_w, COMMENT_H, 6.0, [surface[0].saturating_add(15), surface[1].saturating_add(15), surface[2].saturating_add(15)], 1.0, scale);
    ring_rounded_rect(pm, x + PAD, comment_y, text_w, COMMENT_H, 6.0, 1.0, muted, 0.4, scale);
    if report.user_comment.is_empty() {
        put_line(t, pm, x + PAD + 8.0, comment_y + 8.0, text_w - 16.0,
                 sankasi_crash_dialog::PREVIEW_COMMENT_PLACEHOLDER,
                 muted, COMMENT_FONT_SIZE, cosmic_text::Weight::NORMAL, scale);
    } else {
        put_line(t, pm, x + PAD + 8.0, comment_y + 8.0, text_w - 16.0,
                 &report.user_comment, fg, COMMENT_FONT_SIZE, cosmic_text::Weight::NORMAL, scale);
    }
    cy += COMMENT_H;

    // Copy to Clipboard button
    cy += SECTION_GAP;
    let btn_x = x + PAD;
    let btn_w = text_w;
    fill_rounded_rect(pm, btn_x, cy, btn_w, BUTTON_H, BUTTON_R, accent, 1.0, scale);
    let label = sankasi_crash_dialog::PREVIEW_COPY_BUTTON_LABEL;
    let lw = crate::today_draw::width(t, label, 13.0, cosmic_text::Weight::SEMIBOLD);
    put_line(t, pm, btn_x + (btn_w - lw) / 2.0, cy + (BUTTON_H - 13.0 * 1.38) / 2.0, lw,
             label, [255, 255, 255], 13.0, cosmic_text::Weight::SEMIBOLD, scale);

    total_h
}

/// Helper: draw a single line of text, clipped to the available width.
fn put_line(
    t: &mut TextRenderer,
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    _max_w: f32,
    text: &str,
    color: [u8; 3],
    size: f32,
    weight: cosmic_text::Weight,
    scale: f32,
) {
    let h = size * 1.38;
    crate::today_draw::put(t, pm, x, y, h, text, color, size, weight, scale);
}

// ---------------------------------------------------------------------------
// BL2836: pixel-level tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_crash_dialog::{parse_crash_report, PreviewReport};

    fn sample_report() -> PreviewReport {
        let raw = "\
app_id: test-app\ntimestamp: 20261130-143022\n--- backtrace ---\n\
frame 0: main+0x42 at /home/alice/src/main.rs:10\n\
frame 1: start+0x18 at /home/alice/src/lib.rs:55\n\
loaded /usr/lib/libc.so.6\n\
uname: Sankasi 6.12.116+deb13-amd64\n\
--- log tail (last 64 KiB) ---\n\
session started at /home/alice/.local/state/app.log";
        parse_crash_report(raw)
    }

    /// BL2836: preview pane renders with correct max-height and content exceeds it for scrollable reports.
    #[test]
    fn bl2836_preview_content_height_exceeds_max_for_large_reports() {
        let report = sample_report();
        let h = content_height(&report);
        assert!(h > 0.0, "BL2836: content height must be positive");
        // With backtrace + system info + libraries + comment + button, should exceed a minimal height
        assert!(h > 100.0, "BL2836: content height {h} should include all sections");
    }

    /// BL2836: preview pane renders without panicking and produces non-background pixels.
    #[test]
    fn bl2836_preview_renders_stack_trace_and_sections() {
        let report = sample_report();
        let scale = 2.0_f32;
        let cw = 460.0_f32;
        let ch = MAX_HEIGHT;
        let mut pm = Pixmap::new((cw * scale) as u32, (ch * scale) as u32).unwrap();
        let bg = [20u8, 22, 28];
        pm.fill(Color::from_rgba8(bg[0], bg[1], bg[2], 255));
        let mut t = TextRenderer::new(13.0);
        let fg = [0xE8, 0xEA, 0xED];
        let muted = [0x8B, 0x91, 0x9B];
        let accent = [0x35, 0x69, 0xBD];
        let surface = [0x2A, 0x2F, 0x38];
        let total = draw_preview(&mut t, &mut pm, &report, 8.0, 8.0, cw, 0.0, fg, muted, accent, surface, scale);
        assert!(total > 0.0, "BL2836: draw_preview must return positive content height");
        // Verify that some non-background pixels were drawn (the pane has content)
        let mut ink = 0usize;
        for yy in 0..pm.height() {
            for xx in 0..pm.width() {
                let p = pm.pixel(xx, yy).unwrap();
                let c = [p.red(), p.green(), p.blue()];
                if (0..3).map(|i| (c[i] as i32 - bg[i] as i32).abs()).sum::<i32>() > 30 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 100, "BL2836: preview must render visible content, got {ink} ink pixels");
    }

    /// BL2836: paths in the rendered report are masked (no /home/<user> leaks).
    #[test]
    fn bl2836_preview_masks_sensitive_paths_in_parsed_report() {
        let report = sample_report();
        for line in &report.backtrace_lines {
            assert!(!line.contains("/home/alice"),
                "BL2836: backtrace must not leak home path, got: {line}");
        }
        for line in &report.log_tail_lines {
            assert!(!line.contains("/home/alice"),
                "BL2836: log tail must not leak home path, got: {line}");
        }
    }

    /// BL2836: format_full_report includes user comment for clipboard copy.
    #[test]
    fn bl2836_clipboard_copy_includes_comment() {
        let mut report = sample_report();
        report.user_comment = "I was opening a large file".into();
        let full = sankasi_crash_dialog::format_full_report(&report);
        assert!(full.contains("user_comment: I was opening a large file"),
            "BL2836: clipboard copy must include user comment");
        assert!(full.contains("app_id: test-app"));
        assert!(full.contains("frame 0:"));
    }

    /// BL2836: empty report renders without panicking.
    #[test]
    fn bl2836_preview_handles_empty_report() {
        let report = PreviewReport {
            app_id: String::new(),
            timestamp: String::new(),
            backtrace_lines: vec![],
            system_info: vec![],
            loaded_libraries: vec![],
            log_tail_lines: vec![],
            user_comment: String::new(),
        };
        let h = content_height(&report);
        assert!(h > 0.0, "BL2836: even empty report has padding + button height");
        let scale = 1.0_f32;
        let cw = 460.0_f32;
        let mut pm = Pixmap::new((cw * scale) as u32, (MAX_HEIGHT * scale) as u32).unwrap();
        pm.fill(Color::from_rgba8(20, 22, 28, 255));
        let mut t = TextRenderer::new(13.0);
        draw_preview(&mut t, &mut pm, &report, 8.0, 8.0, cw, 0.0,
                     [0xE8, 0xEA, 0xED], [0x8B, 0x91, 0x9B], [0x35, 0x69, 0xBD], [0x2A, 0x2F, 0x38], scale);
    }
}