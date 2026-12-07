//! BL3204: Contextual help pane — a 320 px sidebar attached to the right edge
//! of any app window, toggled by F1 or Help > Contextual Help. Content is
//! rendered from bundled Markdown sections indexed by the focused UI element.
//!
//! Design decisions (from backlog):
//! - Width: 320 px, `material.sidebar` medium blur per fluid.md §11.1
//! - Motion: slides in/out from right at fast token (140 ms) per look-and-feel.md §9
//! - Sections indexed by focus id prefix (e.g. "search" → "Searching Files")
//! - Pane state tracks open/close animation and current section key

use sankasi_toolkit::controls::aa_round_rect;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_toolkit::typography::Role;
use sankasi_ui::theme::Theme;

/// BL3204: contextual help pane width in logical pixels.
pub const PANE_WIDTH: i32 = 320;

/// BL3204: slide animation duration in ms (fast token per look-and-feel.md §9).
pub const SLIDE_MS: u64 = 140;

/// BL3204: padding inside the pane content area.
const PADDING: i32 = 16;

/// BL3204: a help section that can be displayed in the contextual pane.
#[derive(Clone, Debug)]
pub struct HelpSection {
    /// Key used to match against focused UI element ids (prefix match).
    pub key: &'static str,
    /// Section title displayed as headline.
    pub title: &'static str,
    /// Markdown-like content (plain text with \n for paragraphs, **bold** supported).
    pub content: &'static str,
}

/// BL3204: animation state of the contextual help pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaneState {
    /// Pane is fully closed.
    Closed,
    /// Pane is sliding in (elapsed_ms since toggle).
    Opening { elapsed_ms: u64 },
    /// Pane is fully open.
    Open,
    /// Pane is sliding out (elapsed_ms since toggle).
    Closing { elapsed_ms: u64 },
}

impl PaneState {
    /// Whether the pane is currently visible (opening, open, or closing).
    pub fn is_visible(self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Slide progress 0.0 (fully hidden) → 1.0 (fully revealed).
    pub fn progress(self) -> f32 {
        match self {
            Self::Closed => 0.0,
            Self::Opening { elapsed_ms } => {
                (elapsed_ms as f64 / SLIDE_MS as f64).min(1.0) as f32
            }
            Self::Open => 1.0,
            Self::Closing { elapsed_ms } => {
                1.0 - (elapsed_ms as f64 / SLIDE_MS as f64).min(1.0) as f32
            }
        }
    }

    /// Advance animation by `delta_ms`. Returns true if still animating.
    pub fn tick(&mut self, delta_ms: u64) -> bool {
        match *self {
            Self::Opening { elapsed_ms } => {
                let next = elapsed_ms + delta_ms;
                if next >= SLIDE_MS {
                    *self = Self::Open;
                    false
                } else {
                    *self = Self::Opening { elapsed_ms: next };
                    true
                }
            }
            Self::Closing { elapsed_ms } => {
                let next = elapsed_ms + delta_ms;
                if next >= SLIDE_MS {
                    *self = Self::Closed;
                    false
                } else {
                    *self = Self::Closing { elapsed_ms: next };
                    true
                }
            }
            _ => false,
        }
    }
}

/// BL3204: state of the contextual help pane within an app window.
#[derive(Clone, Debug)]
pub struct ContextualHelpPane {
    /// Current animation state.
    pub state: PaneState,
    /// The currently displayed section key (matched from focused element id).
    pub section_key: Option<&'static str>,
    /// Available help sections for this app.
    pub sections: &'static [HelpSection],
}

impl ContextualHelpPane {
    /// Create a new pane with the given sections. Starts closed.
    pub fn new(sections: &'static [HelpSection]) -> Self {
        Self {
            state: PaneState::Closed,
            section_key: None,
            sections,
        }
    }

    /// Toggle the pane open or closed. If opening, matches `focus_id` to find
    /// the relevant section. Returns true if the pane state changed.
    pub fn toggle(&mut self, focus_id: Option<&str>) -> bool {
        match self.state {
            PaneState::Closed | PaneState::Closing { .. } => {
                self.section_key = focus_id.and_then(|id| self.match_section(id));
                self.state = PaneState::Opening { elapsed_ms: 0 };
                true
            }
            PaneState::Open | PaneState::Opening { .. } => {
                self.state = PaneState::Closing { elapsed_ms: 0 };
                true
            }
        }
    }

