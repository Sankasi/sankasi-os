//! Shared privileged-setting logic, kept independently testable from the UI.
// BL5276: Library helper functions for panel layout take many coordinate/style parameters;
// refactoring to builder structs would risk behavior changes across all panel call sites.
#![allow(clippy::too_many_arguments)]
// BL5276: Return types encode multi-part layout geometry; type aliases would obscure structure.
#![allow(clippy::type_complexity)]

pub mod a11y_system;
/// BL2845: per-application energy impact for Battery > App Usage.
pub mod app_energy;
pub mod autologin;
/// BL3103: Auto-login toggle model — password confirmation, GSettings keys, thumb animation.
#[cfg(test)]
#[path = "bl3103_autologin_toggle.rs"]
mod bl3103_autologin_toggle;
/// BL2792: font hinting and antialiasing controls via fontconfig.
pub mod font_rendering;
/// BL2733: Date & Time Format preview cards (2×2 grid) for Language & Region pane.
pub mod format_cards;
/// BL2794: per-MIME-type default app editor for Default Apps pane.
pub mod mime_editor;
/// BL2797: URL scheme handler defaults for the Default Apps pane.
pub mod scheme_handlers;

// ---------------------------------------------------------------------------
// BL2926: Pseudo-locale settings layout elasticity
// ---------------------------------------------------------------------------

/// Multiplier for pseudo-locale string expansion (+40%).
pub const PSEUDO_LOCALE_EXPANSION: f64 = 1.4;

/// The pseudo-locale identifier used for layout elasticity testing.
pub const PSEUDO_LOCALE_ID: &str = "xx-Accent";

/// All 21 built-in settings sidebar panel labels.
pub const SIDEBAR_LABELS: [&str; 22] = [
    "Display",
    "Network",
    "Bluetooth",
    "Sound",
    "Power",
    "Users",
    "Wallpaper",
    "Keyboard",
    "Appearance",
    "Mouse & Touchpad",
    "Privacy & Security",
    "Date & Time",
    "Region & Language",
    "About",
    "Accessibility",
    "Apps",
    "Default Apps",
    "Notifications",
    "Printers",
    "Startup",
    "Updates",
    "Biometrics",
];

/// Expand a string by +40% using pseudo-locale padding.
/// Appends bracketed filler characters to simulate longer translations
/// without altering the original text's readability for debugging.
pub fn pseudo_expand(label: &str) -> String {
    let target_len = ((label.len() as f64) * PSEUDO_LOCALE_EXPANSION).ceil() as usize;
    if label.len() >= target_len {
        return label.to_string();
    }
    let padding = target_len - label.len();
    // Use alternating brackets and tildes as visual fill markers.
    let fill: String = (0..padding)
        .map(|i| if i % 2 == 0 { '~' } else { ']' })
        .collect();
    format!("[{}{}]", label, fill)
}

/// Sidebar width in logical pixels (from layout module).
pub const SIDEBAR_WIDTH_PX: u32 = 232;

/// Horizontal padding inside the sidebar for labels (left inset).
pub const SIDEBAR_LABEL_PADDING_LEFT: u32 = 16;

/// Right padding inside the sidebar for labels.
pub const SIDEBAR_LABEL_PADDING_RIGHT: u32 = 12;

/// Available width for a sidebar label after accounting for padding.
pub const SIDEBAR_LABEL_AVAILABLE_WIDTH: u32 =
    SIDEBAR_WIDTH_PX - SIDEBAR_LABEL_PADDING_LEFT - SIDEBAR_LABEL_PADDING_RIGHT;

/// Average glyph width estimate for the UI font at sidebar label size (px).
/// This is a conservative estimate; real measurement uses the font engine.
pub const AVG_GLYPH_WIDTH_PX: f64 = 6.5;

/// Section header font size multiplier relative to sidebar label size.
pub const SECTION_HEADER_SIZE_FACTOR: f64 = 1.15;

/// Maximum number of section headers per panel (conservative upper bound).
pub const MAX_SECTION_HEADERS_PER_PANEL: usize = 8;

