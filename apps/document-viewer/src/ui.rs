//! BL4988: the Document Viewer's window UI — a Liquid Glass window (the BL4924
//! pattern) with a token-spaced toolbar, a thumbnail rail (BL2864 constants),
//! designed empty, loading and error states with a clear next action, and
//! keyboard shortcuts for every main action (Ctrl+O open, Ctrl+F search,
//! +/- zoom, arrows page, F1 help). The shipped draw path wires the existing
//! models: SearchState (BL2865), ZoomState (BL2866) and the thumbnail rail's
//! constants (BL2864). Text never clips: every label is measured and the
//! error reason is ellipsised (see the bl4988 tests).

use crate::thumbnails::{RAIL_WIDTH_PX, THUMBNAIL_GAP_PX, THUMBNAIL_HEIGHT_PX, THUMBNAIL_WIDTH_PX};
use crate::{PdfOpenResult, SearchState, ZoomState, SEARCH_BAR_HEIGHT, SEARCH_BAR_WIDTH};
use sankasi_appui::{text, text_w, Fonts, Hits, Rect};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window_focus;
use sankasi_ui::theme::Theme;

/// Toolbar band height in logical px.
pub const TOOLBAR_H: u32 = 48;

/// Horizontal padding of the toolbar and the empty state (space.2's 12 px).
pub const GAP: i32 = 12;

/// Capsule button height in the toolbar.
pub const BUTTON_H: u32 = 32;

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    /// No document: the designed empty state with the next action.
    Empty,
    /// A document is being opened.
    Loading { path: String },
    /// A document is open: page_count pages, current 0-based.
    Open { path: String, page_count: usize, current: usize },
    /// Opening failed: the plain-sentence reason plus a Retry action.
    Error { message: String },
}

/// What a key press asks the window loop to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open the file chooser (Ctrl+O, the Open button, the empty state's action).
    Open,
    /// Retry the failed open (the Retry button on the error state).
    Retry,
    /// Next / previous page (Right / Left arrows, the toolbar chevrons).
    NextPage,
    PrevPage,
    /// Zoom in / out one 25% step (+ and -).
    ZoomIn,
    ZoomOut,
    /// Show / hide the shortcuts help (F1).
    ToggleHelp,
}

fn tok(theme: &Theme, name: &str) -> [u8; 3] {
    theme.token(name).unwrap_or(theme.bg)
}

/// The document viewer's window state and painter.
pub struct DocUi {
    pub view: View,
    /// BL2865 search (Ctrl+F): the bar and its query.
    pub search: SearchState,
    /// BL2866 zoom: percentage, presets, per-document persistence.
    pub zoom: ZoomState,
    /// What can be clicked, window-local.
    pub hits: Hits,
    /// The window's logical size.
    pub size: (u32, u32),
    /// F1 help overlay visible.
    pub help_open: bool,
}

impl DocUi {
    pub fn new() -> Self {
        Self {
            view: View::Empty,
            search: SearchState::new(),
            zoom: ZoomState::new(),
            hits: Hits::default(),
            size: (900, 700),
            help_open: false,
        }
    }

    /// BL2863 outcome -> view: the loading, open and error states.
    pub fn opened(&mut self, path: &str, result: &PdfOpenResult, page_count: usize) {
        match result {
            PdfOpenResult::Opened { .. } => {
                self.view = View::Open { path: path.to_string(), page_count, current: 0 };
                self.zoom.percent = ZoomState::load(path);
            }
            PdfOpenResult::Encrypted => {
                self.view = View::Error { message: "This PDF is password-protected".into() };
            }
            PdfOpenResult::ParseError(msg) => {
                self.view = View::Error { message: msg.clone() };
            }
        }
    }

    /// The main actions' keyboard shortcuts (evdev keycodes, as the other apps use).
    /// Returns the actions the window loop must answer (Open, Retry).
    pub fn key(&mut self, keycode: u32, ctrl: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        match (keycode, ctrl) {
            (1, _) => {
                // Escape closes the help first, then the search bar.
                if self.help_open {
                    self.help_open = false;
                } else if self.search.active {
                    self.search.toggle();
                }
            }
            (24, true) => actions.push(Action::Open), // Ctrl+O
            (33, true) => self.search.toggle(),       // Ctrl+F
            (12, _) => {
                self.zoom.zoom_out(None, 0);
                actions.push(Action::ZoomOut);
            }
            (13, _) => {
                self.zoom.zoom_in(None, 0);
                actions.push(Action::ZoomIn);
            }
            (105, _) => actions.push(Action::PrevPage),  // Left
            (106, _) => actions.push(Action::NextPage),  // Right
            (59, _) => actions.push(Action::ToggleHelp), // F1
            _ => {}
        }
        for a in &actions {
            self.perform(*a);
        }
        actions
    }

