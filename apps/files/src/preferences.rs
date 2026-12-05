//! BL2632 (docs/design/files-ql-trash-props-archive.md section 2.3 and 2.4): the Files Preferences sheet, a 480 x 400 modal with radius xl,
//! elevation e4 and an opaque surface. Title "Files Preferences", then four sections with an overline header each: Trash (the
//! "Automatically empty Trash" dropdown, 200 px, with its caption), Views (default view radio, hidden files switch), Thumbnails (size
//! slider 200 px, remote files switch) and Privacy (Clear search history, a link to the indexing settings), and a Close button at the foot.
//! Each section's controls share one 28 px row so the four fit the fixed height.

use crate::controls::{self, Act};
use crate::files_prefs::{self, Prefs, ThumbSize};
use crate::trash_service::{self, Retention};
use sankasi_toolkit::controls::{aa_round_rect, aa_round_rect_a};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

pub const W: i32 = 480;
pub const H: i32 = 400;
pub const RADIUS: f32 = 20.0;
pub const PAD: i32 = 20;
pub const ROW_H: i32 = 28;
pub const DROPDOWN_W: i32 = 200;
pub const SLIDER_W: i32 = 200;
/// The default views the radio offers, as `view::ViewMode` in this order.
pub const VIEWS: [&str; 3] = ["List", "Grid", "Details"];

pub fn retention_label(r: Retention) -> &'static str {
    match r {
        Retention::Never => "Never",
        Retention::Days(7) => "After 7 days",
        Retention::Days(30) => "After 30 days",
        Retention::Days(_) => "After 30 days",
        Retention::OnLogout => "On logout",
    }
}

/// The sheet's state: what each control shows.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub retention: Retention,
    pub dropdown_open: bool,
    /// the row the keyboard is on while the dropdown is open
    pub dropdown_row: usize,
    pub prefs: Prefs,
    /// "Clear search history" was pressed
    pub cleared: bool,
}

impl Sheet {
    pub fn open() -> Sheet {
        let retention = trash_service::load();
        let dropdown_row = Retention::FILES_STEPS.iter().position(|r| *r == retention).unwrap_or(0);
        Sheet { retention, dropdown_open: false, dropdown_row, prefs: files_prefs::load(), cleared: false }
    }

    pub fn toggle_dropdown(&mut self) {
        self.dropdown_open = !self.dropdown_open;
    }

    /// Choose option `i` of the auto-empty dropdown: kept at once (the daily job and the logout service read it).
    pub fn pick_retention(&mut self, i: usize) {
        if let Some(r) = Retention::FILES_STEPS.get(i) {
            self.retention = *r;
            self.dropdown_row = i;
            let _ = trash_service::save(*r);
        }
        self.dropdown_open = false;
    }

    pub fn set_thumb(&mut self, i: usize) {
        if let Some(t) = ThumbSize::ALL.get(i) {
            self.prefs.thumb = *t;
            crate::view::set_tile_tier(*t);
            let _ = files_prefs::save(&self.prefs);
        }
    }

    pub fn toggle_remote(&mut self) {
        self.prefs.remote_thumbs = !self.prefs.remote_thumbs;
        let _ = files_prefs::save(&self.prefs);
    }

    pub fn clear_history(&mut self) {
        crate::search_history::clear();
        self.cleared = true;
    }

    /// Up and Down on the open dropdown.
    pub fn move_dropdown(&mut self, delta: i32) {
        let n = Retention::FILES_STEPS.len() as i32;
        self.dropdown_row = (self.dropdown_row as i32 + delta).rem_euclid(n) as usize;
    }
}

/// Open the indexing settings in the Settings app (no Search pane exists, so Privacy & Security, where the index is).
pub fn settings_args() -> [&'static str; 2] {
    ["--open", "sankasi-settings://privacy-security"]
}

pub fn open_search_settings() {
    let _ = std::process::Command::new("sankasi-settings").args(settings_args()).spawn();
}