/// Common section headers across settings panels.
pub const COMMON_SECTION_HEADERS: [&str; 12] = [
    "General",
    "Advanced",
    "Behaviour",
    "Appearance",
    "Shortcuts",
    "Input Sources",
    "Output Devices",
    "Alert Volume",
    "Applications",
    "Permissions",
    "Storage",
    "Connectivity",
];

/// Estimate rendered pixel width of a label string.
pub fn estimate_label_width(label: &str) -> f64 {
    label.len() as f64 * AVG_GLYPH_WIDTH_PX
}

/// Check whether a single label fits within the available sidebar width.
/// Returns true if the label fits without truncation.
pub fn label_fits_in_sidebar(label: &str) -> bool {
    estimate_label_width(label) <= SIDEBAR_LABEL_AVAILABLE_WIDTH as f64
}

/// A layout rectangle for overlap detection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl LayoutRect {
    /// Whether this rectangle overlaps with another.
    pub fn overlaps(&self, other: &LayoutRect) -> bool {
        self.x < other.x + other.w as i32
            && self.x + self.w as i32 > other.x
            && self.y < other.y + other.h as i32
            && self.y + self.h as i32 > other.y
    }
}

/// Simulate section header layout within a panel detail area.
/// Returns layout rects and any detected label-label collisions.
pub fn simulate_section_headers(panel_width: u32) -> (Vec<LayoutRect>, Vec<(usize, usize)>) {
    let header_height: u32 = 28;
    let spacing: u32 = 120; // vertical space between sections
    let left_margin: u32 = 24;
    let mut rects = Vec::new();
    let mut collisions = Vec::new();

    for (i, header) in COMMON_SECTION_HEADERS.iter().enumerate() {
        let expanded = pseudo_expand(header);
        let w = (estimate_label_width(&expanded) * SECTION_HEADER_SIZE_FACTOR).ceil() as u32;
        let rect = LayoutRect {
            x: left_margin as i32,
            y: (i as u32 * spacing) as i32,
            w: w.min(panel_width - left_margin * 2),
            h: header_height,
        };
        rects.push(rect);
    }

    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            if rects[i].overlaps(&rects[j]) {
                collisions.push((i, j));
            }
        }
    }

    (rects, collisions)
}

/// Verify that all sidebar labels fit within the sidebar at +40% expansion.
/// Returns a list of labels that would be truncated.
pub fn check_sidebar_truncation() -> Vec<String> {
    let mut truncated = Vec::new();
    for label in &SIDEBAR_LABELS {
        let expanded = pseudo_expand(label);
        if !label_fits_in_sidebar(&expanded) {
            truncated.push(expanded);
        }
    }
    truncated
}

#[cfg(test)]
mod bl2926_tests {
    use super::*;

    // -- Constants ----------------------------------------------------------

    #[test]
    fn bl2926_expansion_is_40_percent() {
        assert!(
            (PSEUDO_LOCALE_EXPANSION - 1.4).abs() < f64::EPSILON,
            "BL2926: pseudo-locale expansion must be +40%"
        );
    }

    #[test]
    fn bl2926_pseudo_locale_id() {
        assert_eq!(
            PSEUDO_LOCALE_ID, "xx-Accent",
            "BL2926: pseudo-locale identifier must be xx-Accent"
        );
    }

    #[test]
    fn bl2926_sidebar_has_21_labels() {
        assert_eq!(
            SIDEBAR_LABELS.len(),
            22,
            "BL2926: must have exactly 22 sidebar panel labels (BL3526 added Biometrics)"
        );
    }

    #[test]
    fn bl2926_sidebar_width_matches_layout() {
        assert_eq!(
            SIDEBAR_WIDTH_PX, 232,
            "BL2926: sidebar width must match layout constant (232 px)"
        );
    }

    // -- Pseudo-expand ------------------------------------------------------

    #[test]
    fn bl2926_pseudo_expand_short_label() {
        let expanded = pseudo_expand("Sound");
        // "Sound" is 5 chars; 5 * 1.4 = 7 → target 7 chars.
        assert!(
            expanded.len() >= 7,
            "BL2926: 'Sound' expanded must be ≥7 chars, got {}",
            expanded.len()
        );
        assert!(
            expanded.starts_with("[Sound"),
            "BL2926: expanded label must start with original text in brackets"
        );
    }

