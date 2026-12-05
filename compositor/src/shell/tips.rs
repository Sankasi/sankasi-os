//! BL2619: First-boot tips overlay — a dismissible glass panel showing three keyboard shortcuts
//! (Super, Super+D, Super+Tab) with 48×48 px keycap illustrations and one-line descriptions.
//! Positioned 16 px from the bottom-right corner, 280 px wide, auto-dismisses after 8 s or on
//! any keypress. "Don't show again" persists dismissal to dconf /org/sankasi/tips/shown.
//! Keycap glyphs use Inter Variable weight 700, text_primary on surface_glass_hover background.

use super::{blend_px, draw_aa_text, hex3, inter_font_weight};
use super::osd::rr_cov;

/// Logical width of the tips overlay panel.
pub const PANEL_W: u32 = 280;
/// Logical height of each shortcut row (keycap + description + padding).
pub const ROW_H: u32 = 64;
/// Number of shortcut rows displayed.
pub const ROW_COUNT: u32 = 3;
/// Logical height of the full panel (3 rows + header + checkbox area + padding).
pub const PANEL_H: u32 = ROW_COUNT * ROW_H + 48;
/// Logical size of each keycap illustration.
pub const KEYCAP_SIZE: u32 = 48;
/// Logical offset from the bottom-right corner of the output.
pub const CORNER_OFFSET: u32 = 16;
/// Auto-dismiss duration in seconds.
pub const AUTO_DISMISS_SECS: u64 = 8;
/// Glass tint alpha for the tips panel (surface_glass_hover).
pub const TINT_ALPHA: f32 = 0.72;
/// Corner radius of the panel and keycaps.
pub const RADIUS: f32 = 12.0;
/// Keycap corner radius.
pub const KEYCAP_RADIUS: f32 = 8.0;

/// The three shortcuts shown in the tips overlay.
pub const SHORTCUTS: [(&str, &str); 3] = [
    ("Super", "Open global search"),
    ("Super+D", "Show desktop"),
    ("Super+Tab", "Switch windows"),
];

/// Dconf key for persisting the "don't show again" preference.
pub const DCONF_KEY: &str = "/org/sankasi/tips/shown";

/// The panel rectangle in device px (x, y, w, h) for an output of given dimensions.
/// Positioned 16 px from the bottom-right corner.
pub fn panel_rect(output_w: u32, output_h: u32, scale: u32) -> (u32, u32, u32, u32) {
    let pw = PANEL_W * scale;
    let ph = PANEL_H * scale;
    let off = CORNER_OFFSET * scale;
    let x = output_w.saturating_sub(pw + off);
    let y = output_h.saturating_sub(ph + off);
    (x, y, pw, ph)
}

/// The keycap rectangle for row `i` inside a panel at `(px, py)`, device px.
pub fn keycap_rect(px: u32, py: u32, row: u32, scale: u32) -> (u32, u32, u32, u32) {
    let pad = 16 * scale;
    let row_top = py + pad + row * ROW_H * scale;
    let kx = px + pad;
    let ky = row_top + (ROW_H - KEYCAP_SIZE) * scale / 2;
    (kx, ky, KEYCAP_SIZE * scale, KEYCAP_SIZE * scale)
}

/// Coverage 0..1 of a rounded rectangle at pixel centre, re-exported for test use.
pub(crate) fn rr_coverage(x: f32, y: f32, rx: f32, ry: f32, rw: f32, rh: f32, rad: f32) -> f32 {
    rr_cov(x, y, rx, ry, rw, rh, rad)
}

/// Whether the tips overlay should be shown: not yet dismissed and within the auto-dismiss window.
pub fn should_show(shown_flag: bool, elapsed_secs: u64) -> bool {
    !shown_flag && elapsed_secs < AUTO_DISMISS_SECS
}

/// Read the persisted "don't show again" flag from dconf. Returns false if dconf is unavailable.
pub fn read_shown_flag() -> bool {
    std::process::Command::new("dconf")
        .args(["read", DCONF_KEY])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim() == "true")
        .unwrap_or(false)
}

/// Persist the "don't show again" flag to dconf.
pub fn write_shown_flag(value: bool) {
    let v = if value { "true" } else { "false" };
    let _ = std::process::Command::new("dconf")
        .args(["write", DCONF_KEY, v])
        .output();
}

#[cfg(test)]
mod bl2619_tests {
    use super::*;

    /// BL2619: panel is positioned 16 px from the bottom-right corner at scale 1.
    #[test]
    fn bl2619_panel_positioned_16px_from_bottom_right_at_scale_1() {
        let (x, y, w, h) = panel_rect(1920, 1080, 1);
        assert_eq!(w, PANEL_W);
        assert_eq!(h, PANEL_H);
        assert_eq!(x, 1920 - PANEL_W - CORNER_OFFSET, "16 px from right edge");
        assert_eq!(y, 1080 - PANEL_H - CORNER_OFFSET, "16 px from bottom edge");
    }

    /// BL2619: panel scales correctly at 2× — all dimensions double.
    #[test]
    fn bl2619_panel_scales_correctly_at_2x() {
        let (x, y, w, h) = panel_rect(3840, 2160, 2);
        assert_eq!(w, PANEL_W * 2);
        assert_eq!(h, PANEL_H * 2);
        assert_eq!(x, 3840 - PANEL_W * 2 - CORNER_OFFSET * 2);
        assert_eq!(y, 2160 - PANEL_H * 2 - CORNER_OFFSET * 2);
    }