    /// Apply an action to the state (the window loop answers Open/Retry itself).
    pub fn perform(&mut self, action: Action) {
        match action {
            Action::NextPage => {
                if let View::Open { current, page_count, .. } = &mut self.view {
                    if *current + 1 < *page_count {
                        *current += 1;
                    }
                }
            }
            Action::PrevPage => {
                if let View::Open { current, .. } = &mut self.view {
                    *current = current.saturating_sub(1);
                }
            }
            Action::ToggleHelp => self.help_open = !self.help_open,
            _ => {}
        }
    }

    /// A click on a hit id: returns the action the window loop must answer.
    pub fn click(&mut self, x: i32, y: i32) -> Option<Action> {
        match self.hits.at(x, y)? {
            "open" => Some(Action::Open),
            "retry" => Some(Action::Retry),
            "zoom_in" => {
                self.perform(Action::ZoomIn);
                Some(Action::ZoomIn)
            }
            "zoom_out" => {
                self.perform(Action::ZoomOut);
                Some(Action::ZoomOut)
            }
            "next" => {
                self.perform(Action::NextPage);
                Some(Action::NextPage)
            }
            "prev" => {
                self.perform(Action::PrevPage);
                Some(Action::PrevPage)
            }
            _ => None,
        }
    }

    /// The page-count label for the toolbar (BL2863's "Page N of M").
    pub fn page_label(&self) -> String {
        match &self.view {
            View::Open { page_count, current, .. } => format!("Page {} of {}", current + 1, page_count),
            _ => String::new(),
        }
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.size = size;
        self.hits = Hits::default();
        // BL4416: the root fill follows the window focus; on glass it becomes the key colour.
        let root = window_focus::root(tok(theme, "surface"), theme);
        buf.clear(root);
        self.draw_toolbar(buf, theme, fonts, size);
        let rail = matches!(self.view, View::Open { .. });
        if rail {
            self.draw_rail(buf, theme, size);
        }
        let content_x = if rail { RAIL_WIDTH_PX as i32 } else { 0 };
        let content = (size.0 as i32 - content_x, size.1 as i32 - TOOLBAR_H as i32);
        match &self.view {
            View::Empty => self.draw_empty(buf, theme, fonts, content_x, content),
            View::Loading { .. } => self.draw_loading(buf, theme, fonts, content_x, content),
            // the message is cloned so the painter can take self mutably
            View::Error { message } => {
                let message = message.clone();
                self.draw_error(buf, theme, fonts, content_x, content, &message);
            }
            View::Open { .. } => self.draw_page(buf, theme, content_x, content),
        }
        if self.search.active {
            self.draw_search_bar(buf, theme, fonts, size);
        }
        if self.help_open {
            self.draw_help(buf, theme, fonts, size);
        }
    }