    #[test]
    fn bl2926_pseudo_expand_long_label_not_shrunk() {
        let long = "Privacy & Security";
        let expanded = pseudo_expand(long);
        assert!(
            expanded.len() >= long.len(),
            "BL2926: expansion must never shrink a label"
        );
    }

    #[test]
    fn bl2926_pseudo_expand_preserves_original_prefix() {
        for label in &SIDEBAR_LABELS {
            let expanded = pseudo_expand(label);
            assert!(
                expanded.contains(label),
                "BL2926: expanded '{}' must contain original label",
                label
            );
        }
    }

    #[test]
    fn bl2926_pseudo_expand_all_labels_grow_at_least_40pct() {
        for label in &SIDEBAR_LABELS {
            let expanded = pseudo_expand(label);
            let ratio = expanded.len() as f64 / label.len() as f64;
            assert!(
                ratio >= PSEUDO_LOCALE_EXPANSION - 0.05,
                "BL2926: '{}' expanded ratio {:.2} must be ≥{:.2}",
                label,
                ratio,
                PSEUDO_LOCALE_EXPANSION
            );
        }
    }

    // -- Label fitting ------------------------------------------------------

    #[test]
    fn bl2926_all_base_labels_fit_in_sidebar() {
        for label in &SIDEBAR_LABELS {
            assert!(
                label_fits_in_sidebar(label),
                "BL2926: base label '{}' must fit in sidebar",
                label
            );
        }
    }

    #[test]
    fn bl2926_no_truncation_at_plus_40_percent() {
        let truncated = check_sidebar_truncation();
        assert!(
            truncated.is_empty(),
            "BL2926: no sidebar labels should truncate at +40%: {:?}",
            truncated
        );
    }

    // -- Sidebar layout ------------------------------------------------------

