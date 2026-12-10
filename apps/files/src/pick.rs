//! `sankasi-files --pick --request '<json>' --result <path>`: Files as the file dialog of xdg-desktop-portal (apps/portal,
//! BL883; the interface is posted in docs/backlog.md as BL884). The window is the normal Files window (sidebar, toolbar,
//! views, search, path bar) with a bar at the bottom: a filter button, a name field when saving, Cancel and the accept
//! button. Exit 0 with the result file written is an answer; any other exit is Cancel.
//!
//! This module owns everything pick-specific so Files' own code stays as it is: one hook in `main` (`maybe_run`).
//! The decisions (`PickState::decide`), the filters and the result are plain code with tests; `run` is the window loop.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::model::{Entry, FileModel, FilterMode};
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use serde::Deserialize;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::path::{Path, PathBuf};

/// Height of the bar under the Files window.
pub const BAR_H: u32 = 52;

/// The window identity of the picker: its own app id, so the shell shows the dialog's title (not "Files", the name of the Files
/// app's .desktop entry) and a saved session never restarts a dialog as a Files window.
pub const PICKER_APP_ID: &str = "sankasi-files-picker";

/// The picker opens wide enough for Files' labeled sidebar (under `layout::COLLAPSE_BELOW` it shows icons only, which for a dialog
/// that names the places to go is a loss, not a gain).
pub const PICKER_SIZE: (u32, u32) = (1040, 640);

/// A person's name for the app that asked: its desktop entry's Name= (the requesting app id, with or without ".desktop" and a
/// "org.sankasi." prefix), else the id made readable ("sankasi-text" reads "Text"). Empty for no app id.
pub fn app_display_name(app_id: &str) -> String {
    let id = app_id.trim().trim_end_matches(".desktop");
    if id.is_empty() {
        return String::new();
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = ["/usr/share/applications".to_string(), format!("{home}/.local/share/applications")];
    let short = id.strip_prefix("org.sankasi.").unwrap_or(id).to_lowercase();
    for d in &dirs {
        for stem in [id.to_string(), short.clone(), format!("sankasi-{short}")] {
            if let Ok(text) = std::fs::read_to_string(format!("{d}/{stem}.desktop")) {
                if let Some(n) = text.lines().find_map(|l| l.strip_prefix("Name=")) {
                    if !n.trim().is_empty() {
                        return n.trim().to_string();
                    }
                }
            }
        }
    }
    readable_app_id(id)
}

/// "sankasi-text" -> "Text", "org.mozilla.firefox" -> "Firefox", "image-viewer" -> "Image Viewer".
fn readable_app_id(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let last = last.strip_prefix("sankasi-").unwrap_or(last);
    last.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// What the portal asks (the JSON of `--request`); every key may be missing.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Request {
    /// "open" | "open-folder" | "save" | "save-files"
    pub mode: String,
    pub app_id: String,
    pub parent_window: String,
    pub title: String,
    pub multiple: bool,
    pub directory: bool,
    pub modal: bool,
    pub accept_label: String,
    pub current_name: String,
    pub current_folder: String,
    pub current_file: String,
    /// (name, [(0 glob | 1 mime, pattern)])
    pub filters: Vec<(String, Vec<(u32, String)>)>,
    pub current_filter: Option<(String, Vec<(u32, String)>)>,
    pub files: Vec<String>,
    /// BL2501: what the app asked for, "read-write" (default) or "read-only" (the portal's `open_mode` hint)
    pub open_mode: String,
}

impl Request {
    pub fn parse(text: &str) -> Result<Request, String> {
        let mut r: Request = serde_json::from_str(text).map_err(|e| format!("bad request: {e}"))?;
        if r.mode.is_empty() {
            r.mode = "open".into();
        }
        if !matches!(r.mode.as_str(), "open" | "open-folder" | "save" | "save-files") {
            return Err(format!("unknown mode {:?}", r.mode));
        }
        Ok(r)
    }

    pub fn saving(&self) -> bool {
        self.mode == "save"
    }

    /// The accept button's label.
    pub fn accept_text(&self) -> String {
        if !self.accept_label.is_empty() {
            return self.accept_label.replace('_', "");
        }
        match self.mode.as_str() {
            "save" => "Save",
            "save-files" | "open-folder" => "Choose",
            _ => "Open",
        }
        .to_string()
    }

    /// BL4453 (design full re-review 5 Dec: the Text Editor's Open dialog read "Files — Sankasi OS", as if it were a second Files window): the
    /// title names the purpose and who asked, "Open File for Text Editor" (the top bar adds " — Sankasi OS"); the app's own title wins over
    /// the default for the mode (a wallpaper picker says "Choose a wallpaper for Settings").
    pub fn window_title(&self) -> String {
        let base = if !self.title.is_empty() {
            self.title.clone()
        } else {
            match self.mode.as_str() {
                "save" => "Save File".into(),
                "save-files" => "Choose a Folder".into(),
                "open-folder" => "Choose a Folder".into(),
                _ => "Open File".into(),
            }
        };
        let who = app_display_name(&self.app_id);
        if who.is_empty() {
            base
        } else {
            format!("{base} for {who}")
        }
    }

    /// Index of the filter that starts active.
    pub fn first_filter(&self) -> usize {
        match &self.current_filter {
            Some(cf) => self.filters.iter().position(|f| f == cf).unwrap_or(0),
            None => 0,
        }
    }
}

/// A glob with `*` and `?`, case-insensitive (the portal's patterns are file name globs).
pub fn glob_matches(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|i| go(rest, &n[i..])),
            Some(('?', rest)) => !n.is_empty() && go(rest, &n[1..]),
            Some((c, rest)) => n.first().is_some_and(|x| x == c) && go(rest, &n[1..]),
        }
    }
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    go(&p, &n)
}

/// A mime pattern: exact, or `type/*`.
pub fn mime_matches(pattern: &str, mime: &str) -> bool {
    let (p, m) = (pattern.to_lowercase(), mime.to_lowercase());
    match p.strip_suffix("/*") {
        Some(t) => m.split('/').next() == Some(t),
        None => p == m,
    }
}

/// Whether a file passes a filter (no patterns: everything).
pub fn filter_allows(filter: Option<&(String, Vec<(u32, String)>)>, name: &str, mime: &str) -> bool {
    let Some((_, pats)) = filter else { return true };
    pats.is_empty() || pats.iter().any(|(k, p)| if *k == 1 { mime_matches(p, mime) } else { glob_matches(p, name) })
}

