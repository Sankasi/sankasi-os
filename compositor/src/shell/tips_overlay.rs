//! BL2619: first-boot tips overlay. After the welcome tour completes, a dismissible overlay appears once
//! showing three keyboard shortcuts (Super, Super+D, Super+Tab) with 48×48 px keycap illustrations and
//! one-line descriptions. Positioned 16 px from bottom-right corner, 280 px wide, auto-dismisses after
//! 8 s or on any keypress. "Don't show again" checkbox persists dismissal to dconf /org/sankasi/tips/shown.
//! Design decision: keycap glyphs use Inter Variable weight 700, text_primary on surface.

use crate::state::CompositorState;
use std::time::Instant;

/// Width of the tips overlay in logical pixels.
pub const WIDTH: u32 = 280;
/// Padding inside the overlay.
pub const PAD: u32 = 16;
/// Keycap size in logical pixels.
pub const KEYCAP: u32 = 48;
/// Gap between shortcut rows.
pub const ROW_GAP: u32 = 12;
/// Corner radius.
pub const RADIUS: f32 = 12.0;
/// Auto-dismiss duration in seconds.
pub const AUTO_DISMISS_SECS: u64 = 8;
/// Distance from bottom-right corner.
pub const CORNER_OFFSET: u32 = 16;

/// The three shortcuts shown in the tips overlay.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Super", "Open the Activities overview"),
    ("Super+D", "Show the desktop"),
    ("Super+Tab", "Switch between open apps"),
];

/// Dconf schema and key for persisting dismissal.
const DCONF_SCHEMA: &str = "org.sankasi.tips";
const DCONF_KEY: &str = "shown";

/// State for the tips overlay.
#[derive(Debug, Clone)]
pub struct TipsOverlay {
    /// When the overlay was shown (for auto-dismiss timer).
    pub shown_at: Option<Instant>,
    /// Whether the "Don't show again" checkbox is checked.
    pub dont_show_again: bool,
}

impl Default for TipsOverlay {
    fn default() -> Self {
        Self {
            shown_at: None,
            dont_show_again: false,
        }
    }
}

impl TipsOverlay {
    /// Whether the overlay is currently visible.
    pub fn is_visible(&self) -> bool {
        self.shown_at.is_some()
    }

    /// Show the overlay if it hasn't been dismissed permanently.
    pub fn show(&mut self) {
        if !is_persistently_dismissed() {
            self.shown_at = Some(Instant::now());
            self.dont_show_again = false;
        }
    }

    /// Dismiss the overlay. If `dont_show_again` is set, persist to dconf.
    pub fn dismiss(&mut self) {
        if self.dont_show_again {
            persist_dismissal();
        }
        self.shown_at = None;
    }

    /// Check if auto-dismiss timer has expired.
    pub fn check_auto_dismiss(&mut self) -> bool {
        if let Some(shown) = self.shown_at {
            if shown.elapsed().as_secs() >= AUTO_DISMISS_SECS {
                self.dismiss();
                return true;
            }
        }
        false
    }

    /// Toggle the "Don't show again" checkbox.
    pub fn toggle_dont_show(&mut self) {
        self.dont_show_again = !self.dont_show_again;
    }
}

/// Check if the tips overlay has been persistently dismissed via dconf.
fn is_persistently_dismissed() -> bool {
    match std::process::Command::new("gsettings")
        .args(["get", DCONF_SCHEMA, DCONF_KEY])
        .output()
    {
        Ok(out) if out.status.success() => {
            let val = String::from_utf8_lossy(&out.stdout);
            val.trim() == "true"
        }
        _ => marker_path().exists(),
    }
}

/// Persist dismissal to dconf (and marker file fallback).
fn persist_dismissal() {
    let _ = std::process::Command::new("gsettings")
        .args(["set", DCONF_SCHEMA, DCONF_KEY, "true"])
        .status();
    let path = marker_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, b"1");
}

/// Marker file path for persistent dismissal (fallback when dconf unavailable).
fn marker_path() -> std::path::PathBuf {
    std::path::PathBuf::from(
        std::env::var_os("HOME").unwrap_or_else(|| "/root".into()),
    )
    .join(".config/sankasi/tips-shown")
}

/// Layout for the tips overlay on an output of `w` x `h` at `scale`.
/// Returns (x, y, w, h) of the overlay container in output pixels.
pub fn layout(output_w: u32, output_h: u32, scale: u32) -> (u32, u32, u32, u32) {
    let s = scale.max(1);
    let ow = WIDTH * s;
    // Height: padding + 3 rows of (keycap + text line) + gaps + bottom padding + checkbox row
    let row_h = KEYCAP + 4;
    let oh = (PAD + 3 * row_h + 2 * ROW_GAP + PAD + 24) * s;
    let ox = output_w.saturating_sub(ow + CORNER_OFFSET * s);
    let oy = output_h.saturating_sub(oh + CORNER_OFFSET * s);
    (ox, oy, ow, oh)
}

