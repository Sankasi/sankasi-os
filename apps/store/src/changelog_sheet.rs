// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL3001: the update changelog bottom sheet.
//!
//! A panel that slides up from the bottom of the Store window showing the full
//! changelog for one package. Motion uses `geometry.standard` (look-and-feel §9
//! slow token, 360 ms spring). Max height is 60 % of the window. The header
//! shows app name + version + release date; the body renders markdown bullets
//! with `body` 13 px and headings at `headline` weight 600; an "Update Now"
//! accent button is sticky at the bottom and a "Later" ghost button dismisses.
//! The sheet is dismissible via swipe-down or Escape.

use sankasi_motion::micro::Disclosure;
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_top, FontCache},
};
use sankasi_ui::theme::Theme;
use std::{cell::RefCell, time::Instant};

pub type Rect = (i32, i32, i32, i32);

/// What was clicked inside the sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The "Update Now" button — triggers the update for this package.
    UpdateNow(String),
    /// The "Later" ghost button — dismisses the sheet.
    Later,
    /// Swipe-down region (top drag handle area) — dismisses.
    Dismiss,
    /// Inside the sheet body but not a button — swallowed (scroll only).
    Body,
    /// Outside the sheet — dismisses.
    Outside,
}

/// Geometry of the sheet's interactive regions.
pub struct Geometry {
    pub sheet: Rect,
    pub update_now: Rect,
    pub later: Rect,
    pub dismiss: Rect,
}

const HEADER_H: i32 = 56;
const FOOTER_H: i32 = 56;
const PAD: i32 = 24;
const BTN_W: i32 = 120;
const BTN_H: i32 = 34;
const GHOST_W: i32 = 80;
const RADIUS: f32 = 16.0;
/// Maximum fraction of window height the sheet may occupy.
const MAX_HEIGHT_FRAC: f32 = 0.60;

thread_local! {
    static MOTION: RefCell<Disclosure> = RefCell::new(Disclosure::new(false));
    static LAST: RefCell<Option<Instant>> = RefCell::new(None);
}

/// Advance the slide animation toward `open`; returns the current fraction.
pub fn advance(open: bool, reduce_motion: bool, now: Instant) -> f64 {
    MOTION.with(|m| {
        let mut m = m.borrow_mut();
        m.set_open(open, reduce_motion);
        LAST.with(|last| {
            if let Some(prev) = *last.borrow() {
                m.advance(now.saturating_duration_since(prev).as_secs_f64());
            }
            *last.borrow_mut() = Some(now);
        });
        m.fraction()
    })
}

/// Whether the slide animation is still in progress.
pub fn animating() -> bool {
    MOTION.with(|m| m.borrow().animating())
}

/// Reset motion state (tests and integration tests).
pub fn reset() {
    MOTION.with(|m| *m.borrow_mut() = Disclosure::new(false));
    LAST.with(|l| *l.borrow_mut() = None);
}