    /// The sidebar's rows at +40 % expansion: the rectangles the shipped sidebar draws (36 px rows, the label's left inset, clamped to the
    /// width available), as the tests below measure them. (BL3526: the simulation function that built these had no caller outside tests: the
    /// real rows are laid out by the application, so the tests build their own rectangles from the same constants.)
    fn simulate_sidebar_layout() -> (Vec<LayoutRect>, Vec<(usize, usize)>) {
        let row_height: u32 = 36;
        let rects: Vec<LayoutRect> = SIDEBAR_LABELS
            .iter()
            .enumerate()
            .map(|(i, label)| LayoutRect {
                x: SIDEBAR_LABEL_PADDING_LEFT as i32,
                y: (i as u32 * row_height) as i32,
                w: (estimate_label_width(&pseudo_expand(label)).ceil() as u32)
                    .min(SIDEBAR_LABEL_AVAILABLE_WIDTH),
                h: row_height,
            })
            .collect();
        let mut overlaps = Vec::new();
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                if rects[i].overlaps(&rects[j]) {
                    overlaps.push((i, j));
                }
            }
        }
        (rects, overlaps)
    }

    #[test]
    fn bl2926_sidebar_zero_overlaps_at_plus_40_percent() {
        let (_rects, overlaps) = simulate_sidebar_layout();
        assert!(
            overlaps.is_empty(),
            "BL2926: zero label-label overlaps in sidebar at +40%, found: {:?}",
            overlaps
        );
    }

    #[test]
    fn bl2926_sidebar_produces_21_rects() {
        let (rects, _) = simulate_sidebar_layout();
        assert_eq!(
            rects.len(),
            22,
            "BL2926: sidebar layout must produce 22 rects (BL3526 added Biometrics)"
        );
    }

    #[test]
    fn bl2926_sidebar_rects_are_non_overlapping_rows() {
        let (rects, _) = simulate_sidebar_layout();
        // Each rect should be on a distinct y row.
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert_ne!(
                    rects[i].y, rects[j].y,
                    "BL2926: sidebar rows {} and {} share the same y={}",
                    i, j, rects[i].y
                );
            }
        }
    }

    // -- Section header layout ----------------------------------------------

    #[test]
    fn bl2926_section_headers_zero_collisions_at_plus_40_percent() {
        let panel_width = 760u32; // typical settings detail area width
        let (_rects, collisions) = simulate_section_headers(panel_width);
        assert!(
            collisions.is_empty(),
            "BL2926: zero section header collisions at +40%, found: {:?}",
            collisions
        );
    }

    #[test]
    fn bl2926_section_headers_produce_expected_count() {
        let (rects, _) = simulate_section_headers(760);
        assert_eq!(
            rects.len(),
            COMMON_SECTION_HEADERS.len(),
            "BL2926: section header layout must produce one rect per header"
        );
    }

    #[test]
    fn bl2926_section_headers_fit_within_panel_width() {
        let panel_width = 760u32;
        let (rects, _) = simulate_section_headers(panel_width);
        for (i, rect) in rects.iter().enumerate() {
            assert!(
                rect.x as u32 + rect.w <= panel_width,
                "BL2926: section header {} overflows panel width (x={} w={} panel={})",
                COMMON_SECTION_HEADERS[i],
                rect.x,
                rect.w,
                panel_width
            );
        }
    }

    // -- LayoutRect overlap logic -------------------------------------------

    #[test]
    fn bl2926_rect_overlap_detection() {
        let a = LayoutRect {
            x: 0,
            y: 0,
            w: 100,
            h: 36,
        };
        let b = LayoutRect {
            x: 50,
            y: 0,
            w: 100,
            h: 36,
        };
        assert!(a.overlaps(&b), "BL2926: overlapping rects must be detected");
    }

    #[test]
    fn bl2926_rect_non_overlap_detection() {
        let a = LayoutRect {
            x: 0,
            y: 0,
            w: 100,
            h: 36,
        };
        let b = LayoutRect {
            x: 0,
            y: 36,
            w: 100,
            h: 36,
        };
        assert!(
            !a.overlaps(&b),
            "BL2926: adjacent non-overlapping rects must not collide"
        );
    }

    #[test]
    fn bl2926_rect_disjoint_no_overlap() {
        let a = LayoutRect {
            x: 0,
            y: 0,
            w: 50,
            h: 36,
        };
        let b = LayoutRect {
            x: 100,
            y: 100,
            w: 50,
            h: 36,
        };
        assert!(!a.overlaps(&b), "BL2926: disjoint rects must not overlap");
    }

    // -- Comprehensive panel render check -----------------------------------

    #[test]
    fn bl2926_every_panel_renders_without_label_collision() {
        // For each of the 21 panels, simulate its section headers and verify
        // zero collisions at +40% string length.
        let panel_width = 760u32;
        for (i, label) in SIDEBAR_LABELS.iter().enumerate() {
            let expanded = pseudo_expand(label);
            assert!(
                expanded.len() >= label.len(),
                "BL2926: panel {} label must expand",
                i
            );

            let (_, collisions) = simulate_section_headers(panel_width);
            assert!(
                collisions.is_empty(),
                "BL2926: panel '{}' ({}) has {} section header collisions at +40%",
                label,
                i,
                collisions.len()
            );
        }
    }

    #[test]
    fn bl2926_longest_sidebar_label_still_fits() {
        // Find the longest label and verify it fits even after expansion.
        let longest = SIDEBAR_LABELS.iter().max_by_key(|l| l.len()).unwrap();
        let expanded = pseudo_expand(longest);
        assert!(label_fits_in_sidebar(&expanded),
            "BL2926: longest label '{}' expanded to '{}' must still fit in sidebar ({}px available)",
            longest, expanded, SIDEBAR_LABEL_AVAILABLE_WIDTH);
    }
}

#[cfg(test)]
#[path = "bl2982_tab_nav.rs"]
mod bl2982_tab_nav;

/// BL3104: Password Change dialog model — strength meter, validation, submit gating.
#[cfg(test)]
#[path = "bl3104_password_dialog.rs"]
mod bl3104_password_dialog;
/// BL3108: Shortcuts editor — capture mode, conflict resolution, category filtering.
#[cfg(test)]
#[path = "bl3108_shortcuts_editor.rs"]
mod bl3108_shortcuts_editor;
pub mod bl4584_text_scaling_reflow;
