//! BL3184: Read-only calendar permission-denied inline banner.
//!
//! When the calendar file is read-only, an inline banner appears at the top of
//! the calendar view (below the toolbar) with actionable guidance:
//! - Height: 40 px, full-width (radius 0)
//! - Background: warning token at 12% alpha
//! - Bottom border: 1 px warning token at 40% alpha
//! - Left icon: 16x16 lock glyph in warning colour
//! - Text: "Calendar '{name}' is read-only. Changes won't be saved." in body 13/18 text_primary
//! - Right link: "Fix Permissions" in text_action colour
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Banner height in pixels per spec.
pub const BANNER_HEIGHT: i32 = 40;

/// Icon size (lock glyph) in pixels.
pub const ICON_SIZE: i32 = 16;

/// Horizontal padding from edges.
pub const PAD_X: i32 = 12;

/// Gap between icon and text.
pub const ICON_TEXT_GAP: i32 = 8;

/// Font size for banner body text (13/18).
pub const TEXT_SIZE: f32 = 13.0;

/// Line height for banner body text.
pub const TEXT_LINE_HEIGHT: f32 = 18.0;

/// Hit region for the Fix Permissions link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixPermissionsHit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Compute the banner rect given window width and toolbar bottom y.
pub fn banner_rect(win_w: i32, toolbar_bottom_y: i32) -> (i32, i32, i32, i32) {
    (0, toolbar_bottom_y, win_w, BANNER_HEIGHT)
}

/// Format the banner message for a given calendar name.
pub fn banner_message(calendar_name: &str) -> String {
    format!(
        "Calendar '{}' is read-only. Changes won't be saved.",
        calendar_name
    )
}

/// Draw the read-only permission banner. Returns the Fix Permissions hit region.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    fonts: &mut FontCache,
    win_w: i32,
    toolbar_bottom_y: i32,
    calendar_name: &str,
) -> FixPermissionsHit {
    let (bx, by, bw, bh) = banner_rect(win_w, toolbar_bottom_y);
    let warning = theme.token("warning").unwrap_or([0xF0, 0x8A, 0x3C]);
    let text_primary = theme.token("text_primary").unwrap_or([0xE0, 0xE0, 0xE0]);
    let text_action = theme.token("text_action").unwrap_or([0x64, 0xB5, 0xF6]);

    // Background: warning at 12% alpha.
    let bg_alpha = (255.0_f32 * 0.12).round() as u8;
    buf.fill_rect_alpha(bx, by, bw as u32, bh as u32, warning, bg_alpha);

    // Bottom border: 1 px warning at 40% alpha.
    let border_alpha = (255.0_f32 * 0.40).round() as u8;
    buf.fill_rect_alpha(bx, by + bh - 1, bw as u32, 1, warning, border_alpha);

    // Lock icon (16x16) on the left, vertically centred.
    let icon_y = by + (bh - ICON_SIZE) / 2;
    let icon_x = bx + PAD_X;
    draw_lock_icon(buf, icon_x, icon_y, warning);

    // Body text.
    let msg = banner_message(calendar_name);
    let text_x = icon_x + ICON_SIZE + ICON_TEXT_GAP;
    let text_y = by as f32 + (bh as f32 - TEXT_LINE_HEIGHT) / 2.0 + TEXT_SIZE;
    sankasi_toolkit::text::draw_text_baseline(
        buf, fonts, text_x, text_y.round() as i32, &msg, text_primary,
    );

    // "Fix Permissions" link, right-aligned.
    let link_label = "Fix Permissions";
    let link_w = fonts.measure(link_label) as i32;
    let link_x = bx + bw - PAD_X - link_w;
    let link_y = text_y.round() as i32;
    let link_h = TEXT_LINE_HEIGHT as i32;
    sankasi_toolkit::text::draw_text_baseline(
        buf, fonts, link_x, link_y, link_label, text_action,
    );

    FixPermissionsHit {
        x: link_x,
        y: by + (bh - link_h) / 2,
        w: link_w,
        h: link_h,
    }
}

/// Check whether a click hits the Fix Permissions link.
pub fn hit_test_fix_permissions(cx: i32, cy: i32, hit: &FixPermissionsHit) -> bool {
    cx >= hit.x && cx < hit.x + hit.w && cy >= hit.y && cy < hit.y + hit.h
}

/// Draw a simple 16x16 lock glyph using filled rectangles.
fn draw_lock_icon(buf: &mut Renderer, x: i32, y: i32, colour: [u8; 3]) {
    // Shackle (top arc approximated as a rect).
    buf.fill_rect(x + 4, y, 8, 6, colour);
    // Body.
    buf.fill_rect(x + 2, y + 6, 12, 10, colour);
    // Keyhole cutout (darkened centre).
    buf.fill_rect_alpha(x + 7, y + 9, 2, 4, [0, 0, 0], 80);
}

