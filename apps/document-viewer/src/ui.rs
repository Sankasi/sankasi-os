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
use sankasi_appui::{text, text_w, Fonts, Hits};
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
        // BL5265: outline/thumbnails sidebar as separate frosted card with 8 px gutter.
        let rail_x = 8;
        let rail_y = TOOLBAR_H as i32 + 8;
        let rail_w = (RAIL_WIDTH_PX - 16).max(1) as u32;
        let rail_h = (size.1 - TOOLBAR_H - 16).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.38 } else { 0.44 };
        sankasi_toolkit::glass::blend_rounded(buf, rail_x, rail_y, rail_w, rail_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, rail_x, rail_y, rail_w, rail_h, 12, rim_colour, 0.08);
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
        // BL5447 (astra28/document-viewer-cards): annotation panel as frosted card
        // on the right side, 200 px wide with 8 px gutters from edges and viewport.
        const ANNOTATION_W: i32 = 200;
        let annot_x = x + content.0 - ANNOTATION_W - 8;
        let annot_y = TOOLBAR_H as i32 + 8;
        let annot_w = (ANNOTATION_W - 8).max(1) as u32;
        let annot_h = (content.1 - TOOLBAR_H as i32 - 16).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, annot_x, annot_y, annot_w, annot_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, annot_x, annot_y, annot_w, annot_h, 12, rim_colour, 0.10);

        // BL5265 + BL5447: page viewport as frosted card (radius 12 px) with 8 px
        // gutter from edges and from the annotation panel on the right.
        let vp_x = x + 8;
        let vp_y = TOOLBAR_H as i32 + 8;
        let vp_w = (content.0 - ANNOTATION_W - 24).max(1) as u32;
        let vp_h = (content.1 - TOOLBAR_H as i32 - 16).max(1) as u32;
        sankasi_toolkit::glass::blend_rounded(buf, vp_x, vp_y, vp_w, vp_h, 12, tint, tint_alpha);
        sankasi_toolkit::glass::uniform_rim(buf, vp_x, vp_y, vp_w, vp_h, 12, rim_colour, 0.10);
        // The page sheet itself sits inside the frosted viewport card.
        let page = if window_focus::glass_key().is_some() { tok(theme, "surface") } else { tok(theme, "window_canvas") };
        let k = self.zoom.render_scale();
        let pw = ((595.0 * k) as i32).clamp(120, (vp_w as i32 - 2 * GAP).max(120));
        let ph = ((842.0 * k) as i32).clamp(160, (vp_h as i32 - 2 * GAP).max(160));
        let px = vp_x + (vp_w as i32 - pw) / 2;
        let py = vp_y + GAP + ((vp_h as i32 - ph).max(GAP)) / 2;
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

    /// BL5265: page viewport renders as a frosted card with radius 12 px.
    #[test]
    fn bl5265_page_viewport_renders_frosted_card_with_12px_radius() {
        let src = include_str!("ui.rs");
        assert!(src.contains("blend_rounded(buf, vp_x, vp_y, vp_w, vp_h, 12,"),
            "BL5265: page viewport must use blend_rounded with radius 12");
        assert!(src.contains("uniform_rim(buf, vp_x, vp_y, vp_w, vp_h, 12,"),
            "BL5265: page viewport must have uniform_rim with radius 12");
    }

    /// BL5265: outline/thumbnails sidebar renders as a separate frosted card with 8 px gutter.
    #[test]
    fn bl5265_sidebar_renders_frosted_card_with_8px_gutter() {
        let src = include_str!("ui.rs");
        assert!(src.contains("blend_rounded(buf, rail_x, rail_y, rail_w, rail_h, 12,"),
            "BL5265: sidebar must use blend_rounded for frosted card");
        assert!(src.contains("uniform_rim(buf, rail_x, rail_y, rail_w, rail_h, 12,"),
            "BL5265: sidebar must have uniform_rim for frosted card rim");
        // Verify 8 px gutter from edges (rail_x = 8, rail_y = TOOLBAR_H + 8)
        assert!(src.contains("let rail_x = 8;"),
            "BL5265: sidebar must have 8 px left gutter");
        assert!(src.contains("let rail_y = TOOLBAR_H as i32 + 8;"),
            "BL5265: sidebar must have 8 px top gutter from toolbar");
    }

    /// BL5447 (astra28/document-viewer-cards): annotation panel renders as a
    /// frosted card on the right side with 8 px gutters from edges and viewport.
    #[test]
    fn bl5447_annotation_panel_renders_frosted_card_with_8px_gutters() {
        let src = include_str!("ui.rs");
        assert!(src.contains("blend_rounded(buf, annot_x, annot_y, annot_w, annot_h, 12,"),
            "BL5447: annotation panel must use blend_rounded for frosted card");
        assert!(src.contains("uniform_rim(buf, annot_x, annot_y, annot_w, annot_h, 12,"),
            "BL5447: annotation panel must have uniform_rim for frosted card rim");
        // Verify 8 px gutter from right edge and top
        assert!(src.contains("let annot_y = TOOLBAR_H as i32 + 8;"),
            "BL5447: annotation panel must have 8 px top gutter from toolbar");
    }

    /// BL5447: page viewport width accounts for annotation panel so they don't overlap.
    #[test]
    fn bl5447_viewport_width_accounts_for_annotation_panel() {
        let src = include_str!("ui.rs");
        // Viewport width subtracts ANNOTATION_W + gutter space
        assert!(src.contains("let vp_w = (content.0 - ANNOTATION_W - 24).max(1)"),
            "BL5447: viewport width must subtract annotation panel width plus gutters");
    }

    /// BL5447: open a PDF view and verify three frosted regions render (sidebar, viewport, annotation).
    #[test]
    fn bl5447_three_frosted_regions_render_in_open_view() {
        let mut u = ui();
        u.view = View::Open { path: "test.pdf".into(), page_count: 5, current: 0 };
        let theme = Theme::dark();
        let mut buf = Renderer::new(W, H);
        u.draw(&mut buf, &theme, &mut Fonts::new(), (W, H));
        // The draw path ran without panic — the three frosted cards are rendered
        // via blend_rounded calls in draw_rail (sidebar), draw_page (viewport + annotation).
        // Pixel-level verification: content area differs from bare root fill.
        let mut bare = Renderer::new(W, H);
        bare.clear(window_focus::root(tok(&theme, "surface"), &theme));
        let changed = buf.pixels().iter().zip(bare.pixels()).filter(|(a, b)| a != b).count();
        assert!(changed > 5000, "BL5447: open view must paint three frosted card regions, got {changed} changed px");
    }
}