/// `file://` URI of an absolute path (percent-encoded).
pub fn file_uri(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut s = String::from("file://");
    for &b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// What pressing accept (or Enter, or a double-click) comes to.
#[derive(Debug, PartialEq)]
pub enum Decision {
    /// the answer: these paths
    Accept(Vec<PathBuf>),
    /// go into this folder
    Navigate(PathBuf),
    /// not allowed: say why
    Reject(String),
    /// ask again before replacing a file
    Confirm(String),
}

pub struct PickState {
    pub req: Request,
    pub filter: usize,
    pub name: String,
    /// files marked with Ctrl+click or Ctrl+Space (multiple)
    pub marked: Vec<PathBuf>,
    pub confirm_replace: Option<PathBuf>,
    pub name_focus: bool,
    pub message: Option<String>,
    /// BL2501: the person grants read-only access to a save request (set by the grant control, the design team's spec pending); the footer says so
    pub read_only: bool,
    /// the app asked for read-only: the box starts checked and cannot be unchecked (the person cannot grant more than was asked)
    pub read_only_locked: bool,
    /// which footer control the keyboard is on (Tab order: Filter, Name, Read only, Cancel, Accept)
    pub bar_focus: Option<BarHit>,
    /// BL4446 (design B4): whether accept has something to accept now (`ready`); the accept button is the neutral disabled face until it does
    pub accept_ready: bool,
}

impl PickState {
    pub fn new(req: Request) -> PickState {
        let filter = req.first_filter();
        let name = req.current_name.clone();
        let name_focus = req.saving();
        let locked = matches!(req.mode.as_str(), "open" | "open-folder") && req.open_mode == "read-only";
        PickState { req, filter, name, marked: vec![], confirm_replace: None, name_focus, message: None, read_only: locked, read_only_locked: locked, bar_focus: None, accept_ready: true }
    }

    /// BL2501 (docs/design/portal-readonly-and-loupe.md): the "Read only" checkbox is in the open modes; a save is write by nature, so there it is hidden.
    pub fn read_only_control(&self) -> bool {
        matches!(self.req.mode.as_str(), "open" | "open-folder")
    }

    /// Space or a click on the box: grant read-only or not (a locked box does not move).
    pub fn toggle_read_only(&mut self) {
        if self.read_only_control() && !self.read_only_locked {
            self.read_only = !self.read_only;
        }
    }

    /// The footer controls the Tab key visits, in order; a disabled box is not visited.
    pub fn tab_order(&self) -> Vec<BarHit> {
        let mut v = vec![];
        if !self.req.filters.is_empty() {
            v.push(BarHit::Filter);
        }
        if self.req.saving() {
            v.push(BarHit::Name);
        }
        if self.read_only_control() && !self.read_only_locked {
            v.push(BarHit::ReadOnly);
        }
        v.push(BarHit::Cancel);
        v.push(BarHit::Accept);
        v
    }

    /// Tab / Shift+Tab along the footer; `name_focus` follows the name field.
    pub fn tab(&mut self, back: bool) {
        let order = self.tab_order();
        let at = self.bar_focus.and_then(|f| order.iter().position(|o| *o == f));
        let n = order.len();
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.bar_focus = Some(order[next]);
        self.name_focus = self.bar_focus == Some(BarHit::Name);
    }

    pub fn active_filter(&self) -> Option<&(String, Vec<(u32, String)>)> {
        self.req.filters.get(self.filter)
    }

    pub fn next_filter(&mut self) {
        if !self.req.filters.is_empty() {
            self.filter = (self.filter + 1) % self.req.filters.len();
        }
    }

    pub fn allows(&self, e: &Entry) -> bool {
        e.is_dir || filter_allows(self.active_filter(), &e.name, &e.mime)
    }

    /// Ctrl+click / Ctrl+Space: mark or unmark a file (multiple only).
    pub fn toggle_mark(&mut self, e: &Entry) {
        if !self.req.multiple || e.is_dir || !self.allows(e) {
            return;
        }
        if let Some(i) = self.marked.iter().position(|p| *p == e.path) {
            self.marked.remove(i);
        } else {
            self.marked.push(e.path.clone());
        }
    }

    /// The decision for the folder being shown and the selected entry.
    /// BL4446 (design apps review: "Open looks enabled despite no visible file selection"): whether accepting would give an answer or go
    /// somewhere: opening needs a selected (or marked) entry, saving a typed name or a folder to go into, choosing a folder nothing more.
    pub fn ready(&self, selected: Option<&Entry>) -> bool {
        match self.req.mode.as_str() {
            "save-files" => true,
            "open-folder" => selected.is_none_or(|e| e.is_dir),
            "save" => !self.name.trim().is_empty() || selected.is_some_and(|e| e.is_dir),
            _ => !self.marked.is_empty() || selected.is_some(),
        }
    }

    pub fn decide(&mut self, folder: &Path, selected: Option<&Entry>) -> Decision {
        match self.req.mode.as_str() {
            "save-files" => Decision::Accept(vec![folder.to_path_buf()]),
            "open-folder" => match selected {
                Some(e) if e.is_dir => Decision::Accept(vec![e.path.clone()]),
                Some(_) => Decision::Reject("Choose a folder".into()),
                None => Decision::Accept(vec![folder.to_path_buf()]),
            },
            "save" => {
                let name = self.name.trim();
                if name.is_empty() {
                    return match selected {
                        Some(e) if e.is_dir => Decision::Navigate(e.path.clone()),
                        _ => Decision::Reject("Type a name".into()),
                    };
                }
                if name.contains('/') || name == "." || name == ".." {
                    return Decision::Reject("That is not a file name".into());
                }
                let path = folder.join(name);
                if path.is_dir() {
                    return Decision::Navigate(path);
                }
                if path.exists() && self.confirm_replace.as_deref() != Some(path.as_path()) {
                    self.confirm_replace = Some(path);
                    return Decision::Confirm(format!("{name} exists: press again to replace it"));
                }
                Decision::Accept(vec![path])
            }
            _ => {
                let mut out: Vec<PathBuf> = self.marked.clone();
                match selected {
                    Some(e) if e.is_dir && out.is_empty() => {
                        if self.req.directory {
                            return Decision::Accept(vec![e.path.clone()]);
                        }
                        return Decision::Navigate(e.path.clone());
                    }
                    Some(e) if !e.is_dir => {
                        if !self.allows(e) {
                            return Decision::Reject(format!("{} is not allowed by the filter", e.name));
                        }
                        if !out.contains(&e.path) {
                            out.push(e.path.clone());
                        }
                    }
                    _ => {}
                }
                if out.is_empty() {
                    return Decision::Reject("Choose a file".into());
                }
                if !self.req.multiple {
                    out.truncate(1);
                    if let Some(sel) = selected.filter(|e| !e.is_dir) {
                        out = vec![sel.path.clone()];
                    }
                }
                Decision::Accept(out)
            }
        }
    }

    /// The JSON for `--result`.
    pub fn result_json(&self, paths: &[PathBuf]) -> String {
        let uris: Vec<String> = paths.iter().map(|p| file_uri(p)).collect();
        let mut v = serde_json::json!({ "uris": uris });
        if !self.req.filters.is_empty() {
            v["current_filter"] = serde_json::json!(self.filter);
        }
        if self.read_only_control() && self.read_only {
            v["read_only"] = serde_json::json!(true);
        }
        v.to_string()
    }
}

/// Where the bar's parts are, in window coordinates.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Bar {
    pub y: i32,
    pub filter: Option<(i32, u32)>,
    pub name: Option<(i32, u32)>,
    pub cancel: (i32, u32),
    pub accept: (i32, u32),
    /// BL2501: the 32 px-high hit target of the "Read only" checkbox and its label, and the slot of the badge after it
    pub read_only: Option<(i32, u32)>,
    pub badge: Option<(i32, u32)>,
}

pub const BTN_H: u32 = 32;

pub const RO_W: u32 = 96;
pub const BADGE_W: u32 = 76;
pub const BADGE_H: u32 = 24;

pub fn bar_layout(w: u32, h: u32, filters: bool, saving: bool) -> Bar {
    bar_layout_with(w, h, filters, saving, false)
}