/// Hit-test: returns Some(action) if the click lands on an interactive element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitAction {
    Checkbox,
    Dismiss,
}

pub fn hit_test(
    output_w: u32,
    output_h: u32,
    scale: u32,
    x: f64,
    y: f64,
) -> Option<HitAction> {
    let (ox, oy, ow, oh) = layout(output_w, output_h, scale);
    let s = scale.max(1) as f64;
    let fx = x - ox as f64;
    let fy = y - oy as f64;
    if fx < 0.0 || fy < 0.0 || fx > ow as f64 || fy > oh as f64 {
        return None;
    }
    // Checkbox row is at the bottom, 24*s tall, left-aligned with padding.
    let checkbox_y = (oh as f64 / s) - (PAD as f64 + 20.0);
    let checkbox_h = 20.0;
    if fy / s >= checkbox_y && fy / s <= checkbox_y + checkbox_h {
        return Some(HitAction::Checkbox);
    }
    Some(HitAction::Dismiss)
}

/// Draw the tips overlay onto `pixels` (RGBA, `w` x `h`).
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    let Some(_shown) = state.tips_overlay.shown_at else { return };
    let (ox, oy, ow, oh) = layout(w, h, scale);
    let s = scale.max(1);

    // Glass backdrop (semi-transparent dark surface).
    let surface_rgb: [u8; 3] = if state.windows_dark {
        [30, 30, 34]
    } else {
        [245, 245, 248]
    };
    let alpha: f32 = if state.windows_dark { 0.90 } else { 0.92 };
    super::blend_rect(pixels, w, h, ox as i32, oy as i32, ow as i32, oh as i32, surface_rgb, alpha);

    // Draw each shortcut row.
    let font_bold = super::inter_font_weight(700.0);
    let font_regular = super::inter_font_weight(400.0);
    let text_color: [u8; 4] = if state.windows_dark {
        [230, 230, 235, 255]
    } else {
        [30, 30, 35, 255]
    };
    let keycap_bg: [u8; 3] = if state.windows_dark {
        [55, 55, 62]
    } else {
        [220, 220, 228]
    };
    let keycap_text_color: [u8; 4] = if state.windows_dark {
        [240, 240, 245, 255]
    } else {
        [20, 20, 25, 255]
    };

    for (i, (keysym, desc)) in SHORTCUTS.iter().enumerate() {
        let row_y = oy + (PAD + i as u32 * (KEYCAP + 4 + ROW_GAP)) * s;
        let kx = ox + PAD * s;
        let ky = row_y;
        let ks = KEYCAP * s;

        // Keycap background (filled rect).
        super::fill_rect_px(pixels, w, h, (kx, ky, ks, ks), 0, keycap_bg);

        // Keycap label (centered).
        let label_size = 13.0 * s as f32;
        let label_w = text_width(&font_bold, keysym, label_size);
        let lx = kx + ((ks as f32 - label_w) / 2.0).round() as u32;
        let ly = ky + ((ks as f32 - label_size) / 2.0).round() as u32;
        super::draw_aa_text(pixels, w, h, lx, ly, keysym, keycap_text_color, &font_bold, label_size);

        // Description text (to the right of keycap).
        let desc_size = 12.0 * s as f32;
        let dx = kx + ks + 10 * s;
        let dy = ky + ((ks as f32 - desc_size) / 2.0).round() as u32;
        super::draw_aa_text(pixels, w, h, dx, dy, desc, text_color, &font_regular, desc_size);
    }

    // "Don't show again" checkbox at the bottom.
    let cb_y = oy + oh - (PAD + 18) * s;
    let cb_x = ox + PAD * s;
    let cb_size = 14 * s;
    let cb_border: [u8; 3] = if state.windows_dark {
        [100, 100, 110]
    } else {
        [160, 160, 170]
    };
    // Checkbox outline.
    super::blend_rect(pixels, w, h, cb_x as i32, cb_y as i32, cb_size as i32, cb_size as i32, cb_border, 1.0);
    // Checkmark if checked.
    if state.tips_overlay.dont_show_again {
        let inner = 4 * s;
        let fill: [u8; 3] = if state.windows_dark {
            [120, 180, 255]
        } else {
            [40, 100, 200]
        };
        super::fill_rect_px(
            pixels, w, h,
            (cb_x + inner, cb_y + inner, cb_size - 2 * inner, cb_size - 2 * inner),
            0, fill,
        );
    }
    // Label.
    let cb_label = "Don\u{2019}t show again";
    let cb_label_size = 11.0 * s as f32;
    let cb_lx = cb_x + cb_size + 6 * s;
    let cb_ly = cb_y + ((cb_size as f32 - cb_label_size) / 2.0).round() as u32;
    super::draw_aa_text(pixels, w, h, cb_lx, cb_ly, cb_label, text_color, &font_regular, cb_label_size);
}

fn text_width(font: &ab_glyph::FontRef<'static>, text: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sc = font.as_scaled(px);
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

#[cfg(test)]
#[path = "tips_overlay_tests.rs"]
mod tips_overlay_tests;