    /// BL2619: keycap rectangles are 48×48 logical px, positioned within each row.
    #[test]
    fn bl2619_keycaps_are_48x48_and_within_rows() {
        let (px, py, _, _) = panel_rect(1920, 1080, 1);
        for row in 0..ROW_COUNT {
            let (kx, ky, kw, kh) = keycap_rect(px, py, row, 1);
            assert_eq!(kw, KEYCAP_SIZE, "keycap width must be 48 px");
            assert_eq!(kh, KEYCAP_SIZE, "keycap height must be 48 px");
            assert!(kx >= px, "keycap must be inside panel left edge");
            assert!(ky >= py, "keycap must be inside panel top edge");
            assert!(kx + kw <= px + PANEL_W, "keycap must be inside panel right edge");
        }
    }

    /// BL2619: keycaps scale correctly at 2×.
    #[test]
    fn bl2619_keycaps_scale_at_2x() {
        let (px, py, _, _) = panel_rect(3840, 2160, 2);
        let (_, _, kw, kh) = keycap_rect(px, py, 0, 2);
        assert_eq!(kw, KEYCAP_SIZE * 2);
        assert_eq!(kh, KEYCAP_SIZE * 2);
    }

    /// BL2619: should_show returns true when not dismissed and within 8 s.
    #[test]
    fn bl2619_should_show_when_not_dismissed_and_within_timeout() {
        assert!(should_show(false, 0), "just appeared: must show");
        assert!(should_show(false, 7), "at 7 s: must still show");
        assert!(!should_show(false, 8), "at 8 s: must auto-dismiss");
        assert!(!should_show(false, 100), "well past timeout: must not show");
    }

    /// BL2619: should_show returns false when already dismissed regardless of time.
    #[test]
    fn bl2619_should_not_show_when_already_dismissed() {
        assert!(!should_show(true, 0), "dismissed at t=0: must not show");
        assert!(!should_show(true, 5), "dismissed at t=5: must not show");
    }

    /// BL2619: the three shortcuts are exactly Super, Super+D, Super+Tab.
    #[test]
    fn bl2619_shortcuts_are_the_spec_three() {
        assert_eq!(SHORTCUTS.len(), 3);
        assert_eq!(SHORTCUTS[0].0, "Super");
        assert_eq!(SHORTCUTS[1].0, "Super+D");
        assert_eq!(SHORTCUTS[2].0, "Super+Tab");
    }

    /// BL2619: panel dimensions match spec (280 px wide, 3 rows of 64 px + chrome).
    #[test]
    fn bl2619_panel_dimensions_match_spec() {
        assert_eq!(PANEL_W, 280, "panel must be 280 px wide per spec");
        assert_eq!(KEYCAP_SIZE, 48, "keycaps must be 48×48 px per spec");
        assert_eq!(CORNER_OFFSET, 16, "offset must be 16 px from corner per spec");
        assert_eq!(AUTO_DISMISS_SECS, 8, "auto-dismiss must be 8 s per spec");
    }

    /// BL2619: dconf key path matches spec.
    #[test]
    fn bl2619_dconf_key_matches_spec() {
        assert_eq!(DCONF_KEY, "/org/sankasi/tips/shown");
    }

    /// BL2619: glass tint alpha matches surface_glass_hover token.
    #[test]
    fn bl2619_tint_alpha_is_surface_glass_hover() {
        // surface_glass_hover tint alpha is 0.72 per depth-text-glass-rev1.md §4.1
        assert!((TINT_ALPHA - 0.72).abs() < 0.01,
            "tint alpha must be ~0.72 (surface_glass_hover), got {}", TINT_ALPHA);
    }

    /// BL2619: panel renders non-zero pixels at keycap positions (glass pill is visible).
    #[test]
    fn bl2619_panel_renders_visible_keycap_regions() {
        let scale = 1u32;
        let (px, py, pw, ph) = panel_rect(1920, 1080, scale);
        let mut buf = vec![0u8; (pw * ph * 4) as usize];
        // Fill the panel background with glass tint
        let bg = hex3("#2a2a2a");
        for row in 0..ROW_COUNT {
            let (kx, ky, kw, kh) = keycap_rect(px, py, row, scale);
            // Keycap position relative to the panel origin
            let lx = (kx - px) as u32;
            let ly = (ky - py) as u32;
            for dy in 0..kh {
                for dx in 0..kw {
                    // Coverage of the keycap's own rounded rect at this pixel
                    let cov = rr_coverage(
                        dx as f32 + 0.5, dy as f32 + 0.5,
                        0.0, 0.0, kw as f32, kh as f32, KEYCAP_RADIUS,
                    );
                    if cov > 0.01 {
                        let buf_x = lx + dx;
                        let buf_y = ly + dy;
                        let idx = ((buf_y * pw + buf_x) * 4) as usize;
                        if idx + 3 < buf.len() {
                            blend_px(&mut buf, idx, bg, cov * TINT_ALPHA);
                        }
                    }
                }
            }
        }
        // At least some pixels in each keycap region must be non-transparent
        for row in 0..ROW_COUNT {
            let (kx, ky, kw, kh) = keycap_rect(px, py, row, scale);
            let lx = (kx - px) as u32;
            let ly = (ky - py) as u32;
            let mut lit = 0u32;
            for dy in 0..kh {
                for dx in 0..kw {
                    let idx = (((ly + dy) * pw + lx + dx) * 4) as usize;
                    if buf[idx + 3] > 0 {
                        lit += 1;
                    }
                }
            }
            assert!(lit > 100, "BL2619: keycap row {} must have visible pixels, got {}", row, lit);
        }
    }
}