/// `read_only`: the "Read only" checkbox is shown (BL2501): it sits left of Cancel (12 px), its badge slot between them.
pub fn bar_layout_with(w: u32, h: u32, filters: bool, saving: bool, read_only: bool) -> Bar {
    let y = h as i32 - BAR_H as i32;
    let mut x = 16i32;
    let accept_w = 112u32;
    let cancel_w = 92u32;
    let accept = (w as i32 - 16 - accept_w as i32, accept_w);
    let cancel = (accept.0 - 8 - cancel_w as i32, cancel_w);
    let filter = filters.then(|| {
        let fw = 200u32;
        let r = (x, fw);
        x += fw as i32 + 12;
        r
    });
    let badge = read_only.then(|| (cancel.0 - 12 - BADGE_W as i32, BADGE_W));
    let ro = badge.map(|b| (b.0 - 8 - RO_W as i32, RO_W));
    let name = saving.then(|| {
        let nw = (ro.map(|r| r.0).unwrap_or(cancel.0) - 12 - x).max(120) as u32;
        (x, nw)
    });
    Bar { y, filter, name, cancel, accept, read_only: ro, badge }
}

fn in_rect(r: (i32, u32), bar_y: i32, x: i32, y: i32) -> bool {
    x >= r.0 && x < r.0 + r.1 as i32 && y >= bar_y + (BAR_H as i32 - BTN_H as i32) / 2 && y < bar_y + (BAR_H as i32 + BTN_H as i32) / 2
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum BarHit {
    ReadOnly,
    Filter,
    Name,
    Cancel,
    Accept,
}

pub fn bar_hit(b: &Bar, x: i32, y: i32) -> Option<BarHit> {
    if in_rect(b.accept, b.y, x, y) {
        Some(BarHit::Accept)
    } else if in_rect(b.cancel, b.y, x, y) {
        Some(BarHit::Cancel)
    } else if b.read_only.is_some_and(|r| in_rect(r, b.y, x, y)) {
        Some(BarHit::ReadOnly)
    } else if b.filter.is_some_and(|r| in_rect(r, b.y, x, y)) {
        Some(BarHit::Filter)
    } else if b.name.is_some_and(|r| in_rect(r, b.y, x, y)) {
        Some(BarHit::Name)
    } else {
        None
    }
}

pub const BADGE_TEXT: &str = "Read only";
/// The accessible name of the checkbox (spec: `aria-label="Grant read-only access"`).
pub const CHECKBOX_NAME: &str = "Grant read-only access";

/// The badge pill (x, y, w, h): 24 px high in its slot.
pub fn read_only_badge(bar: &Bar, ty: i32) -> Option<(i32, i32, u32, u32)> {
    bar.badge.map(|b| (b.0, ty + (BTN_H as i32 - BADGE_H as i32) / 2, b.1, BADGE_H))
}

/// BL2501: what a screen reader gets from the footer's read-only control: the checkbox (named, checked as `selected`, disabled when the
/// app asked for read-only) and the badge, a polite status, only while it shows.
pub fn a11y_nodes(st: &PickState, bar: &Bar) -> Vec<sankasi_a11y::Node> {
    use sankasi_toolkit::{focus::Role, Rect};
    let ty = bar.y + (BAR_H as i32 - BTN_H as i32) / 2;
    let mut out = vec![];
    let node = |key: &str, role: Role, name: &str, r: (i32, i32, u32, u32), enabled: bool, focused: bool, selected: bool| sankasi_a11y::Node {
        key: key.into(), role, name: name.into(),
        bounds: Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 },
        enabled, focused, parent: None, selected, text: None, value: None,
    };
    if let Some((x, w)) = bar.read_only {
        out.push(node("read-only", Role::CheckBox, CHECKBOX_NAME, (x, ty, w, BTN_H), !st.read_only_locked, st.bar_focus == Some(BarHit::ReadOnly), st.read_only));
    }
    if st.read_only {
        if let Some(r) = read_only_badge(bar, ty) {
            out.push(node("read-only-badge", Role::Status, BADGE_TEXT, r, true, false, false));
        }
    }
    out
}

fn draw_bar(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache, st: &PickState, bar: &Bar, w: u32) {
    let panel = theme.token("panel").unwrap_or(theme.bg);
    let border = theme.token("border").unwrap_or(theme.bg);
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let muted = theme.token("mut").unwrap_or(theme.fg);
    buf.fill_rect(0, bar.y, w, BAR_H, panel);
    buf.fill_rect(0, bar.y, w, 1, border);
    let ty = bar.y + (BAR_H as i32 - BTN_H as i32) / 2;
    let base = sankasi_toolkit::text::baseline_for_row(font, ty, BTN_H);
    let draw_text = |buf: &mut Renderer, font: &mut FontCache, x: i32, t: &str, c: [u8; 3]| {
        sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, t, c);
    };
    if let (Some((fx, fw)), Some((name, _))) = (bar.filter, st.active_filter()) {
        buf.fill_rounded_rect(fx, ty, fw, BTN_H, 8, surface);
        draw_text(buf, font, fx + 12, name, theme.fg);
        draw_text(buf, font, fx + fw as i32 - 20, "▾", muted);
    }
    if let Some((nx, nw)) = bar.name {
        buf.fill_rounded_rect(nx, ty, nw, BTN_H, 8, surface);
        if st.name_focus {
            buf.fill_rect(nx + 8, ty + BTN_H as i32 - 3, nw - 16, 2, theme.accent);
        }
        let shown = if st.name.is_empty() { "Name" } else { st.name.as_str() };
        draw_text(buf, font, nx + 12, shown, if st.name.is_empty() { muted } else { theme.fg });
    }
    if let Some(msg) = st.message.as_deref() {
        let mx = bar.filter.map(|f| f.0 + f.1 as i32 + 12).unwrap_or(16).max(bar.name.map(|n| n.0).unwrap_or(0));
        if bar.name.is_none() {
            draw_text(buf, font, mx, msg, theme.token("error").unwrap_or(theme.fg));
        }
    } else if st.req.multiple && !st.marked.is_empty() {
        let mx = bar.filter.map(|f| f.0 + f.1 as i32 + 12).unwrap_or(16);
        draw_text(buf, font, mx, &format!("{} selected", st.marked.len()), muted);
    }
    if let Some((rx, _)) = bar.read_only {
        // BL2501 (docs/design/portal-readonly-and-loupe.md): a 16 px box in a 32 px target, 8 px to its 13 px label; disabled at 40 %
        let disabled = st.read_only_locked;
        sankasi_toolkit::controls::draw_checkbox(buf, theme, rx + 8, ty + 8, st.read_only, st.bar_focus == Some(BarHit::ReadOnly) && !disabled);
        draw_text(buf, font, rx + 32, "Read only", theme.fg);
        if disabled {
            sankasi_toolkit::anim::blend_rect(buf, rx, ty, RO_W, BTN_H, panel, 0.6);
        }
        if st.read_only {
            if let Some(r) = read_only_badge(bar, ty) {
                // the badge: popover material (tint over the footer), the 1 px inset stroke at the border token's 40 % and the
                // edge_definition line inside it (rev1 4.1: 0.10 dark / 0.14 light), 6 px radius, 12 px caption in the muted ink
                let dark = theme.dark;
                let tint = sankasi_ui::theme::tokens()["material"]["popover"]["tint_alpha"][if dark { "dark" } else { "light" }].as_f64().unwrap_or(0.68) as f32;
                let face = sankasi_toolkit::anim::mix(panel, theme.token("raised").unwrap_or(panel), tint);
                buf.fill_rounded_rect(r.0, r.1, r.2, r.3, 6, face);
                let ring = sankasi_toolkit::anim::mix(face, border, 0.40);
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 6.0, 1.0, ring);
                let a = sankasi_ui::theme::tokens()["material"]["popover"]["edge_definition"][if dark { "dark" } else { "light" }].as_f64().unwrap_or(0.10) as f32;
                let edge = sankasi_toolkit::anim::mix(face, theme.token("edge_definition").unwrap_or(theme.fg), a);
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, r.0 as f32 + 1.0, r.1 as f32 + 1.0, r.2 as f32 - 2.0, r.3 as f32 - 2.0, 5.0, 1.0, edge);
                let tw = font.measure(BADGE_TEXT) as i32;
                let by = sankasi_toolkit::text::baseline_for_row(font, r.1, r.3);
                sankasi_toolkit::text::draw_text_baseline(buf, font, r.0 + (r.2 as i32 - tw) / 2, by, BADGE_TEXT, muted);
            }
        }
    }
    let cancel_face = sankasi_toolkit::press::fill(buf,theme,(bar.cancel.0,ty,bar.cancel.1 as i32,BTN_H as i32),surface,false);
    buf.fill_rounded_rect(bar.cancel.0, ty, bar.cancel.1, BTN_H, 8, cancel_face);
    let cw = font.measure("Cancel") as i32;
    draw_text(buf, font, bar.cancel.0 + (bar.cancel.1 as i32 - cw) / 2, "Cancel", theme.fg);
    let label = if st.confirm_replace.is_some() { "Replace".to_string() } else { st.req.accept_text() };
    let aw = font.measure(&label) as i32;
    if !st.accept_ready {
        // BL4446 (design B4): nothing to accept yet: the neutral disabled face and label, no press
        sankasi_toolkit::controls::draw_disabled_face(buf, theme, bar.accept.0, ty, bar.accept.1 as i32, BTN_H as i32);
        draw_text(buf, font, bar.accept.0 + (bar.accept.1 as i32 - aw) / 2, &label, sankasi_toolkit::controls::disabled_label(theme));
        return;
    }
    let accept_face = sankasi_toolkit::press::fill(buf,theme,(bar.accept.0,ty,bar.accept.1 as i32,BTN_H as i32),theme.accent,true);
    buf.fill_rounded_rect(bar.accept.0, ty, bar.accept.1, BTN_H, 8, accept_face);
    draw_text(buf, font, bar.accept.0 + (bar.accept.1 as i32 - aw) / 2, &label, theme.accent_fg);
}