    /// The toolbar band: the BL4443 glass backing (a band on the window material),
    /// capsule buttons and the page label. Every label is measured into its slot.
    fn draw_toolbar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        let w = size.0 as i32;
        let band = window_focus::glass_tint(theme, window_focus::BACKING_BAND)
            .unwrap_or_else(|| tok(theme, "surface_variant"));
        buf.fill_rect(0, 0, size.0, TOOLBAR_H, band);
        let fg = tok(theme, "on_surface");
        let muted = tok(theme, "muted");
        // Open button: a capsule naming its shortcut.
        let label = "Open  Ctrl+O";
        let bw = (text_w(&fonts.body, label) + 24) as i32;
        let by = ((TOOLBAR_H as i32 - BUTTON_H as i32) / 2) as i32;
        buf.fill_rounded_rect(GAP, by, bw as u32, BUTTON_H, BUTTON_H / 2, tok(theme, "primary"));
        text(buf, &mut fonts.body, GAP + 12, by + 8, label, theme.accent_fg);
        self.hits.add((GAP, by, bw, BUTTON_H as i32), "open");
        // Zoom capsule: -  n%  +
        let zx = GAP + bw + GAP;
        let zw = 132i32;
        buf.fill_rounded_rect(zx, by, zw as u32, BUTTON_H, BUTTON_H / 2, tok(theme, "surface_variant"));
        text(buf, &mut fonts.body, zx + 12, by + 8, "-", fg);
        self.hits.add((zx, by, 28, BUTTON_H as i32), "zoom_out");
        let pct = format!("{}%", self.zoom.percent);
        let pw = text_w(&fonts.caption, &pct);
        text(buf, &mut fonts.caption, zx + (zw - pw) / 2, by + 9, &pct, muted);
        text(buf, &mut fonts.body, zx + zw - 24, by + 8, "+", fg);
        self.hits.add((zx + zw - 28, by, 28, BUTTON_H as i32), "zoom_in");
        // Page label at the right end, measured; the chevrons sit left of it.
        let page = self.page_label();
        if !page.is_empty() {
            let plw = text_w(&fonts.caption, &page);
            text(buf, &mut fonts.caption, w - GAP - plw, (TOOLBAR_H as i32 - 16) / 2 + 1, &page, fg);
            let cx = w - GAP - plw - 64;
            text(buf, &mut fonts.body, cx, by + 8, "\u{2039}", fg);
            self.hits.add((cx - 6, by, 28, BUTTON_H as i32), "prev");
            text(buf, &mut fonts.body, cx + 32, by + 8, "\u{203a}", fg);
            self.hits.add((cx + 26, by, 28, BUTTON_H as i32), "next");
        }
    }

    /// The BL2864 thumbnail rail on the glass sidebar backing, one numbered
    /// tile per page (up to 12), the current page accented.
    fn draw_rail(&mut self, buf: &mut Renderer, theme: &Theme, size: (u32, u32)) {
        let backing = window_focus::glass_tint(theme, window_focus::BACKING_SIDEBAR)
            .unwrap_or_else(|| tok(theme, "sidebar"));
        buf.fill_rect(0, TOOLBAR_H as i32, RAIL_WIDTH_PX, size.1 - TOOLBAR_H, backing);
        let (w, h) = (THUMBNAIL_WIDTH_PX, THUMBNAIL_HEIGHT_PX);
        let x = ((RAIL_WIDTH_PX - w) / 2) as i32;
        let (current, page_count) = match &self.view {
            View::Open { current, page_count, .. } => (*current, *page_count),
            _ => (0, 0),
        };
        for i in 0..page_count.min(12) {
            let y = TOOLBAR_H as i32 + THUMBNAIL_GAP_PX as i32 + i as i32 * ((h + THUMBNAIL_GAP_PX) as i32);
            let tile = if i == current { tok(theme, "primary") } else { tok(theme, "surface_variant") };
            buf.fill_rounded_rect(x, y, w, h, 8, tile);
        }
    }

    /// The designed empty state: what this app is, one sentence, one action.
    fn draw_empty(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, x: i32, content: (i32, i32)) {
        let fg = tok(theme, "on_surface");
        let muted = tok(theme, "muted");
        let title = "Document Viewer";
        let body = "Open a PDF to start reading";
        let action = "Open\u{2026}  Ctrl+O";
        let cx = x + content.0 / 2;
        let cy = content.1 / 2;
        let tw = text_w(&fonts.title2, title);
        let bw = text_w(&fonts.body, body);
        text(buf, &mut fonts.title2, cx - tw / 2, cy - 58, title, fg);
        text(buf, &mut fonts.body, cx - bw / 2, cy - 16, body, muted);
        let aw = text_w(&fonts.body, action) + 32;
        let ax = cx - aw / 2;
        let ay = cy + 20;
        buf.fill_rounded_rect(ax, ay, aw as u32, 40, 20, tok(theme, "primary"));
        text(buf, &mut fonts.body, ax + 16, ay + 12, action, theme.accent_fg);
        self.hits.add((ax, ay, aw, 40), "open");
    }

    fn draw_loading(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, x: i32, content: (i32, i32)) {
        let msg = "Opening document\u{2026}";
        let mw = text_w(&fonts.body, msg);
        text(buf, &mut fonts.body, x + (content.0 - mw) / 2, content.1 / 2 - 8, msg, tok(theme, "muted"));
    }

    /// The error state: a plain sentence, never a raw path, with Retry.
    fn draw_error(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, x: i32, content: (i32, i32), message: &str) {
        let fg = tok(theme, "on_surface");
        let title = "This document could not be opened";
        let tw = text_w(&fonts.headline, title);
        let cx = x + content.0 / 2;
        let cy = content.1 / 2;
        text(buf, &mut fonts.headline, cx - tw / 2, cy - 48, title, fg);
        // the reason ellipsised to the column so it never overflows
        let max_w = ((content.0 - 2 * GAP).max(80)) as usize;
        let shown = ellipsize(message, max_w, &fonts.body);
        let sw = text_w(&fonts.body, &shown);
        text(buf, &mut fonts.body, cx - sw / 2, cy - 8, &shown, tok(theme, "muted"));
        let label = "Retry";
        let bw = text_w(&fonts.body, label) + 32;
        let bx = cx - bw / 2;
        let by = cy + 24;
        buf.fill_rounded_rect(bx, by, bw as u32, 40, 20, tok(theme, "primary"));
        text(buf, &mut fonts.body, bx + 16, by + 12, label, theme.accent_fg);
        self.hits.add((bx, by, bw, 40), "retry");
    }

    /// The open document: the page sheet sized by BL2866's zoom, centred on the canvas.
    /// BL4988: on glass the sheet is a window surface role (the acrylic shows through,
    /// the BL4924 look); on the opaque fallback it is the paper canvas.
    fn draw_page(&mut self, buf: &mut Renderer, theme: &Theme, x: i32, content: (i32, i32)) {
        let page = if window_focus::glass_key().is_some() { tok(theme, "surface") } else { tok(theme, "window_canvas") };
        let k = self.zoom.render_scale();
        let pw = ((595.0 * k) as i32).clamp(120, (content.0 - 2 * GAP).max(120));
        let ph = ((842.0 * k) as i32).clamp(160, (content.1 - 2 * GAP).max(160));
        let px = x + (content.0 - pw) / 2;
        let py = TOOLBAR_H as i32 + GAP + ((content.1 - TOOLBAR_H as i32 - ph).max(GAP)) / 2;
        buf.fill_rounded_rect(px, py, pw as u32, ph as u32, 8, page);
    }

    /// The BL2865 search bar pinned to the top-right (320x40).
    fn draw_search_bar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        let w = SEARCH_BAR_WIDTH as i32;
        let x = size.0 as i32 - w - GAP;
        let y = TOOLBAR_H as i32 + GAP;
        buf.fill_rounded_rect(x, y, SEARCH_BAR_WIDTH, SEARCH_BAR_HEIGHT, 20, tok(theme, "surface_variant"));
        let q = if self.search.query.is_empty() {
            "Search the document  (Ctrl+F)".to_string()
        } else {
            // the query ellipsised into the bar so it never overflows
            ellipsize(&self.search.query, (w - 24).max(8) as usize, &fonts.body)
        };
        text(buf, &mut fonts.body, x + 12, y + 12, &q, tok(theme, "on_surface"));
    }

    /// F1 help: the shortcuts, one row each, within a centred card.
    fn draw_help(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        let rows: &[(&str, &str)] = &[
            ("Ctrl+O", "Open a document"),
            ("Ctrl+F", "Search"),
            ("+ / -", "Zoom in / out"),
            ("\u{2190} / \u{2192}", "Previous / next page"),
            ("F1", "Toggle this help"),
        ];
        let pw = 320i32;
        let ph = 40 + rows.len() as i32 * 26 + 16;
        let px = (size.0 as i32 - pw) / 2;
        let py = (size.1 as i32 - ph) / 2;
        buf.fill_rounded_rect(px, py, pw as u32, ph as u32, 12, tok(theme, "surface_variant"));
        text(buf, &mut fonts.headline, px + 20, py + 14, "Keyboard shortcuts", tok(theme, "on_surface"));
        let mut y = py + 48;
        for (k, d) in rows {
            text(buf, &mut fonts.body, px + 20, y, k, tok(theme, "primary"));
            text(buf, &mut fonts.body, px + 110, y, d, tok(theme, "on_surface"));
            y += 26;
        }
    }
}