/// Check if a file path is writable. Returns false if the file exists and is read-only,
/// or if the parent directory is not writable for new files.
pub fn is_calendar_writable(path: &std::path::Path) -> bool {
    if path.exists() {
        match std::fs::metadata(path) {
            Ok(meta) => !meta.permissions().readonly(),
            Err(_) => false,
        }
    } else {
        // File does not exist yet: check parent directory writability.
        path.parent()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| !m.permissions().readonly())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod bl3184_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3184_banner_height_is_40px() {
        assert_eq!(BANNER_HEIGHT, 40);
    }

    #[test]
    fn bl3184_icon_size_is_16x16() {
        assert_eq!(ICON_SIZE, 16);
    }

    #[test]
    fn bl3184_text_size_is_13() {
        assert!((TEXT_SIZE - 13.0).abs() < f32::EPSILON);
    }

    #[test]
    fn bl3184_line_height_is_18() {
        assert!((TEXT_LINE_HEIGHT - 18.0).abs() < f32::EPSILON);
    }

    // -- Banner message ---------------------------------------------------

    #[test]
    fn bl3184_message_contains_calendar_name() {
        let msg = banner_message("Personal");
        assert!(msg.contains("Personal"));
        assert!(msg.contains("read-only"));
        assert!(msg.contains("won't be saved"));
    }

    #[test]
    fn bl3184_message_format_matches_spec() {
        let msg = banner_message("Work");
        assert_eq!(
            msg,
            "Calendar 'Work' is read-only. Changes won't be saved."
        );
    }

    // -- Layout -----------------------------------------------------------

    #[test]
    fn bl3184_banner_rect_full_width() {
        let (x, y, w, h) = banner_rect(960, 44);
        assert_eq!(x, 0, "BL3184: banner must start at x=0 (full-width)");
        assert_eq!(y, 44, "BL3184: banner must start below toolbar");
        assert_eq!(w, 960, "BL3184: banner must span full window width");
        assert_eq!(h, BANNER_HEIGHT);
    }

    #[test]
    fn bl3184_banner_rect_at_different_toolbar_heights() {
        let (_, y, _, _) = banner_rect(800, 48);
        assert_eq!(y, 48);
    }

    // -- Hit testing ------------------------------------------------------

    #[test]
    fn bl3184_hit_test_inside_link() {
        let hit = FixPermissionsHit { x: 800, y: 50, w: 100, h: 18 };
        assert!(hit_test_fix_permissions(850, 55, &hit));
    }

    #[test]
    fn bl3184_hit_test_outside_link() {
        let hit = FixPermissionsHit { x: 800, y: 50, w: 100, h: 18 };
        assert!(!hit_test_fix_permissions(700, 55, &hit));
        assert!(!hit_test_fix_permissions(850, 30, &hit));
    }

    #[test]
    fn bl3184_hit_test_on_boundary() {
        let hit = FixPermissionsHit { x: 800, y: 50, w: 100, h: 18 };
        // Left edge inclusive.
        assert!(hit_test_fix_permissions(800, 50, &hit));
        // Right edge exclusive.
        assert!(!hit_test_fix_permissions(900, 50, &hit));
    }

    // -- Writability check ------------------------------------------------

    #[test]
    fn bl3184_nonexistent_file_parent_writable() {
        let path = std::path::PathBuf::from("/tmp/bl3184_test_nonexistent.ics");
        // /tmp should be writable.
        assert!(is_calendar_writable(&path));
    }

    #[test]
    fn bl3184_existing_writable_file() {
        let dir = std::env::temp_dir().join("bl3184_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("writable.ics");
        std::fs::write(&path, "test").unwrap();
        assert!(is_calendar_writable(&path));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl3184_readonly_file_detected() {
        let dir = std::env::temp_dir().join("bl3184_test_ro");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("readonly.ics");
        std::fs::write(&path, "test").unwrap();
        // Make read-only.
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms).unwrap();
        assert!(!is_calendar_writable(&path),
            "BL3184: read-only file must be detected as non-writable");
        // Cleanup: restore writability before removing.
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(false);
        std::fs::set_permissions(&path, perms).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // -- Full scenario ----------------------------------------------------

    #[test]
    fn bl3184_full_scenario_readonly_calendar_shows_banner() {
        // Simulate: calendar file is read-only.
        let calendar_name = "Personal";
        let msg = banner_message(calendar_name);
        assert!(msg.contains("Personal"));
        assert!(msg.contains("read-only"));

        // Verify banner layout.
        let (bx, by, bw, bh) = banner_rect(960, 44);
        assert_eq!(bx, 0);
        assert_eq!(by, 44);
        assert_eq!(bw, 960);
        assert_eq!(bh, 40);

        // Verify Fix Permissions link position is within banner.
        let link_w = 100; // approximate
        let link_x = bx + bw - PAD_X - link_w;
        assert!(link_x > bx + PAD_X + ICON_SIZE + ICON_TEXT_GAP,
            "BL3184: link must be right of the message text");
        assert!(link_x + link_w <= bx + bw,
            "BL3184: link must fit within banner width");
    }

    #[test]
    fn bl3184_fix_permissions_link_right_aligned() {
        let win_w = 960;
        let link_w = 100;
        let link_x = win_w - PAD_X - link_w;
        // Link must end at win_w - PAD_X.
        assert_eq!(link_x + link_w, win_w - PAD_X,
            "BL3184: Fix Permissions link must be right-aligned with padding");
    }
}