/// Where everything is, in window coordinates, for a window `w` x `h`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub sheet: (i32, i32, i32, i32),
    pub title_y: i32,
    pub trash_head: i32,
    pub dropdown: (i32, i32, i32, i32),
    pub caption_y: i32,
    pub views_head: i32,
    pub radios: [(i32, i32, i32, i32); 3],
    pub hidden_switch: (i32, i32, i32, i32),
    pub thumbs_head: i32,
    pub slider: (i32, i32, i32, i32),
    pub remote_switch: (i32, i32, i32, i32),
    pub privacy_head: i32,
    pub clear_button: (i32, i32, i32, i32),
    pub settings_link: (i32, i32, i32, i32),
    pub close: (i32, i32, i32, i32),
}

pub fn layout(w: u32, h: u32) -> Layout {
    let (sw, sh) = (W.min(w as i32 - 16).max(320), H.min(h as i32 - 16).max(300));
    let (sx, sy) = ((w as i32 - sw) / 2, (h as i32 - sh) / 2);
    let right = sx + sw - PAD;
    let lx = sx + PAD;
    let trash_head = sy + 56;
    let drop_y = trash_head + 18;
    let views_head = drop_y + ROW_H + 4 + 16 + 24;
    let views_row = views_head + 18;
    let thumbs_head = views_row + ROW_H + 24;
    let thumbs_row = thumbs_head + 18;
    let privacy_head = thumbs_row + ROW_H + 24;
    let privacy_row = privacy_head + 18;
    let mut radios = [(0, 0, 0, 0); 3];
    let mut rx = lx;
    for (i, label) in VIEWS.iter().enumerate() {
        let rw = 22 + label.len() as i32 * 8 + 12;
        radios[i] = (rx, views_row, rw, ROW_H);
        rx += rw;
    }
    Layout {
        sheet: (sx, sy, sw, sh),
        title_y: sy + 20,
        trash_head,
        dropdown: (right - DROPDOWN_W, drop_y, DROPDOWN_W, ROW_H),
        caption_y: drop_y + ROW_H + 4,
        views_head,
        radios,
        hidden_switch: (right - 40, views_row + 3, 40, 22),
        thumbs_head,
        slider: (lx + 36, thumbs_row, SLIDER_W, ROW_H),
        remote_switch: (right - 40, thumbs_row + 3, 40, 22),
        privacy_head,
        clear_button: (lx, privacy_row, 150, ROW_H),
        settings_link: (lx + 166, privacy_row, 140, ROW_H),
        close: (right - 72, sy + sh - 16 - ROW_H, 72, ROW_H),
    }
}

/// Rows of the open dropdown list (below the field).
pub fn dropdown_option_rect(l: &Layout, i: usize) -> (i32, i32, i32, i32) {
    (l.dropdown.0, l.dropdown.1 + ROW_H + 2 + i as i32 * ROW_H, DROPDOWN_W, ROW_H)
}

fn ink(theme: &Theme, name: &str) -> [u8; 3] {
    theme.token(name).unwrap_or(match name {
        "text_secondary" | "text_muted" => theme.token("mut").unwrap_or(theme.mut_),
        _ => theme.fg,
    })
}

fn text_at(buf: &mut Renderer, font: &mut FontCache, s: &str, x: i32, y: i32, h: i32, c: [u8; 3]) {
    let base = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, s, c);
}

fn overline(buf: &mut Renderer, s: &str, x: i32, y: i32, c: [u8; 3]) {
    let mut f = FontCache::for_role(sankasi_toolkit::typography::Role::Overline);
    text_at(buf, &mut f, s, x, y, 14, c);
}

fn contains(r: (i32, i32, i32, i32), p: (i32, i32)) -> bool {
    p.0 >= r.0 && p.0 < r.0 + r.2 && p.1 >= r.1 && p.1 < r.1 + r.3
}