/// Compute the sheet geometry for a window of `w` × `h`.
/// `content_h` is the natural height of the changelog body; the sheet is
/// clamped to 60 % of the window height.
pub fn geometry(w: u32, h: u32, content_h: i32) -> Geometry {
    let max_h = ((h as f32) * MAX_HEIGHT_FRAC).round() as i32;
    let sheet_h = (HEADER_H + content_h + FOOTER_H).min(max_h).max(HEADER_H + FOOTER_H + 40);
    let sheet_y = h as i32 - sheet_h;
    let sheet_x = 0i32;
    let sheet_w = w as i32;

    // Footer buttons: Update Now right-aligned, Later left of it.
    let footer_y = h as i32 - FOOTER_H + (FOOTER_H - BTN_H) / 2;
    let update_x = sheet_x + sheet_w - PAD - BTN_W;
    let later_x = update_x - 12 - GHOST_W;

    // Dismiss region: top 32 px of the sheet (drag handle area).
    let dismiss_h = 32;

    Geometry {
        sheet: (sheet_x, sheet_y, sheet_w, sheet_h),
        update_now: (update_x, footer_y, BTN_W, BTN_H),
        later: (later_x, footer_y, GHOST_W, BTN_H),
        dismiss: (sheet_x, sheet_y, sheet_w, dismiss_h),
    }
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

/// Hit-test a pointer position against the sheet. Only valid when the sheet
/// is open (fraction > 0).
pub fn hit_test(g: &Geometry, x: i32, y: i32, frac: f64) -> Hit {
    if frac <= 0.0 {
        return Hit::Outside;
    }
    if inside(g.update_now, x, y) {
        return Hit::UpdateNow(String::new()); // caller fills in pkg
    }
    if inside(g.later, x, y) {
        return Hit::Later;
    }
    if inside(g.dismiss, x, y) {
        return Hit::Dismiss;
    }
    if inside(g.sheet, x, y) {
        return Hit::Body;
    }
    Hit::Outside
}

/// Draw the changelog sheet overlay.
///
/// `pkg_name`: display name of the package.
/// `version`: the candidate (new) version string.
/// `release_date`: parsed release date (may be empty).
/// `lines`: changelog bullet lines (already parsed).
/// `scroll`: vertical scroll offset within the body.
/// `frac`: slide-up fraction from `advance()`.
pub fn draw(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    w: u32,
    h: u32,
    pkg_name: &str,
    version: &str,
    release_date: &str,
    lines: &[String],
    scroll: i32,
    frac: f64,
) {
    if frac <= 0.0 {
        return;
    }

    let line_height = 20i32; // body 13 px + leading
    let body_natural_h = lines.len() as i32 * line_height + PAD;
    let g = geometry(w, h, body_natural_h);

    // Slide the sheet up: at frac=0 it sits fully below the window bottom.
    let slide_offset = ((1.0 - frac) * g.sheet.3 as f64).round() as i32;
    let sy = g.sheet.1 + slide_offset;
    let sh = g.sheet.3;
    let sx = g.sheet.0;
    let sw = g.sheet.2;

    // Sheet surface: raised card with top corners rounded.
    let surface = theme.token("raised").unwrap_or([0x2A, 0x2A, 0x2E]);
    let border = theme.line;
    crate::design::blend_rounded(buf, sx, sy, sw, sh, RADIUS, surface, 1.0);
    // Top border hairline.
    buf.fill_rect(sx + 1, sy, (sw - 2) as u32, 1, border);

    // ── Drag handle ────────────────────────────────────────────────────────
    let handle_w = 36u32;
    let handle_h = 4u32;
    let handle_x = sx + (sw - handle_w as i32) / 2;
    let handle_y = sy + 10;
    let handle_color = theme.token("icon_bg").unwrap_or([0x60, 0x60, 0x68]);
    buf.fill_rect(handle_x, handle_y, handle_w, handle_h, handle_color);

    // ── Header ─────────────────────────────────────────────────────────────
    let header_y = sy + 24;
    let fg = theme.fg;
    let muted = theme.token("text_muted").unwrap_or([0x90, 0x90, 0x98]);
    let secondary = theme.token("text_secondary").unwrap_or([0xB0, 0xB0, 0xB8]);

    // App name (headline weight simulated by larger size).
    draw_text_top(buf, font, sx + PAD, header_y, pkg_name, fg);

    // Version + date on the second line.
    let ver_line = if release_date.is_empty() {
        format!("Version {}", version)
    } else {
        format!("Version {} · {}", version, release_date)
    };
    draw_text_top(buf, font, sx + PAD, header_y + 22, &ver_line, secondary);

    // Divider below header.
    let div_y = sy + HEADER_H;
    buf.fill_rect(sx + PAD, div_y, (sw - PAD * 2) as u32, 1, border);

    // ── Body (scrollable changelog) ────────────────────────────────────────
    let body_top = div_y + 8;
    let body_bottom = sy + sh - FOOTER_H - 8;

    // Clip body rendering to the visible area by only drawing visible lines.
    let first_visible = (scroll / line_height).max(0) as usize;
    let last_visible = first_visible + ((body_bottom - body_top) / line_height + 2) as usize;

    for (i, line) in lines.iter().enumerate() {
        if i < first_visible || i > last_visible {
            continue;
        }
        let ly = body_top + (i as i32 * line_height) - scroll;
        if ly + line_height < body_top || ly > body_bottom {
            continue;
        }
        // Bullet lines start with "• "; headings are lines without bullet prefix.
        let is_heading = !line.starts_with('\u{2022}') && !line.starts_with('-');
        let color = if is_heading { fg } else { secondary };
        // Trim leading bullet for display; we re-add it styled.
        let display = if let Some(rest) = line.strip_prefix("\u{2022} ") {
            rest
        } else if let Some(rest) = line.strip_prefix("- ") {
            rest
        } else {
            line.as_str()
        };
        // Wrap long lines at the available width.
        let avail = sw - PAD * 2 - 16; // 16 px indent for bullet
        let wrapped = wrap_text(font, display, avail);
        for (wi, wl) in wrapped.iter().enumerate() {
            let wly = ly + wi as i32 * line_height;
            if wly + line_height > body_bottom {
                break;
            }
            if !is_heading {
                // Draw bullet glyph.
                draw_text_top(buf, font, sx + PAD, wly, "\u{2022}", muted);
                draw_text_top(buf, font, sx + PAD + 16, wly, wl, color);
            } else {
                draw_text_top(buf, font, sx + PAD, wly, wl, color);
            }
        }
    }

    // ── Sticky footer ──────────────────────────────────────────────────────
    let footer_y = sy + sh - FOOTER_H;
    // Footer divider.
    buf.fill_rect(sx + PAD, footer_y, (sw - PAD * 2) as u32, 1, border);

    let accent = theme.accent;
    let accent_fg = theme.accent_fg;
    let btn_y = footer_y + (FOOTER_H - BTN_H) / 2;

    // "Update Now" accent button (sticky, right-aligned).
    let update_x = sx + sw - PAD - BTN_W;
    crate::design::button_themed_enabled(
        buf, theme, font, update_x, btn_y, BTN_W, BTN_H,
        "Update Now", accent, accent_fg, true,
    );

    // "Later" ghost button (left of Update Now).
    let later_x = update_x - 12 - GHOST_W;
    // Ghost style: text only, no background.
    let ghost_color = theme.token("text_action").unwrap_or(accent);
    let later_label = "Later";
    let later_w = font.measure(later_label).ceil() as i32;
    draw_text_top(
        buf, font,
        later_x + (GHOST_W - later_w) / 2,
        btn_y + (BTN_H - 13) / 2,
        later_label, ghost_color,
    );
}

/// Simple word-wrap for changelog body text.
fn wrap_text(font: &FontCache, text: &str, max_w: i32) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in words {
        let test = if current.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", current, word)
        };
        if font.measure(&test) <= max_w as f32 {
            current = test;
        } else {
            if !current.is_empty() {
                lines.push(current);
            }
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(text.to_string());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3001_geometry_clamps_to_60_percent_of_window() {
        // 800 px tall window → max sheet height = 480 px.
        let g = geometry(1200, 800, 1000);
        assert!(
            g.sheet.3 <= 480,
            "sheet height {} exceeds 60% of 800 (480)",
            g.sheet.3
        );
        assert!(g.sheet.3 >= HEADER_H + FOOTER_H + 40);
    }

    #[test]
    fn bl3001_geometry_respects_small_content() {
        // With 60 px of content, natural height is HEADER_H + 60 + FOOTER_H = 172,
        // which exceeds the minimum (152) and stays below the max (480).
        let g = geometry(1200, 800, 60);
        assert_eq!(g.sheet.3, HEADER_H + 60 + FOOTER_H, "small content uses natural height within bounds");
    }

    #[test]
    fn bl3001_hit_test_update_now_button() {
        let g = geometry(1200, 800, 200);
        let (bx, by, bw, bh) = g.update_now;
        let hit = hit_test(&g, bx + bw / 2, by + bh / 2, 1.0);
        assert!(matches!(hit, Hit::UpdateNow(_)));
    }

    #[test]
    fn bl3001_hit_test_later_button() {
        let g = geometry(1200, 800, 200);
        let (bx, by, bw, bh) = g.later;
        let hit = hit_test(&g, bx + bw / 2, by + bh / 2, 1.0);
        assert_eq!(hit, Hit::Later);
    }

    #[test]
    fn bl3001_hit_test_dismiss_region() {
        let g = geometry(1200, 800, 200);
        let (dx, dy, _dw, dh) = g.dismiss;
        let hit = hit_test(&g, dx + 100, dy + dh / 2, 1.0);
        assert_eq!(hit, Hit::Dismiss);
    }

    #[test]
    fn bl3001_hit_test_outside_when_closed() {
        let g = geometry(1200, 800, 200);
        let hit = hit_test(&g, 600, 400, 0.0);
        assert_eq!(hit, Hit::Outside);
    }

    #[test]
    fn bl3001_hit_test_outside_above_sheet() {
        let g = geometry(1200, 800, 200);
        // Click well above the sheet.
        let hit = hit_test(&g, 600, 100, 1.0);
        assert_eq!(hit, Hit::Outside);
    }

    #[test]
    fn bl3001_motion_starts_closed_and_opens() {
        reset();
        let now = Instant::now();
        let f0 = advance(false, false, now);
        assert_eq!(f0, 0.0, "starts closed");
        let f1 = advance(true, false, now + std::time::Duration::from_millis(100));
        assert!(f1 > 0.0, "should begin opening after set_open(true)");
    }

    #[test]
    fn bl3001_reduce_motion_snaps_to_final() {
        reset();
        let now = Instant::now();
        let f = advance(true, true, now);
        assert_eq!(f, 1.0, "reduce motion should snap to fully open");
    }

    #[test]
    fn bl3001_geometry_buttons_are_within_sheet_bounds() {
        let g = geometry(1200, 800, 200);
        // Both buttons must be inside the sheet rect.
        let (bx, by, bw, bh) = g.update_now;
        assert!(inside(g.sheet, bx + bw / 2, by + bh / 2), "Update Now button outside sheet");
        let (lx, ly, lw, lh) = g.later;
        assert!(inside(g.sheet, lx + lw / 2, ly + lh / 2), "Later button outside sheet");
    }
}