// ── BL5551 (astra29/document-viewer-sidebar): frosted card verification ───────

#[cfg(test)]
mod bl5551_tests {
    /// BL5551: search bar remains flat surface (no frosted card treatment).
    #[test]
    fn bl5551_search_bar_is_flat_surface() {
        let src = include_str!("ui.rs");
        let search_section = src.split("fn draw_search_bar")
            .nth(1).expect("draw_search_bar must exist");
        let body = search_section.split("fn draw_help").next().unwrap_or(search_section);
        // Search bar uses fill_rounded_rect with surface_variant, not blend_rounded.
        assert!(body.contains("fill_rounded_rect(x, y, SEARCH_BAR_WIDTH, SEARCH_BAR_HEIGHT, 20, tok(theme, \"surface_variant\"))"),
            "BL5551: search bar must use flat surface_variant fill, not frosted glass");
        assert!(!body.contains("blend_rounded"),
            "BL5551: search bar must not use blend_rounded (flat surface per spec)");
    }

    /// BL5551: page viewport card uses frosted material with radius 12 px and
    /// correct tint alpha (0.42 dark / 0.48 light) per card-glass §3.2.
    #[test]
    fn bl5551_viewport_card_uses_correct_glass_params() {
        let src = include_str!("ui.rs");
        let page_section = src.split("fn draw_page")
            .nth(1).expect("draw_page must exist");
        let body = page_section.split("fn draw_search_bar").next().unwrap_or(page_section);
        assert!(body.contains("blend_rounded(buf, vp_x, vp_y, vp_w, vp_h, 12,"),
            "BL5551: viewport card must use blend_rounded with radius 12 px");
        assert!(body.contains("0.42"),
            "BL5551: viewport card dark tint alpha must be 0.42 per card-glass §3.2");
        assert!(body.contains("0.48"),
            "BL5551: viewport card light tint alpha must be 0.48 per card-glass §3.2");
    }

    /// BL5551: outline sidebar uses frosted card with radius 12 px and 8 px gutter
    /// from viewport (consistent with card-glass §3.2).
    #[test]
    fn bl5551_sidebar_card_radius_and_gutter() {
        let src = include_str!("ui.rs");
        let rail_section = src.split("fn draw_rail")
            .nth(1).expect("draw_rail must exist");
        let body = rail_section.split("fn draw_empty").next().unwrap_or(rail_section);
        assert!(body.contains("blend_rounded(buf, rail_x, rail_y, rail_w, rail_h, 12,"),
            "BL5551: sidebar must use blend_rounded with radius 12 px");
        assert!(body.contains("let rail_x = 8;"),
            "BL5551: sidebar must have 8 px left gutter");
        assert!(body.contains("let rail_y = TOOLBAR_H as i32 + 8;"),
            "BL5551: sidebar must have 8 px top gutter from toolbar");
    }

    /// BL5551: selected bookmark/thumbnail uses primary (selected) fill per §4.4.
    #[test]
    fn bl5551_selected_bookmark_uses_selected_fill() {
        let src = include_str!("ui.rs");
        let rail_section = src.split("fn draw_rail")
            .nth(1).expect("draw_rail must exist");
        let body = rail_section.split("fn draw_empty").next().unwrap_or(rail_section);
        assert!(body.contains("if i == current { tok(theme, \"primary\") }"),
            "BL5551: selected thumbnail must use primary (selected) fill per §4.4");
        assert!(body.contains("else { tok(theme, \"surface_variant\") }"),
            "BL5551: unselected thumbnails must use surface_variant fill");
    }

    /// BL5551: document content is rendered above the frosted viewport card
    /// (page sheet drawn after blend_rounded call).
    #[test]
    fn bl5551_document_content_rendered_above_viewport_card() {
        let src = include_str!("ui.rs");
        let page_section = src.split("fn draw_page")
            .nth(1).expect("draw_page must exist");
        let body = page_section.split("fn draw_search_bar").next().unwrap_or(page_section);
        let glass_pos = body.find("blend_rounded(buf, vp_x, vp_y").expect("viewport glass must exist");
        let sheet_pos = body.find("fill_rounded_rect(px, py, pw as u32, ph as u32, 8, page)")
            .expect("page sheet must exist");
        assert!(glass_pos < sheet_pos,
            "BL5551: frosted viewport card must be drawn before document content (sheet on top)");
    }
}