/// The type filter on Files' own list: entries that do not match are greyed out and cannot be selected or opened (macOS
/// open-dialog style, a6's `set_entry_filter`); folders always stay usable. Saving needs no filter on the list.
pub fn apply_filter(model: &mut FileModel, st: &PickState) {
    match st.active_filter().cloned() {
        Some(f) if !st.req.saving() && st.req.mode != "save-files" => {
            model.set_entry_filter(Some(Box::new(move |e: &Entry| filter_allows(Some(&f), &e.name, &e.mime))), FilterMode::Dim)
        }
        _ => model.set_entry_filter(None, FilterMode::Dim),
    }
}

/// Parse the command line: Some((request json, result path)) when this is a `--pick` run.
pub fn parse_args(args: &[String]) -> Option<(String, PathBuf)> {
    if !args.iter().any(|a| a == "--pick") {
        return None;
    }
    let val = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    Some((val("--request").unwrap_or_else(|| "{}".into()), PathBuf::from(val("--result").unwrap_or_default())))
}

/// The hook in `main`: Some(exit code) when this was a pick run.
pub fn maybe_run() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let (req_json, result) = parse_args(&args)?;
    let req = match Request::parse(&req_json) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("sankasi-files --pick: {e}");
            return Some(2);
        }
    };
    if result.as_os_str().is_empty() {
        eprintln!("sankasi-files --pick: --result is required");
        return Some(2);
    }
    Some(run(req, &result))
}