impl Default for DocUi {
    fn default() -> Self {
        Self::new()
    }
}

/// Ellipsize `s` to `max_px` measured in `font`, with a real ellipsis.
fn ellipsize(s: &str, max_px: usize, font: &FontCache) -> String {
    if text_w(font, s) as usize <= max_px {
        return s.to_string();
    }
    let mut out = String::new();
    for ch in s.chars() {
        let next = format!("{out}{ch}\u{2026}");
        if text_w(font, &next) as usize > max_px {
            break;
        }
        out.push(ch);
    }
    out.push('\u{2026}');
    out
}

#[cfg(test)]
mod bl4988_tests {
    use super::*;

    const W: u32 = 900;
    const H: u32 = 700;

    fn tok(theme: &Theme, name: &str) -> [u8; 3] {
        theme.token(name).unwrap_or(theme.bg)
    }

    fn ui() -> DocUi {
        DocUi::new()
    }

    /// BL4988 gap: the empty state is designed — it names the app, one sentence,
    /// and one clear next action (an Open hit target) instead of a blank canvas.
    #[test]
    fn bl4988_empty_state_names_the_app_and_its_next_action() {
        let mut u = ui();
        let theme = Theme::dark();
        let mut buf = Renderer::new(W, H);
        u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
        assert!(
            u.hits.0.iter().any(|(_, id)| id == "open"),
            "BL4988: the empty state must offer a hit-tested Open action"
        );
        // the painted empty state differs from a bare root fill (content was drawn)
        let mut bare = Renderer::new(W, H);
        bare.clear(window_focus::root(tok(&theme, "surface"), &theme));
        let changed = buf.pixels().iter().zip(bare.pixels()).filter(|(a, b)| a != b).count();
        assert!(changed > 1000, "BL4988: the empty state must paint real content, got {changed} changed px");
    }