    /// Update the displayed section based on the currently focused element id.
    /// Only takes effect when the pane is open or opening.
    pub fn update_focus(&mut self, focus_id: Option<&str>) {
        if self.state.is_visible() {
            self.section_key = focus_id.and_then(|id| self.match_section(id));
        }
    }

    /// Find the best-matching section key for a focused element id.
    /// Uses prefix matching: "search:field" matches section key "search".
    fn match_section(&self, focus_id: &str) -> Option<&'static str> {
        // Try exact match first, then prefix match.
        for section in self.sections {
            if focus_id == section.key {
                return Some(section.key);
            }
        }
        for section in self.sections {
            if focus_id.starts_with(section.key) {
                return Some(section.key);
            }
        }
        // Fall back to first section (general/app overview).
        self.sections.first().map(|s| s.key)
    }

    /// Get the currently active section, if any.
    pub fn active_section(&self) -> Option<&HelpSection> {
        self.section_key.and_then(|key| {
            self.sections.iter().find(|s| s.key == key)
        })
    }

    /// Draw the contextual help pane as a sidebar on the right edge of the window.
    /// `win_w` and `win_h` are the window dimensions in logical pixels.
    pub fn draw(
        &self,
        buf: &mut Renderer,
        theme: &Theme,
        win_w: u32,
        win_h: u32,
    ) {
        if !self.state.is_visible() {
            return;
        }

        let progress = self.state.progress();
        let slide_offset = ((1.0 - progress) * PANE_WIDTH as f32) as i32;
        let pane_x = win_w as i32 - PANE_WIDTH + slide_offset;
        let pane_y: i32 = 0;
        let pane_h = win_h as i32;

        // Sidebar background using material.sidebar token.
        let sidebar_bg = theme.token("sidebar").unwrap_or_else(|| {
            theme.token("surface").unwrap_or([35, 38, 45])
        });
        aa_round_rect(buf, pane_x as f32, pane_y as f32, PANE_WIDTH as f32, pane_h as f32, 0.0, sidebar_bg);

        // Left border separator.
        let border = theme.token("border").unwrap_or([41, 46, 54]);
        buf.fill_rect(pane_x, pane_y, 1, pane_h as u32, border);

        // Content area.
        let content_x = pane_x + PADDING;
        let content_w = PANE_WIDTH - 2 * PADDING;
        let mut content_y = pane_y + PADDING;

        if let Some(section) = self.active_section() {
            // Section title: headline role.
            let mut headline_font = FontCache::for_role(Role::Headline);
            let title_colour = theme.token("text_primary").unwrap_or(theme.fg);
            draw_text_top(buf, &mut headline_font, content_x, content_y, section.title, title_colour);
            content_y += headline_font.line_height().round() as i32 + 8;

            // Divider.
            buf.fill_rect(content_x, content_y, content_w as u32, 1, border);
            content_y += 8;

            // Content: body role, word-wrapped.
            let mut body_font = FontCache::for_role(Role::Body);
            let text_colour = theme.token("text_secondary").unwrap_or([160, 165, 175]);
            let line_h = body_font.line_height().round() as i32;

            for paragraph in section.content.split("\n\n") {
                let wrapped = wrap_text(&body_font, paragraph, content_w);
                for line in &wrapped {
                    if content_y + line_h > pane_h - PADDING {
                        break;
                    }
                    draw_text_top(buf, &mut body_font, content_x, content_y, line, text_colour);
                    content_y += line_h;
                }
                content_y += 8; // paragraph spacing
            }
        } else {
            // No section matched: show placeholder.
            let mut body_font = FontCache::for_role(Role::Body);
            let muted = theme.token("text_muted").unwrap_or([146, 156, 168]);
            draw_text_top(buf, &mut body_font, content_x, content_y, "No help available", muted);
        }
    }

    /// Check if a click hits the close area (top-right corner of the pane).
    /// Returns true if the click should close the pane.
    pub fn close_hit(&self, x: i32, y: i32, win_w: u32) -> bool {
        if !self.state.is_visible() {
            return false;
        }
        let progress = self.state.progress();
        let slide_offset = ((1.0 - progress) * PANE_WIDTH as f32) as i32;
        let pane_x = win_w as i32 - PANE_WIDTH + slide_offset;
        // Close button area: 32×32 top-right corner.
        let btn_size: i32 = 32;
        x >= pane_x + PANE_WIDTH - btn_size && x < pane_x + PANE_WIDTH
            && y >= 0 && y < btn_size
    }
}

