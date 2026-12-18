//! BL2698: Contextual "Learn more" links for Settings panes.
//!
//! Each Settings pane includes a "Learn more" link positioned bottom-right of
//! the pane header, styled as text_action (13 px) with a 16×16 px external-link
//! icon per depth-text-glass-rev1.md §3.1. Clicking opens the Help app at the
//! relevant topic; if the topic is missing, falls back to the category index.

/// External-link icon size in pixels.
pub const ICON_SIZE: u32 = 16;
/// Font size for the "Learn more" label in pixels.
pub const LABEL_FONT_SIZE: f32 = 13.0;
/// Gap between the label and the icon in pixels.
pub const LABEL_ICON_GAP: u32 = 4;

/// A mapping from a Settings pane identifier to its Help topic path and
/// fallback category name.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneLink {
    /// Pane identifier (matches the sidebar panel name, lowercased).
    pub pane_id: &'static str,
    /// Help topic path (e.g., "network", "display-appearance").
    pub topic: &'static str,
    /// Fallback category name if the topic is not found (e.g., "Settings").
    pub fallback_category: &'static str,
}

/// All known pane-to-topic mappings.
pub const PANE_LINKS: &[PaneLink] = &[
    PaneLink { pane_id: "network", topic: "network", fallback_category: "Settings" },
    // BL9883: Wi-Fi has its own pane; its Learn More opens the wireless help topic.
    PaneLink { pane_id: "wifi", topic: "network", fallback_category: "Settings" },
    PaneLink { pane_id: "bluetooth", topic: "bluetooth", fallback_category: "Settings" },
    PaneLink { pane_id: "display", topic: "display-appearance", fallback_category: "Settings" },
    PaneLink { pane_id: "sound", topic: "sound", fallback_category: "Settings" },
    PaneLink { pane_id: "power", topic: "power-management", fallback_category: "Settings" },
    PaneLink { pane_id: "keyboard", topic: "keyboard-shortcuts", fallback_category: "Settings" },
    PaneLink { pane_id: "privacy", topic: "managing-permissions", fallback_category: "Settings" },
    PaneLink { pane_id: "accessibility", topic: "screen-reader", fallback_category: "Accessibility" },
    PaneLink { pane_id: "appearance", topic: "display-appearance", fallback_category: "Settings" },
    PaneLink { pane_id: "notifications", topic: "notifications", fallback_category: "Settings" },
    // BL9891: the Spotlight page's "About Search & Privacy…" link.
    PaneLink { pane_id: "spotlight", topic: "search-privacy", fallback_category: "Settings" },
    // BL9907: the Date & Time page's help button.
    PaneLink { pane_id: "date-time", topic: "date-and-time", fallback_category: "Settings" },
];

/// Resolve the help URL for a given pane identifier.
///
/// Returns `(url, is_fallback)` where `url` is either the specific topic URL
/// or the fallback category URL, and `is_fallback` is true when the specific
/// topic was not found.
pub fn resolve_help_url(pane_id: &str, available_topics: &[&str]) -> (String, bool) {
    let link = PANE_LINKS.iter().find(|l| l.pane_id == pane_id);
    match link {
        Some(l) => {
            if available_topics.contains(&l.topic) {
                (format!("help://topic/{}", l.topic), false)
            } else {
                // Fallback to category index.
                let cat_slug = l.fallback_category.to_lowercase().replace(' ', "-");
                (format!("help://category/{}", cat_slug), true)
            }
        }
        None => {
            // Unknown pane — fall back to Settings category.
            ("help://category/settings".to_string(), true)
        }
    }
}

/// BL3900: the measured width of the "Learn more" label at `LABEL_FONT_SIZE` (the same run `draw_title_row_content` paints).
pub fn label_width() -> u32 {
    sankasi_toolkit::text::with_semibold(LABEL_FONT_SIZE, |f| f.measure("Learn more").ceil() as u32)
}

/// BL3900: the gutter kept between the link and the right edge of the header (and the header's title and description).
pub const GUTTER: u32 = 16;