fn write_result(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

fn start_folder(req: &Request) -> (PathBuf, Option<String>) {
    let p = |s: &str| (!s.is_empty()).then(|| PathBuf::from(s));
    if let Some(f) = p(&req.current_file) {
        if let Some(parent) = f.parent().filter(|d| d.is_dir()) {
            return (parent.to_path_buf(), f.file_name().map(|n| n.to_string_lossy().to_string()));
        }
    }
    if let Some(d) = p(&req.current_folder).filter(|d| d.is_dir()) {
        return (d, None);
    }
    (std::env::var_os("HOME").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(|| PathBuf::from("/")), None)
}

/// A sheet's background roles remain translucent while glyphs, selection and
/// controls keep their own coverage. Paired paints recover premultiplied alpha.
fn sheet_theme(theme: &sankasi_ui::theme::Theme, backdrop: [u8;3]) -> sankasi_ui::theme::Theme {
    let mut result=theme.clone();
    let wash=|colour:[u8;3]| std::array::from_fn(|i| ((colour[i] as u32*204+backdrop[i] as u32*51+127)/255) as u8);
    result.bg=wash(theme.bg); result.panel=wash(theme.panel); result.side=wash(theme.side);
    for role in ["bg","window","panel","surface","raised","sidebar"] {
        if let Some(colour)=theme.token(role) {result.x.insert(role.into(),wash(colour));}
    }
    result
}

fn render_picker(buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache,
    icons: &mut sankasi_toolkit::icons::IconCache, st: &PickState, model: &FileModel,
    sidebar: &Sidebar, toolbar: &Toolbar, content: &ContentView, glass: bool) {
    let (w,h)=buf.size();
    let paint=|buf: &mut Renderer, theme: &sankasi_ui::theme::Theme, font: &mut FontCache,
        icons: &mut sankasi_toolkit::icons::IconCache| {
        let mut frame=Renderer::new_scaled_f(w,h.saturating_sub(BAR_H),buf.scale_f());
        crate::draw_frame(&mut frame,theme,font,icons,model,sidebar,toolbar,content);
        buf.pixels_mut()[..frame.pixels().len()].copy_from_slice(frame.pixels());
        let bar=bar_layout_with(w,h,!st.req.filters.is_empty(),st.req.saving(),st.read_only_control());
        draw_bar(buf,theme,font,st,&bar,w);
    };
    if !glass {paint(buf,theme,font,icons);return;}
    let now=std::time::Instant::now();
    content.with_draw_time(now, || {
        paint(buf,&sheet_theme(theme,[0;3]),font,icons);
        let mut white=Renderer::new_scaled_f(w,h,buf.scale_f());
        paint(&mut white,&sheet_theme(theme,[255;3]),font,icons);
        let mut pixels=sankasi_toolkit::vibrancy::premultiplied_from_black_white(buf.pixels(),white.pixels());
        // A contrast-adaptive control can choose different ink on the two
        // backdrops; that is not an alpha blend. Preserve its normal paint.
        let nonlinear: Vec<_>=buf.pixels().iter().zip(white.pixels()).zip(&pixels).map(|((&b,&w),&p)| {
            (0..3).any(|channel| {
                let shift=channel*8;let black=(b>>shift)&255;let white=(w>>shift)&255;
                white<black || black>(p>>24)+1
            })
        }).collect();
        if nonlinear.iter().any(|value|*value) {
            let mut normal=Renderer::new_scaled_f(w,h,buf.scale_f());
            paint(&mut normal,theme,font,icons);
            for (index,nonlinear) in nonlinear.iter().enumerate() {
                if *nonlinear {pixels[index]=0xff00_0000|normal.pixels()[index];}
            }
        }
        buf.pixels_mut().copy_from_slice(&pixels);
    });
}

/// The window. Returns the exit code.
pub fn run(req: Request, result: &Path) -> i32 {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    let mut st = PickState::new(req);
    let (win_w, win_h) = PICKER_SIZE;
    let Ok(mut window) = Window::new(WindowConfig { title: st.req.window_title(), width: win_w, height: win_h, app_id: PICKER_APP_ID.into() }) else {
        eprintln!("sankasi-files --pick: no Wayland window");
        return 2;
    };
    // BL4453: navigation shares the compositor's title row, as in the Files window (without this the dialog kept a blank 28 px strip under
    // its title bar and a second 48 px toolbar row below it)
    if window.titlebar_supported() && window.set_unified_titlebar(crate::layout::buttons_inset()) {
        crate::layout::set_unified(true);
        crate::layout::set_titlebar_buttons(window.titlebar_buttons());
    }
    if !st.req.parent_window.is_empty() {
        window.set_parent(&st.req.parent_window);
        window.set_modal(st.req.modal);
    }
    let mut renderer = Renderer::new_scaled_f(win_w, win_h, window.scale_f());
    let mut font = FontCache::new(13.0);
    #[allow(unused_assignments)] // BL4845 warnings sweep
    let mut theme = sankasi_ui::theme::current_theme();
    let mut model = FileModel::new();
    let mut sidebar = Sidebar::new();
    sidebar.start_drive_watch();
    let mut toolbar = Toolbar::new();
    let mut content = ContentView::new();
    // BL1725: this picker's own view config, per requesting app and purpose
    let mut view_tracker = crate::view_config::open(&crate::view_config::picker_context(&st.req.app_id, &st.req.mode), crate::view_config::Store::new(), &mut model, &mut content);
    apply_filter(&mut model, &st);
    let (folder, select) = start_folder(&st.req);
    let fs = folder.to_string_lossy().to_string();
    model.navigate_to(&fs);
    sidebar.sync_to_path(&fs);
    if let Some(name) = select {
        if let Some(i) = model.entries().iter().position(|e| e.name == name) {
            model.select_index(i);
        }
        if st.req.saving() && st.name.is_empty() {
            st.name = name;
        }
    }
    let mut pointer = (0i32, 0i32);
    let mut last_click: Option<(std::time::Instant, (i32, i32))> = None;
    let mut ctrl_down = false;
    let mut answer: Option<Vec<PathBuf>> = None;
    let mut redraw = true;
    // BL2501: the footer's read-only checkbox and badge for assistive technology (the same provider and publisher as the Files window)
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-files");
    let mut a11y_pub = sankasi_a11y::Publisher::new();

    'outer: while !window.is_closed() {
        view_tracker.sync(&model, &content);
        let mut drive_fds: Vec<_> = sidebar.drive_fd().into_iter().collect();
        drive_fds.push(a11y.wake_fd());
        let events = window.wait_events_or_fds(&drive_fds, -1);
        redraw |= sidebar.poll_drive_watch();
        for req in a11y.take_requests() {
            match req {
                sankasi_a11y::provider::Request::Activate(key) if key == "read-only" => {
                    st.bar_focus = Some(BarHit::ReadOnly);
                    st.toggle_read_only();
                    redraw = true;
                }
                sankasi_a11y::provider::Request::Focus(key) if key == "read-only" && !st.read_only_locked => {
                    st.bar_focus = Some(BarHit::ReadOnly);
                    st.name_focus = false;
                    redraw = true;
                }
                _ => {}
            }
        }
        for ev in &events {
            redraw |= renderer.press.event(ev);
            let (w, h) = renderer.size();
            let bar = bar_layout_with(w, h, !st.req.filters.is_empty(), st.req.saving(), st.read_only_control());
            let editing = toolbar.search_active || model.path_edit.is_some() || model.context_menu.is_some() || model.active_dialog.is_some() || model.inline_rename.is_some();
            let mut accept_now = false;
            match ev {
                WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => {
                    redraw = true;
                    if let WindowEvent::Resized { width, height } = ev {
                        renderer.rescale_f(*width, *height, window.scale_f());
                    }
                }
                WindowEvent::Closed => break 'outer,
                WindowEvent::Key { keycode, pressed, modifiers, .. } => {
                    if *keycode == 29 || *keycode == 97 {
                        ctrl_down = *pressed;
                    }
                    if !*pressed {
                        continue;
                    }
                    redraw = true;
                    st.message = None;
                    match *keycode {
                        1 if !editing => break 'outer,
                        28 | 96 if !editing && st.bar_focus == Some(BarHit::Cancel) => break 'outer,
                        28 | 96 if !editing && st.bar_focus == Some(BarHit::ReadOnly) => st.toggle_read_only(),
                        28 | 96 if !editing => accept_now = true,
                        15 if !editing => st.tab(modifiers.shift),
                        57 if !editing && st.bar_focus == Some(BarHit::ReadOnly) => st.toggle_read_only(),
                        14 if st.name_focus && !editing => {
                            st.name.pop();
                            st.confirm_replace = None;
                        }
                        57 if modifiers.ctrl && !editing && !st.name_focus => {
                            if let Some(e) = model.selected_entry().cloned() {
                                st.toggle_mark(&e);
                            }
                        }
                        _ if st.name_focus && !editing => {}
                        k => crate::handle_key(&mut model, &mut content, &mut toolbar, k, modifiers.alt, modifiers.ctrl, modifiers.shift),
                    }
                }
                WindowEvent::TextInput { text } => {
                    redraw = true;
                    if st.name_focus && !editing {
                        st.name.extend(text.chars().filter(|c| !c.is_control() && *c != '/'));
                        st.confirm_replace = None;
                    } else if toolbar.search_active && !text.is_empty() {
                        let mut q = model.search_query_text().to_string();
                        q.push_str(text);
                        model.set_search(&q);
                    } else if !text.is_empty() {
                        crate::handle_text(&mut model, text);
                    }
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    let frame_h = h as i32 - BAR_H as i32;
                    if pointer.1 < frame_h {
                        let sbw = crate::layout::sidebar_w() as i32;
                        let (cx, cy) = (pointer.0 - sbw, pointer.1 - crate::content_top(&model));
                        if content.hover(cx, cy, crate::content_w(&model, w as i32), model.entries().len()) {
                            redraw = true;
                        }
                    }
                }
                WindowEvent::PointerButton { button, pressed } if *pressed && *button == 0x110 => {
                    redraw = true;
                    st.message = None;
                    let frame_h = h as i32 - BAR_H as i32;
                    if pointer.1 >= frame_h {
                        match bar_hit(&bar, pointer.0, pointer.1) {
                            Some(BarHit::Accept) => accept_now = st.accept_ready,
                            Some(BarHit::Cancel) => break 'outer,
                            Some(BarHit::Filter) => {
                                st.next_filter();
                                apply_filter(&mut model, &st);
                            }
                            Some(BarHit::Name) => st.name_focus = true,
                            Some(BarHit::ReadOnly) => {
                                st.bar_focus = Some(BarHit::ReadOnly);
                                st.name_focus = false;
                                st.toggle_read_only();
                            }
                            None => {}
                        }
                    } else {
                        if st.req.saving() {
                            st.name_focus = false;
                        }
                        let now = std::time::Instant::now();
                        let double = last_click.map(|(t, p)| p == pointer && now.duration_since(t).as_millis() < 500).unwrap_or(false);
                        last_click = if double { None } else { Some((now, pointer)) };
                        // (never the double-click of Files itself: that would start the file in its app)
                        crate::dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content, pointer.0, pointer.1, (w, h - BAR_H), false);
                        if let Some(e) = model.selected_entry().cloned() {
                            if ctrl_down {
                                st.toggle_mark(&e);
                            } else if st.req.saving() && !e.is_dir {
                                st.name = e.name.clone();
                                st.confirm_replace = None;
                            }
                            if double {
                                if e.is_dir {
                                    model.open_selected();
                                } else {
                                    accept_now = true;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            if accept_now {
                let folder = PathBuf::from(model.current_path_str());
                let sel = model.selected_entry().cloned().filter(|e| model.entry_passes(e));
                match st.decide(&folder, sel.as_ref()) {
                    Decision::Accept(paths) => {
                        answer = Some(paths);
                        break 'outer;
                    }
                    Decision::Navigate(p) => {
                        model.navigate_to(&p.to_string_lossy());
                    }
                    Decision::Reject(m) | Decision::Confirm(m) => st.message = Some(m),
                }
                redraw = true;
            }
        }
        if window.is_closed() {
            break;
        }
        if redraw {
            redraw = false;
            theme = sankasi_ui::theme::current_theme();
            font.set_size(sankasi_toolkit::BODY_SIZE * theme.text_scale);
            content.sync_columns(model.current_path_str(), model.showing_hidden(), model.selected_name().as_deref());
            let (w, h) = renderer.size();
            let mut icons = sankasi_toolkit::icons::IconCache::new();
            let glass = window.has_parent() && !theme.reduce_transparency;
            if renderer.scale_f() != window.scale_f() { renderer.rescale_f(w, h, window.scale_f()); }
            st.accept_ready = st.ready(model.selected_entry().filter(|e| model.entry_passes(e)));
            render_picker(&mut renderer, &theme, &mut font, &mut icons, &st, &model, &sidebar, &toolbar, &content, glass);
            if glass { window.present_argb(renderer.pixels()); } else { window.present(renderer.pixels()); }
            let bar = bar_layout_with(w, h, !st.req.filters.is_empty(), st.req.saving(), st.read_only_control());
            let tree = sankasi_a11y::Tree { app_id: PICKER_APP_ID.into(), window_title: st.req.window_title(), nodes: a11y_nodes(&st, &bar), meta: Default::default() };
            a11y.publish(&tree);
            a11y_pub.publish(&tree);
        }
    }
    match answer {
        Some(paths) => match write_result(result, &st.result_json(&paths)) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("sankasi-files --pick: cannot write the result: {e}");
                2
            }
        },
        None => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn entry(dir: &Path, name: &str, is_dir: bool, mime: &str) -> Entry {
        Entry { name: name.into(), path: dir.join(name), is_dir, size: 0, modified: std::time::SystemTime::now(), mime: mime.into() }
    }

    fn req(mode: &str) -> Request {
        Request::parse(&format!(r#"{{"mode":"{mode}"}}"#)).unwrap()
    }

    #[test]
    fn requests_parse_with_defaults_and_reject_a_bad_mode() {
        let r = Request::parse(r#"{"mode":"save","title":"Save as","current_name":"a.txt","filters":[["Images",[[0,"*.png"],[1,"image/jpeg"]]]],"modal":true}"#).unwrap();
        assert!(r.saving() && r.modal);
        assert_eq!((r.title.as_str(), r.current_name.as_str()), ("Save as", "a.txt"));
        assert_eq!(r.filters[0].1, vec![(0, "*.png".to_string()), (1, "image/jpeg".to_string())]);
        assert_eq!(Request::parse("{}").unwrap().mode, "open");
        assert!(Request::parse(r#"{"mode":"launch"}"#).is_err());
        assert!(Request::parse("nope").is_err());
        assert_eq!(r.accept_text(), "Save");
        assert_eq!(Request::parse(r#"{"accept_label":"_Attach"}"#).unwrap().accept_text(), "Attach");
        assert_eq!(Request::parse(r#"{"title":"Upload","app_id":"org.mozilla.firefox"}"#).unwrap().window_title(), "Upload for Firefox");
    }

    /// BL4453: the dialog's title names the purpose and the asker (not "Files"), it has an identity of its own, and it opens wide enough for
    /// the labeled sidebar.
    #[test]
    fn bl4453_the_open_dialog_is_titled_for_its_purpose_and_asker_and_opens_with_a_labeled_sidebar() {
        let open = Request::parse(r#"{"mode":"open","app_id":"sankasi-text"}"#).unwrap();
        let title = open.window_title();
        assert!(title.starts_with("Open File for "), "{title}");
        assert!(!title.contains("Files -") && !title.starts_with("Files"), "not the Files window's name: {title}");
        assert_eq!(Request::parse(r#"{"mode":"save","app_id":"sankasi-text"}"#).unwrap().window_title().split(" for ").next(), Some("Save File"));
        assert_eq!(Request::parse(r#"{"mode":"open-folder"}"#).unwrap().window_title(), "Choose a Folder", "no asker, no 'for'");
        assert_eq!(readable_app_id("sankasi-text"), "Text");
        assert_eq!(readable_app_id("sankasi-image-viewer"), "Image Viewer");
        assert_eq!(readable_app_id("org.mozilla.firefox"), "Firefox");
        assert_eq!(app_display_name(""), "");
        assert_ne!(PICKER_APP_ID, "sankasi-files", "the shell must not name the dialog after the Files app");
        assert!(PICKER_SIZE.0 >= crate::layout::COLLAPSE_BELOW, "{} px wide: the sidebar would collapse to icons under {}", PICKER_SIZE.0, crate::layout::COLLAPSE_BELOW);
    }

    #[test]
    fn filters_match_globs_and_mimes() {
        assert!(glob_matches("*.png", "Photo.PNG"));
        assert!(glob_matches("*.tar.gz", "a.tar.gz"));
        assert!(glob_matches("img_??.jpg", "img_01.jpg"));
        assert!(!glob_matches("*.png", "a.png.txt"));
        assert!(mime_matches("image/*", "image/webp"));
        assert!(mime_matches("text/plain", "text/plain"));
        assert!(!mime_matches("image/*", "text/plain"));
        let f = ("Images".to_string(), vec![(0u32, "*.png".to_string()), (1u32, "image/jpeg".to_string())]);
        assert!(filter_allows(Some(&f), "a.png", "image/png"));
        assert!(filter_allows(Some(&f), "b.bin", "image/jpeg"));
        assert!(!filter_allows(Some(&f), "c.txt", "text/plain"));
        assert!(filter_allows(None, "anything", ""));
    }

    #[test]
    fn uris_are_percent_encoded_file_uris() {
        assert_eq!(file_uri(Path::new("/home/a/My File #1.txt")), "file:///home/a/My%20File%20%231.txt");
        assert_eq!(file_uri(Path::new("/tmp/x")), "file:///tmp/x");
    }

    #[test]
    fn open_accepts_a_file_that_passes_the_filter_and_navigates_into_folders() {
        let d = tempfile::tempdir().unwrap();
        let mut r = req("open");
        r.filters = vec![("Images".into(), vec![(0, "*.png".into())])];
        let mut st = PickState::new(r);
        let png = entry(d.path(), "a.png", false, "image/png");
        let txt = entry(d.path(), "b.txt", false, "text/plain");
        let dir = entry(d.path(), "sub", true, "inode/directory");
        assert_eq!(st.decide(d.path(), Some(&png)), Decision::Accept(vec![png.path.clone()]));
        assert!(matches!(st.decide(d.path(), Some(&txt)), Decision::Reject(_)), "the filter holds");
        assert_eq!(st.decide(d.path(), Some(&dir)), Decision::Navigate(dir.path.clone()));
        assert!(matches!(st.decide(d.path(), None), Decision::Reject(_)));
        st.next_filter();
        assert_eq!(st.filter, 0, "one filter wraps to itself");
    }

    #[test]
    fn multiple_takes_the_marked_files_and_single_takes_one() {
        let d = tempfile::tempdir().unwrap();
        let a = entry(d.path(), "a.txt", false, "text/plain");
        let b = entry(d.path(), "b.txt", false, "text/plain");
        let mut r = req("open");
        r.multiple = true;
        let mut st = PickState::new(r);
        st.toggle_mark(&a);
        assert_eq!(st.decide(d.path(), Some(&b)), Decision::Accept(vec![a.path.clone(), b.path.clone()]));
        st.toggle_mark(&a);
        assert_eq!(st.marked.len(), 0, "a second Ctrl+click unmarks");
        let mut single = PickState::new(req("open"));
        single.toggle_mark(&a);
        assert!(single.marked.is_empty(), "no marks unless multiple");
    }

    #[test]
    fn open_folder_takes_the_selected_folder_or_the_one_shown() {
        let d = tempfile::tempdir().unwrap();
        let mut st = PickState::new(req("open-folder"));
        let dir = entry(d.path(), "sub", true, "inode/directory");
        let file = entry(d.path(), "f", false, "text/plain");
        assert_eq!(st.decide(d.path(), Some(&dir)), Decision::Accept(vec![dir.path.clone()]));
        assert_eq!(st.decide(d.path(), None), Decision::Accept(vec![d.path().to_path_buf()]));
        assert!(matches!(st.decide(d.path(), Some(&file)), Decision::Reject(_)));
    }

    #[test]
    fn save_needs_a_name_and_asks_before_replacing() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("old.txt"), "x").unwrap();
        let mut st = PickState::new(req("save"));
        assert!(matches!(st.decide(d.path(), None), Decision::Reject(_)), "no name");
        st.name = "new.txt".into();
        assert_eq!(st.decide(d.path(), None), Decision::Accept(vec![d.path().join("new.txt")]));
        st.name = "old.txt".into();
        assert!(matches!(st.decide(d.path(), None), Decision::Confirm(_)), "an existing file asks first");
        assert_eq!(st.decide(d.path(), None), Decision::Accept(vec![d.path().join("old.txt")]), "the second press replaces");
        st.name = "../escape".into();
        assert!(matches!(st.decide(d.path(), None), Decision::Reject(_)));
        std::fs::create_dir(d.path().join("sub")).unwrap();
        st.name = "sub".into();
        assert_eq!(st.decide(d.path(), None), Decision::Navigate(d.path().join("sub")), "a folder name goes into it");
    }

    #[test]
    fn save_files_chooses_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let mut st = PickState::new(req("save-files"));
        assert_eq!(st.decide(d.path(), None), Decision::Accept(vec![d.path().to_path_buf()]));
    }

    #[test]
    fn the_result_json_has_uris_and_the_filter() {
        let mut r = req("open");
        r.filters = vec![("A".into(), vec![]), ("B".into(), vec![])];
        let mut st = PickState::new(r);
        st.next_filter();
        let v: serde_json::Value = serde_json::from_str(&st.result_json(&[PathBuf::from("/tmp/a b.txt")])).unwrap();
        assert_eq!(v["uris"][0], "file:///tmp/a%20b.txt");
        assert_eq!(v["current_filter"], 1);
        let plain: serde_json::Value = serde_json::from_str(&PickState::new(req("open")).result_json(&[PathBuf::from("/x")])).unwrap();
        assert!(plain.get("current_filter").is_none());
    }

    #[test]
    fn the_bar_layout_hits_its_buttons() {
        let b = bar_layout(880, 600, true, true);
        let cy = b.y + BAR_H as i32 / 2;
        assert_eq!(bar_hit(&b, b.accept.0 + 10, cy), Some(BarHit::Accept));
        assert_eq!(bar_hit(&b, b.cancel.0 + 10, cy), Some(BarHit::Cancel));
        assert_eq!(bar_hit(&b, b.filter.unwrap().0 + 10, cy), Some(BarHit::Filter));
        assert_eq!(bar_hit(&b, b.name.unwrap().0 + 10, cy), Some(BarHit::Name));
        assert_eq!(bar_hit(&b, 5, b.y - 5), None, "above the bar is the Files window");
        let n = bar_layout(880, 600, false, false);
        assert!(n.filter.is_none() && n.name.is_none());
    }

    #[test]
    fn the_filter_greys_out_what_does_not_match_in_the_list() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.png"), "x").unwrap();
        std::fs::write(d.path().join("b.txt"), "x").unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        let mut r = req("open");
        r.filters = vec![("Images".into(), vec![(0, "*.png".into())])];
        let st = PickState::new(r);
        let mut m = FileModel::new();
        m.navigate_to(&d.path().to_string_lossy());
        apply_filter(&mut m, &st);
        let dim = m.dimmed_paths();
        assert!(dim.contains(&d.path().join("b.txt")), "the text file is greyed out");
        assert!(!dim.contains(&d.path().join("a.png")) && !dim.contains(&d.path().join("sub")), "a match and a folder stay usable");
        // saving shows everything
        let mut save = req("save");
        save.filters = vec![("Images".into(), vec![(0, "*.png".into())])];
        apply_filter(&mut m, &PickState::new(save));
        assert!(m.dimmed_paths().is_empty());
    }

    #[test]
    fn the_command_line_is_recognised() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_args(&a(&["sankasi-files"])), None);
        assert_eq!(parse_args(&a(&["sankasi-files", "--pick", "--request", "{}", "--result", "/tmp/r.json"])), Some(("{}".into(), PathBuf::from("/tmp/r.json"))));
    }

    #[test]
    fn the_start_folder_follows_the_request() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("doc.txt");
        std::fs::write(&f, "x").unwrap();
        let mut r = req("open");
        r.current_file = f.to_string_lossy().to_string();
        assert_eq!(start_folder(&r), (d.path().to_path_buf(), Some("doc.txt".to_string())));
        r.current_file.clear();
        r.current_folder = d.path().to_string_lossy().to_string();
        assert_eq!(start_folder(&r), (d.path().to_path_buf(), None));
    }

    #[test]
    fn bl2501_the_read_only_checkbox_badge_tab_order_and_answer() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut font = FontCache::new(13.0);
        let (w, h) = (880u32, 600u32);
        let state = |mode: &str, extra: &str| PickState::new(Request::parse(&format!(r#"{{"mode":"{mode}"{extra}}}"#)).unwrap());
        let paint = |font: &mut FontCache, st: &PickState| {
            let bar = bar_layout_with(w, h, !st.req.filters.is_empty(), st.req.saving(), st.read_only_control());
            let mut buf = Renderer::new(w, h);
            buf.clear(theme.bg);
            draw_bar(&mut buf, &theme, font, st, &bar, w);
            (buf, bar)
        };
        let diff = |a: &Renderer, b: &Renderer, r: (i32, i32, u32, u32)| {
            (r.1..r.1 + r.3 as i32).flat_map(|y| (r.0..r.0 + r.2 as i32).map(move |x| (x, y))).filter(|&(x, y)| a.pixels()[(y as u32 * w + x as u32) as usize] != b.pixels()[(y as u32 * w + x as u32) as usize]).count()
        };
        let px = |b: &Renderer, x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * w + x as u32) as usize]);
        // geometry: the box target is 32 px high, 12 px left of the badge slot, which is 12 px left of Cancel
        let mut st = state("open", "");
        let (unchecked, bar) = paint(&mut font, &st);
        let ty = bar.y + (BAR_H as i32 - BTN_H as i32) / 2;
        let (rx, rw) = bar.read_only.unwrap();
        assert_eq!(bar.badge.unwrap().0 + BADGE_W as i32 + 12, bar.cancel.0);
        assert!(rx + rw as i32 + 8 <= bar.badge.unwrap().0, "the label is clear of the badge slot");
        assert_eq!(bar_hit(&bar, rx + 4, ty + 4), Some(BarHit::ReadOnly), "the whole 32 px target hits");
        // default unchecked and enabled: no badge; checking shows it at once
        let badge = read_only_badge(&bar, ty).unwrap();
        assert_eq!(badge.3, 24, "the badge is 24 px high");
        st.toggle_read_only();
        let (checked, _) = paint(&mut font, &st);
        assert!(diff(&unchecked, &checked, badge) > 100, "the badge appears with the tick");
        // the badge edge: the top row is the 1 px stroke, the row below it the edge_definition line, then the face
        let mx = badge.0 + badge.2 as i32 / 2 - 20;
        assert_ne!(px(&checked, mx, badge.1), px(&unchecked, mx, badge.1), "the top row is the stroke");
        assert_ne!(px(&checked, mx, badge.1 + 1), px(&unchecked, mx, badge.1 + 1), "the inset edge_definition line");
        assert_eq!(px(&checked, mx, badge.1 + 2), px(&checked, mx, badge.1 + 3), "then the flat face");
        st.toggle_read_only();
        assert_eq!(diff(&unchecked, &paint(&mut font, &st).0, badge), 0, "it disappears instantly on uncheck");
        // an app that asked for read-only: checked from the start, badge always, and the box does not move
        let mut locked = state("open", r#","open_mode":"read-only""#);
        assert!(locked.read_only && locked.read_only_locked);
        locked.toggle_read_only();
        assert!(locked.read_only, "disabled: cannot grant more than was asked");
        assert!(!locked.tab_order().contains(&BarHit::ReadOnly), "a disabled box is not visited");
        let (lb, _) = paint(&mut font, &locked);
        assert!(diff(&unchecked, &lb, badge) > 100);
        // save modes: no box, no badge, no answer key
        for mode in ["save", "save-files"] {
            let s = state(mode, r#","open_mode":"read-only""#);
            assert!(!s.read_only_control() && !s.read_only);
            let (b, bar) = paint(&mut font, &s);
            assert!(bar.read_only.is_none() && bar.badge.is_none());
            let _ = b;
            assert!(!s.result_json(&[PathBuf::from("/tmp/a.txt")]).contains("read_only"));
        }
        // tab order: Filter, Name, Read only, Cancel, Accept (a save has no box; an open has no name)
        let open = state("open", r#","filters":[["Text",[[0,"*.txt"]]]]"#);
        assert_eq!(open.tab_order(), vec![BarHit::Filter, BarHit::ReadOnly, BarHit::Cancel, BarHit::Accept]);
        let mut tabbing = state("open", "");
        let mut seen = vec![];
        for _ in 0..4 {
            tabbing.tab(false);
            seen.push(tabbing.bar_focus.unwrap());
        }
        assert_eq!(seen, vec![BarHit::ReadOnly, BarHit::Cancel, BarHit::Accept, BarHit::ReadOnly], "wraps around");
        tabbing.tab(true);
        assert_eq!(tabbing.bar_focus, Some(BarHit::Accept));
        // the answer carries the grant
        assert!(st.result_json(&[PathBuf::from("/tmp/a.txt")]).contains(r#""read_only""#) == st.read_only);
        st.toggle_read_only();
        assert!(st.result_json(&[PathBuf::from("/tmp/a.txt")]).contains(r#""read_only":true"#));
        // accessibility: the checkbox is named "Grant read-only access", the badge is a polite status named "Read only"
        let (_, bar) = paint(&mut font, &st);
        let nodes = a11y_nodes(&st, &bar);
        assert_eq!((nodes[0].role, nodes[0].name.as_str(), nodes[0].enabled, nodes[0].selected), (sankasi_toolkit::focus::Role::CheckBox, "Grant read-only access", true, true));
        assert_eq!((nodes[1].role, nodes[1].name.as_str()), (sankasi_toolkit::focus::Role::Status, "Read only"));
        let (_, bar2) = paint(&mut font, &locked);
        assert!(!a11y_nodes(&locked, &bar2)[0].enabled, "aria-disabled when the app asked for read-only");
        st.toggle_read_only();
        assert_eq!(a11y_nodes(&st, &bar).len(), 1, "no badge node while unchecked");
    }
}

#[cfg(test)]
mod bl4446_tests {
    use super::*;

    /// BL4446 (design apps review, "Text Editor, open dialog": Open looked enabled with nothing selected): accept is ready only when it has
    /// something to accept, and until then the accept button is the neutral disabled face (no accent).
    #[test]
    fn bl4446_open_is_disabled_until_a_file_is_selected() {
        let st = |mode: &str| PickState::new(Request::parse(&format!(r#"{{"mode":"{mode}"}}"#)).unwrap());
        let d = tempfile::tempdir().unwrap();
        let file = super::tests::entry(d.path(), "a.txt", false, "text/plain");
        let open = st("open");
        assert!(!open.ready(None), "open with nothing selected");
        assert!(open.ready(Some(&file)));
        assert!(st("open-folder").ready(None), "choosing the current folder");
        assert!(!st("save").ready(None), "saving with no name");
        let theme = sankasi_ui::theme::Theme::dark();
        let mut font = FontCache::new(13.0);
        let (w, h) = (880u32, 600u32);
        let mut s = open;
        s.accept_ready = false;
        let bar = bar_layout_with(w, h, false, false, s.read_only_control());
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        draw_bar(&mut buf, &theme, &mut font, &s, &bar, w);
        let ty = bar.y + (BAR_H as i32 - BTN_H as i32) / 2;
        let px = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[((ty + 3) as u32 * w + (bar.accept.0 + 4) as u32) as usize]);
        // BL5028: BL4883 keeps the disabled face at least 30 RGB units from the idle raised
        // face of its theme, so it is controls::disabled_face_colour(theme), not the raw
        // standard::disabled_face the older oracle read.
        assert_eq!(px, sankasi_toolkit::controls::disabled_face_colour(&theme), "the disabled accept button is the neutral face, not the accent");
    }
}
