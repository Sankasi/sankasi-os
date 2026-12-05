//! Shared test window for batch 2: draw the real frame, press real keys, click real controls.
use crate::controls::{self, Act};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::Path;

pub const W: u32 = 1200;
pub const H: u32 = 760;

pub struct Win {
    pub model: FileModel,
    pub sidebar: Sidebar,
    pub toolbar: Toolbar,
    pub content: ContentView,
    buf: Renderer,
    theme: Theme,
    font: FontCache,
    icons: IconCache,
}

impl Win {
    pub fn new(dir: &Path) -> Win {
        let mut model = FileModel::new();
        model.navigate_to(dir.to_str().unwrap());
        let mut w = Win { model, sidebar: Sidebar::new(), toolbar: Toolbar::new(), content: ContentView::new(), buf: Renderer::new(W, H), theme: Theme::dark(), font: FontCache::new(13.0), icons: IconCache::new() };
        w.draw();
        w
    }
    pub fn draw(&mut self) {
        // as the window loop does before each frame
        self.content.sync_trash(self.model.in_trash(), self.model.entries().len());
        crate::draw_frame(&mut self.buf, &self.theme, &mut self.font, &mut self.icons, &self.model, &self.sidebar, &self.toolbar, &self.content);
    }
    /// BL1622: the system text scale (1.0 is 100%): the font, the row height and the theme follow it.
    pub fn text_scale(&mut self, scale: f32) {
        self.theme.text_scale = scale;
        self.font.set_size(sankasi_toolkit::BODY_SIZE * scale);
        crate::view::set_text_scale(scale);
    }
    pub fn pixels(&self) -> &[u32] {
        self.buf.pixels()
    }
    pub fn registered(&mut self, act: &Act) -> bool {
        self.draw();
        controls::centre_of(act).is_some()
    }
    pub fn click(&mut self, act: &Act) -> bool {
        self.draw();
        let Some((x, y)) = controls::centre_of(act) else { return false };
        crate::dispatch_click(&mut self.model, &mut self.sidebar, &mut self.toolbar, &mut self.content, x, y, (W, H), false);
        self.draw();
        true
    }
    pub fn key(&mut self, key: u32, alt: bool, ctrl: bool, shift: bool) {
        crate::handle_key(&mut self.model, &mut self.content, &mut self.toolbar, key, alt, ctrl, shift);
        self.draw();
    }
    pub fn select(&mut self, name: &str) {
        let i = self.model.entries().iter().position(|e| e.name == name).unwrap_or_else(|| panic!("no entry {name}"));
        self.model.select_index(i);
    }
    pub fn dialog_lines(&self) -> Vec<String> {
        match &self.model.active_dialog {
            Some(crate::dialogs::ActiveDialog::Info(d)) => d.lines.clone(),
            _ => panic!("an Info dialog was expected, got {:?}", self.model.active_dialog.as_ref().map(|_| "another dialog")),
        }
    }
}

/// Ctrl+Alt+<key>.
pub const CTRL_ALT_I: u32 = 23;
pub const CTRL_ALT_C: u32 = 46;
pub const CTRL_ALT_U: u32 = 22;
pub const CTRL_ALT_L: u32 = 38;
pub const KEY_M: u32 = 50;