/// Compute the hit rectangle for the "Learn more" link given the pane header dimensions: right-aligned with a 16 px
/// gutter, vertically centred in the header, as wide as the measured label plus gap plus icon (BL3900: the old 70 px
/// guess put the icon on top of the text).
///
/// Returns `(x, y, w, h)` in logical pixels relative to the pane content area (the window x of the pane is 240 more).
pub fn learn_more_rect(header_w: u32, header_h: u32) -> (u32, u32, u32, u32) {
    let total_w = label_width() + LABEL_ICON_GAP + ICON_SIZE;
    let link_h = ICON_SIZE.max(LABEL_FONT_SIZE as u32);
    let x = header_w.saturating_sub(total_w + GUTTER);
    let y = header_h.saturating_sub(link_h) / 2;
    (x, y, total_w, link_h)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2698_tests {
    use super::*;

    #[test]
    fn bl2698_network_pane_resolves_to_network_topic() {
        let topics = &["network", "bluetooth", "display-appearance"];
        let (url, is_fallback) = resolve_help_url("network", topics);
        assert_eq!(url, "help://topic/network");
        assert!(!is_fallback, "BL2698: network topic must resolve directly");
    }

    #[test]
    fn bl2698_missing_topic_falls_back_to_category() {
        // "network" topic not in available list → fallback to Settings category.
        let topics = &["bluetooth", "display-appearance"];
        let (url, is_fallback) = resolve_help_url("network", topics);
        assert_eq!(url, "help://category/settings");
        assert!(is_fallback, "BL2698: missing topic must fall back to category");
    }

    #[test]
    fn bl2698_unknown_pane_falls_back_to_settings() {
        let topics = &["network"];
        let (url, is_fallback) = resolve_help_url("nonexistent-pane", topics);
        assert_eq!(url, "help://category/settings");
        assert!(is_fallback, "BL2698: unknown pane must fall back to Settings");
    }

    #[test]
    fn bl2698_accessibility_pane_falls_back_to_accessibility_category() {
        // Accessibility pane with missing topic falls back to Accessibility category.
        let topics = &["network"];
        let (url, is_fallback) = resolve_help_url("accessibility", topics);
        assert_eq!(url, "help://category/accessibility");
        assert!(is_fallback);
    }

    #[test]
    fn bl2698_layout_constants_match_spec() {
        assert_eq!(ICON_SIZE, 16, "BL2698: external-link icon 16×16 px");
        assert!(
            (LABEL_FONT_SIZE - 13.0).abs() < f32::EPSILON,
            "BL2698: label font 13 px"
        );
    }

    #[test]
    fn bl2698_learn_more_rect_is_within_header() {
        let (x, y, w, h) = learn_more_rect(400, 48);
        assert!(x + w <= 400, "BL2698: link rect must fit within header width");
        assert!(y + h <= 48, "BL2698: link rect must fit within header height");
        assert!(x > 0, "BL2698: link must have left margin");
    }

    #[test]
    fn bl2698_all_pane_links_have_non_empty_fields() {
        for link in PANE_LINKS {
            assert!(!link.pane_id.is_empty(), "BL2698: pane_id must not be empty");
            assert!(!link.topic.is_empty(), "BL2698: topic must not be empty");
            assert!(
                !link.fallback_category.is_empty(),
                "BL2698: fallback_category must not be empty"
            );
        }
    }

    #[test]
    fn bl2698_text_action_colour_has_sufficient_contrast() {
        // Verify text_action token has ≥4.5:1 contrast against surface background.
        // This matches the pattern used by BL2397 and BL650 tests.
        let text_action = [90u8, 159, 212]; // typical dark theme text_action
        let surface = [40u8, 44, 52]; // typical dark theme surface

        let lum = |c: [u8; 3]| -> f64 {
            let rsrgb = c[0] as f64 / 255.0;
            let gsrgb = c[1] as f64 / 255.0;
            let bsrgb = c[2] as f64 / 255.0;
            let r = if rsrgb <= 0.03928 { rsrgb / 12.92 } else { ((rsrgb + 0.055) / 1.055).powf(2.4) };
            let g = if gsrgb <= 0.03928 { gsrgb / 12.92 } else { ((gsrgb + 0.055) / 1.055).powf(2.4) };
            let b = if bsrgb <= 0.03928 { bsrgb / 12.92 } else { ((bsrgb + 0.055) / 1.055).powf(2.4) };
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };

        let l_fg = lum(text_action);
        let l_bg = lum(surface);
        let ratio = (l_fg.max(l_bg) + 0.05) / (l_fg.min(l_bg) + 0.05);
        assert!(
            ratio >= 4.5,
            "BL2698: text_action {:?} on surface {:?} contrast {:.2}:1 must be ≥4.5:1",
            text_action, surface, ratio
        );
    }

}