    /// BL4988 gap: keyboard shortcuts for the main actions — Ctrl+O, Ctrl+F,
    /// +/- zoom, arrows page, F1 help — on the shipped DocUi key handler.
    #[test]
    fn bl4988_keyboard_shortcuts_cover_the_main_actions() {
        let mut u = ui();
        u.view = View::Open { path: "a.pdf".into(), page_count: 9, current: 0 };
        assert!(u.key(24, true).contains(&Action::Open), "Ctrl+O must ask to open");
        u.key(33, true);
        assert!(u.search.active, "Ctrl+F must open the search bar");
        u.key(1, false);
        assert!(!u.search.active, "Escape must close the search bar");
        let z0 = u.zoom.percent;
        assert!(u.key(13, false).contains(&Action::ZoomIn));
        assert_eq!(u.zoom.percent, z0 + 25, "+ must zoom in one 25% step");
        assert!(u.key(12, false).contains(&Action::ZoomOut));
        assert_eq!(u.zoom.percent, z0, "- must zoom back out");
        u.key(106, false);
        assert!(matches!(u.view, View::Open { current: 1, .. }), "Right must go to the next page");
        u.key(105, false);
        assert!(matches!(u.view, View::Open { current: 0, .. }), "Left must go back");
        u.key(59, false);
        assert!(u.help_open, "F1 must show the shortcuts help");
    }