/// Paint the sheet over the window and register its controls (the scrim first: a click outside closes nothing, the sheet is modal).
/// `view` is the index of the current view mode in `VIEWS` (None when the view is not one of them).
#[allow(clippy::too_many_arguments)]
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, sheet: &Sheet, view: Option<usize>, show_hidden: bool, w: u32, h: u32, pointer: (i32, i32)) {
    let l = layout(w, h);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let primary = ink(theme, "text_primary");
    let secondary = ink(theme, "text_secondary");
    let muted = ink(theme, "text_muted");
    let (sx, sy, sw, sh) = l.sheet;
    // the scrim and the sheet (opaque: preferences are read-heavy)
    buf.fill_rect_alpha(0, 0, w, h, surface, ((if theme.dark { 0.6f32 } else { 0.5 }) * 255.0) as u8);
    controls::clear();
    controls::add(0, 0, w, h, Act::PrefsScrim);
    sankasi_toolkit::elevation::shadow(buf, theme, 4, sx, sy, sw, sh, RADIUS, 1.0);
    aa_round_rect_a(buf, sx as f32, sy as f32, sw as f32, sh as f32, RADIUS, surface, 1.0);
    controls::add(sx, sy, sw as u32, sh as u32, Act::PrefsInside);
    // title: title3 (18 px, weight 650)
    sankasi_toolkit::text::with_semibold(18.0, |f| text_at(buf, f, "Files Preferences", sx + PAD, l.title_y, 24, primary));
    let lx = sx + PAD;
    // ---- Trash
    overline(buf, "Trash", lx, l.trash_head, muted);
    text_at(buf, font, "Automatically empty Trash", lx, l.dropdown.1, ROW_H, primary);
    let (dx, dy, dw, _) = l.dropdown;
    sankasi_toolkit::controls::draw_dropdown(buf, theme, font, dx, dy, dw, retention_label(sheet.retention), sheet.dropdown_open, false);
    controls::add(dx, dy, dw as u32, ROW_H as u32, Act::PrefsRetentionToggle);
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    text_at(buf, &mut cap, "Files older than the selected period are permanently deleted.", lx, l.caption_y, 16, muted);
    // ---- Views
    overline(buf, "Views", lx, l.views_head, muted);
    for (i, label) in VIEWS.iter().enumerate() {
        let (rx, ry, rw, rh) = l.radios[i];
        let on = view == Some(i);
        buf.fill_circle(rx + 8, ry + rh / 2, 8, if on { accent } else { border });
        buf.fill_circle(rx + 8, ry + rh / 2, 7, surface);
        if on {
            buf.fill_circle(rx + 8, ry + rh / 2, 4, accent);
        }
        text_at(buf, font, label, rx + 22, ry, rh, primary);
        controls::add(rx, ry, rw as u32, rh as u32, Act::PrefsViewMode(i as u8));
    }
    let (hx, hy, hw, hh) = l.hidden_switch;
    let label_w = font.measure("Hidden files").ceil() as i32;
    text_at(buf, font, "Hidden files", hx - 12 - label_w, hy - 3, ROW_H, primary);
    sankasi_toolkit::controls::draw_switch(buf, theme, hx, hy, if show_hidden { 1.0 } else { 0.0 }, false);
    controls::add(hx - 12 - label_w, hy - 3, (label_w + 12 + hw) as u32, ROW_H as u32, Act::PrefsShowHidden);
    let _ = hh;
    // ---- Thumbnails
    overline(buf, "Thumbnails", lx, l.thumbs_head, muted);
    let (tx, ty, tw, _) = l.slider;
    text_at(buf, font, "Size", lx, ty, ROW_H, primary);
    let pos = ThumbSize::ALL.iter().position(|t| *t == sheet.prefs.thumb).unwrap_or(1);
    sankasi_toolkit::controls::draw_slider(buf, theme, tx, ty + (ROW_H - 20) / 2, tw, pos as f32 / 2.0, false);
    // three stops, each its own click target
    for (i, t) in ThumbSize::ALL.iter().enumerate() {
        let stop_w = tw / 3;
        controls::add(tx + i as i32 * stop_w, ty, stop_w as u32, ROW_H as u32, Act::PrefsThumb(i as u8));
        let _ = t;
    }
    text_at(buf, font, sheet.prefs.thumb.label(), tx + tw + 8, ty, ROW_H, secondary);
    let (rx, ry, rw, _) = l.remote_switch;
    let rl = font.measure("Remote files").ceil() as i32;
    text_at(buf, font, "Remote files", rx - 12 - rl, ry - 3, ROW_H, primary);
    sankasi_toolkit::controls::draw_switch(buf, theme, rx, ry, if sheet.prefs.remote_thumbs { 1.0 } else { 0.0 }, false);
    controls::add(rx - 12 - rl, ry - 3, (rl + 12 + rw) as u32, ROW_H as u32, Act::PrefsRemoteThumbs);
    // ---- Privacy
    overline(buf, "Privacy", lx, l.privacy_head, muted);
    let (cx, cy, cw, ch) = l.clear_button;
    let action = theme.token("text_action").unwrap_or(accent);
    if contains(l.clear_button, pointer) {
        aa_round_rect(buf, cx as f32, cy as f32, cw as f32, ch as f32, 10.0, theme.token("hover").unwrap_or(theme.hover));
    }
    text_at(buf, font, if sheet.cleared { "Search history cleared" } else { "Clear search history" }, cx + 8, cy, ch, if sheet.cleared { muted } else { action });
    controls::add(cx, cy, cw as u32, ch as u32, Act::PrefsClearHistory);
    let (kx, ky, kw, kh) = l.settings_link;
    text_at(buf, font, "Indexing scope\u{2026}", kx + 8, ky, kh, action);
    controls::add(kx, ky, kw as u32, kh as u32, Act::PrefsOpenSearchSettings);
    // ---- footer: Close
    let (bx, by, bw, bh) = l.close;
    if contains(l.close, pointer) {
        sankasi_toolkit::controls::draw_button_hover(buf, theme, bx, by, bw, bh);
    } else {
        sankasi_toolkit::controls::draw_button_body(buf, theme, bx, by, bw, bh);
    }
    let mut head = FontCache::for_role(sankasi_toolkit::typography::Role::Headline);
    let cw2 = head.measure("Close").ceil() as i32;
    text_at(buf, &mut head, "Close", bx + (bw - cw2) / 2, by, bh, primary);
    controls::add(bx, by, bw as u32, bh as u32, Act::PrefsClose);
    // ---- the open dropdown list, above everything else in the sheet
    if sheet.dropdown_open {
        let (ox, oy, ow, _) = dropdown_option_rect(&l, 0);
        let total = Retention::FILES_STEPS.len() as i32 * ROW_H;
        sankasi_toolkit::elevation::shadow(buf, theme, 3, ox, oy, ow, total, 10.0, 1.0);
        aa_round_rect(buf, ox as f32, oy as f32, ow as f32, total as f32, 10.0, border);
        aa_round_rect(buf, ox as f32 + 1.0, oy as f32 + 1.0, ow as f32 - 2.0, total as f32 - 2.0, 9.0, theme.token("raised").unwrap_or(surface));
        for (i, r) in Retention::FILES_STEPS.iter().enumerate() {
            let rect = dropdown_option_rect(&l, i);
            if i == sheet.dropdown_row || contains(rect, pointer) {
                aa_round_rect(buf, (rect.0 + 4) as f32, rect.1 as f32 + 2.0, (rect.2 - 8) as f32, (rect.3 - 4) as f32, 6.0, theme.token("hover").unwrap_or(theme.hover));
            }
            if *r == sheet.retention {
                buf.fill_circle(rect.0 + 14, rect.1 + rect.3 / 2, 4, accent);
            }
            text_at(buf, font, retention_label(*r), rect.0 + 26, rect.1, rect.3, primary);
            controls::add(rect.0, rect.1, rect.2 as u32, rect.3 as u32, Act::PrefsRetention(i as u8));
        }
    }
}