/// Simple word-wrap: split text into lines that fit within `max_width` pixels.
/// Wrap `text` into lines that fit within `max_width` pixels using the given font.
/// Each line is a space-separated sequence of words; words longer than `max_width`
/// are kept as-is on their own line. Returns at least one (possibly empty) line.
pub fn wrap_text(font: &FontCache, text: &str, max_width: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        let test = if current.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", current, word)
        };
        if font.measure(&test).ceil() as i32 <= max_width {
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
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
mod bl3204_tests {
    use super::*;

    /// Sample sections for testing.
    static TEST_SECTIONS: &[HelpSection] = &[
        HelpSection {
            key: "general",
            title: "App Overview",
            content: "This is the main application window.\n\nUse the toolbar to access common features.",
        },
        HelpSection {
            key: "search",
            title: "Searching Files",
            content: "Type in the search field to filter files by name.\n\nResults update as you type.",
        },
        HelpSection {
            key: "settings",
            title: "Application Settings",
            content: "Configure preferences via the settings panel.\n\nChanges are saved automatically.",
        },
    ];

    #[test]
    fn bl3204_pane_width_is_320() {
        assert_eq!(PANE_WIDTH, 320, "BL3204: pane must be 320 px wide");
    }

    #[test]
    fn bl3204_slide_duration_is_fast_token() {
        assert_eq!(SLIDE_MS, 140, "BL3204: slide animation must use fast token (140 ms)");
    }

    #[test]
    fn bl3204_toggle_opens_from_closed() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        assert_eq!(pane.state, PaneState::Closed);
        assert!(pane.toggle(Some("search:field")));
        assert!(matches!(pane.state, PaneState::Opening { .. }));
        assert_eq!(pane.section_key, Some("search"));
    }

    #[test]
    fn bl3204_toggle_closes_from_open() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        pane.toggle(Some("search"));
        pane.state = PaneState::Open;
        assert!(pane.toggle(None));
        assert!(matches!(pane.state, PaneState::Closing { .. }));
    }

    #[test]
    fn bl3204_exact_section_match() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        pane.toggle(Some("search"));
        assert_eq!(pane.section_key, Some("search"));
        assert_eq!(pane.active_section().unwrap().title, "Searching Files");
    }

    #[test]
    fn bl3204_prefix_section_match() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        pane.toggle(Some("search:input:advanced"));
        assert_eq!(pane.section_key, Some("search"), "BL3204: prefix match must find 'search' section");
    }

    #[test]
    fn bl3204_fallback_to_first_section() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        pane.toggle(Some("unknown:element"));
        assert_eq!(pane.section_key, Some("general"), "BL3204: unmatched focus must fall back to first section");
    }

    #[test]
    fn bl3204_update_focus_changes_section_when_open() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        pane.toggle(Some("search"));
        pane.state = PaneState::Open;
        pane.update_focus(Some("settings:panel"));
        assert_eq!(pane.section_key, Some("settings"), "BL3204: focus update must change section when pane is open");
    }

    #[test]
    fn bl3204_update_focus_ignored_when_closed() {
        let mut pane = ContextualHelpPane::new(TEST_SECTIONS);
        pane.update_focus(Some("search"));
        assert_eq!(pane.section_key, None, "BL3204: focus update must be ignored when pane is closed");
    }

    #[test]
    fn bl3204_pane_state_progress_closed() {
        assert_eq!(PaneState::Closed.progress(), 0.0);
    }

    #[test]
    fn bl3204_pane_state_progress_open() {
        assert_eq!(PaneState::Open.progress(), 1.0);
    }

    #[test]
    fn bl3204_pane_state_progress_opening_midpoint() {
        let s = PaneState::Opening { elapsed_ms: 70 };
        let p = s.progress();
        assert!((p - 0.5).abs() < 0.01, "BL3204: midpoint progress should be ~0.5, got {}", p);
    }

    #[test]
    fn bl3204_pane_state_progress_closing_midpoint() {
        let s = PaneState::Closing { elapsed_ms: 70 };
        let p = s.progress();
        assert!((p - 0.5).abs() < 0.01, "BL3204: closing midpoint progress should be ~0.5, got {}", p);
    }

    #[test]
    fn bl3204_tick_opening_completes_at_140ms() {
        let mut s = PaneState::Opening { elapsed_ms: 0 };
        let still = s.tick(140);
        assert!(!still, "BL3204: opening must complete at 140 ms");
        assert_eq!(s, PaneState::Open);
    }

    #[test]
    fn bl3204_tick_closing_completes_at_140ms() {
        let mut s = PaneState::Closing { elapsed_ms: 0 };
        let still = s.tick(140);
        assert!(!still, "BL3204: closing must complete at 140 ms");
        assert_eq!(s, PaneState::Closed);
    }

    #[test]
    fn bl3204_tick_opening_in_progress() {
        let mut s = PaneState::Opening { elapsed_ms: 0 };
        let still = s.tick(50);
        assert!(still, "BL3204: opening must still be in progress at 50 ms");
        assert!(matches!(s, PaneState::Opening { elapsed_ms: 50 }));
    }

    #[test]
    fn bl3204_draw_renders_nonzero_pixels_when_open() {
        let pane = ContextualHelpPane {
            state: PaneState::Open,
            section_key: Some("search"),
            sections: TEST_SECTIONS,
        };
        let (w, h) = (960u32, 720u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        pane.draw(&mut buf, &theme, w, h);
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        // Count non-background pixels in the rightmost 320 px column.
        let pane_start_x = w as usize - PANE_WIDTH as usize;
        let drawn = buf.pixels().iter().enumerate()
            .filter(|&(i, &p)| {
                let x = i % w as usize;
                x >= pane_start_x && p != bg_packed
            })
            .count();
        assert!(drawn > 500, "BL3204: open pane must render significant content in sidebar region, got {} pixels", drawn);
    }

    #[test]
    fn bl3204_draw_nothing_when_closed() {
        let pane = ContextualHelpPane::new(TEST_SECTIONS);
        let (w, h) = (960u32, 720u32);
        let mut buf = Renderer::new(w, h);
        let theme = Theme::dark();
        let bg = theme.token("bg").unwrap_or([26, 29, 35]);
        buf.clear(bg);
        pane.draw(&mut buf, &theme, w, h);
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let all_bg = buf.pixels().iter().all(|&p| p == bg_packed);
        assert!(all_bg, "BL3204: closed pane must not render any pixels");
    }

    #[test]
    fn bl3204_close_hit_inside_button() {
        let pane = ContextualHelpPane {
            state: PaneState::Open,
            section_key: Some("general"),
            sections: TEST_SECTIONS,
        };
        // Top-right corner of the pane (within 32×32 close button area).
        let hit = pane.close_hit(960 - 16, 16, 960);
        assert!(hit, "BL3204: click in top-right corner must hit close button");
    }

    #[test]
    fn bl3204_close_hit_outside_pane() {
        let pane = ContextualHelpPane {
            state: PaneState::Open,
            section_key: Some("general"),
            sections: TEST_SECTIONS,
        };
        let hit = pane.close_hit(100, 100, 960);
        assert!(!hit, "BL3204: click outside pane must not hit close button");
    }

    #[test]
    fn bl3204_close_hit_when_closed() {
        let pane = ContextualHelpPane::new(TEST_SECTIONS);
        let hit = pane.close_hit(960 - 16, 16, 960);
        assert!(!hit, "BL3204: close hit must return false when pane is closed");
    }

    #[test]
    fn bl3204_wrap_text_fits_within_width() {
        let font = FontCache::for_role(Role::Body);
        let text = "This is a long sentence that should be wrapped into multiple lines when the width is limited";
        let lines = wrap_text(&font, text, 200);
        assert!(lines.len() > 1, "BL3204: long text must wrap into multiple lines");
        for line in &lines {
            let w = font.measure(line).ceil() as i32;
            assert!(w <= 200, "BL3204: wrapped line '{}' exceeds 200 px ({})", line, w);
        }
    }

    #[test]
    fn bl3204_key_f1_constant_is_59() {
        assert_eq!(sankasi_toolkit::focus::KEY_F1, 59, "BL3204: KEY_F1 must be evdev keycode 59");
    }
}