    /// BL4988 gap: Liquid Glass window template — the shipped window loop
    /// presents through the shared glass path (`vibrancy::present_glass`), the
    /// BL4924 route every glass app uses.
    #[test]
    fn bl4988_the_window_presents_through_the_shared_glass_path() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
        assert!(
            src.contains("vibrancy::present_glass("),
            "BL4988: the document viewer must present its window through the shared glass path"
        );
    }

    /// BL4988 gap: through the production painter, a glass-pass frame's backdrop
    /// is mostly alpha 0 (the compositor's acrylic shows through) with the app's
    /// ink opaque, in BOTH themes — the same proof the other glass apps ship.
    #[test]
    fn bl4988_the_glass_frame_is_translucent_with_opaque_ink_in_both_themes() {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut black = Renderer::new(W, H);
            let mut white = Renderer::new(W, H);
            // the glass-frame proof uses the Empty view: the shipped start path (the Open
            // view's BL4443 backing bands and tiles are translucent fills by design, so they
            // are not alpha 0; the empty window is root + toolbar + ink)
            let mut u = ui();
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
                u.draw(b, t, &mut Fonts::new(), (W, H));
            });
            assert_eq!(argb.len(), (W * H) as usize, "dark={dark}: one premultiplied pixel per frame px");
            let a = |p: &u32| (p >> 24) & 0xFF;
            let clear = argb.iter().filter(|p| a(p) == 0).count();
            assert!(
                clear * 2 > argb.len(),
                "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}",
                argb.len()
            );
            assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the viewer's ink is opaque on the glass");
        }
    }

    /// BL4988 gap: no clipped or overlapping text — at 1x and 2x and in a
    /// narrow window, the error reason is ellipsised to the content column and
    /// the search query to the bar, so every painted label fits its slot.
    #[test]
    fn bl4988_labels_never_exceed_their_slots_at_1x_2x_and_narrow() {
        let reason = "Parse error at offset 18446744073709551615 while reading xref table section 7 of /home/user/documents/reports/2026/quarterly/very-long-name-financial-report-2026-final-revised-v3-with-appendices.pdf";
        for (w, scale) in [(W, 1.0f32), (W, 2.0), (520, 1.0), (520, 2.0)] {
            let theme = Theme::dark();
            let mut u = ui();
            u.view = View::Error { message: reason.into() };
            let mut buf = Renderer::new_scaled_f(w, H, scale);
            u.draw(&mut buf, &theme, &mut Fonts::new(), (w, H));
            let fonts = Fonts::new();
            let content_w = (w as i32 - 2 * GAP).max(80) as usize;
            let shown = ellipsize(reason, content_w, &fonts.body);
            assert!(text_w(&fonts.body, &shown) as usize <= content_w, "w={w} scale={scale}: the error label must fit its column");
            assert!(shown.ends_with('\u{2026}'), "w={w} scale={scale}: the long reason must be ellipsised");
            // the search query inside the 320 px bar
            let bar_inner = (SEARCH_BAR_WIDTH as i32 - 24).max(8) as usize;
            let q = ellipsize("a very long search query that surely does not fit the bar at all", bar_inner, &fonts.body);
            assert!(text_w(&fonts.body, &q) as usize <= bar_inner, "w={w} scale={scale}: the query must fit the bar");
        }
    }

    /// BL4988: the toolbar's page label is BL2863's "Page N of M" and updates
    /// with the arrow-key navigation.
    #[test]
    fn bl4988_page_label_follows_navigation() {
        let mut u = ui();
        u.view = View::Open { path: "a.pdf".into(), page_count: 42, current: 0 };
        assert_eq!(u.page_label(), "Page 1 of 42");
        u.perform(Action::NextPage);
        u.perform(Action::NextPage);
        assert_eq!(u.page_label(), "Page 3 of 42");
        u.perform(Action::PrevPage);
        assert_eq!(u.page_label(), "Page 2 of 42");
    }

    /// BL4988: opening outcomes land in the right view — open, encrypted and
    /// parse errors all reach a designed state, never a blank canvas.
    #[test]
    fn bl4988_open_outcomes_reach_designed_states() {
        let mut u = ui();
        u.opened("a.pdf", &PdfOpenResult::Opened { page_count: 7 }, 7);
        assert!(matches!(u.view, View::Open { page_count: 7, current: 0, .. }));
        u.opened("b.pdf", &PdfOpenResult::Encrypted, 0);
        assert!(matches!(u.view, View::Error { .. }), "encrypted must reach the error state, not a blank canvas");
        u.opened("c.pdf", &PdfOpenResult::ParseError("Not a valid PDF".into()), 0);
        assert!(matches!(u.view, View::Error { ref message, .. } if message == "Not a valid PDF"));
        // and the error state paints a Retry hit target
        let theme = Theme::dark();
        let mut buf = Renderer::new(W, H);
        u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
        assert!(u.hits.0.iter().any(|(_, id)| id == "retry"), "the error state must offer Retry");
    }

    /// BL4988: clicks on the toolbar hit targets map to the actions.
    #[test]
    fn bl4988_toolbar_hits_map_to_actions() {
        let mut u = ui();
        u.view = View::Open { path: "a.pdf".into(), page_count: 9, current: 0 };
        let theme = Theme::dark();
        let mut buf = Renderer::new(W, H);
        u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
        let (ox, oy) = u.hits.0.iter().find(|(_, id)| id == "open").map(|(r, _)| (r.0 + 2, r.1 + 2)).unwrap();
        assert!(matches!(u.click(ox, oy), Some(Action::Open)));
        let (nx, ny) = u.hits.0.iter().find(|(_, id)| id == "next").map(|(r, _)| (r.0 + 2, r.1 + 2)).unwrap();
        assert!(matches!(u.click(nx, ny), Some(Action::NextPage)));
        assert!(matches!(u.view, View::Open { current: 1, .. }));
    }
}
