//! The right-click menus (docs/design/photos-edit-slideshow.md section 3.8) and the permanent-delete confirmation: popover material, rows
//! of 32 px with an 18 px icon and a shortcut, a 140 ms standard-ease fade and 4 px slide in, 80 ms out.
use super::*;
use sankasi_toolkit::elevation;

pub const MENU_W: i32 = 220;
pub const MENU_ROW_H: i32 = 32;
const MENU_PAD: i32 = 4;
/// a separator: a 1 px line with 4 px above and below
const MENU_SEP_H: i32 = 9;
pub const OUT_MS: f64 = 80.0;
pub const DIALOG_W: i32 = 360;
pub const DIALOG_H: i32 = 176;
/// dialogs enter over the slow token
pub const SLOW_MS: f64 = 360.0;

#[derive(Clone, Debug, PartialEq)]
pub enum MenuKind {
    Album(u64),
    Photos(Vec<usize>),
    Trashed(Vec<usize>),
    MoveTo(Vec<usize>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub icon: &'static str,
    pub shortcut: &'static str,
    pub destructive: bool,
    pub sep_before: bool,
}

fn item(id: &str, label: &str, icon: &'static str, shortcut: &'static str) -> MenuItem {
    MenuItem { id: id.into(), label: label.into(), icon, shortcut, destructive: false, sep_before: false }
}

pub struct Menu {
    pub kind: MenuKind,
    pub items: Vec<MenuItem>,
    pub rect: Rect,
    pub t_open: f64,
    pub t_close: Option<f64>,
}

/// The confirmation before pictures are deleted for good.
pub struct Dialog {
    pub entries: Vec<TrashEntry>,
    pub t_open: f64,
}

pub fn menu_height(items: &[MenuItem]) -> i32 {
    2 * MENU_PAD + items.len() as i32 * MENU_ROW_H + items.iter().filter(|i| i.sep_before).count() as i32 * MENU_SEP_H
}

impl PhotosUi {
    fn menu_items_for(&self, kind: &MenuKind) -> Vec<MenuItem> {
        match kind {
            MenuKind::Album(_) => {
                let mut del = item("deletealbum", "Delete", "delete", "Del");
                del.destructive = true;
                vec![item("rename", "Rename", "document_edit", "F2"), del]
            }
            MenuKind::Photos(idxs) => {
                let fav = idxs.iter().all(|&i| self.is_favourite(i));
                let mut del = item("delete", "Delete", "delete", "Del");
                del.destructive = true;
                del.sep_before = true;
                vec![
                    item("open", "Open", "open", "Enter"),
                    item("edit", "Edit", "document_edit", "E"),
                    item("favourite", if fav { "Remove from Favourites" } else { "Favourite" }, "heart", "F"),
                    item("share", "Share", "share", "Ctrl+Shift+S"),
                    item("moveto", "Move to Album", "folder", ""),
                    del,
                ]
            }
            MenuKind::Trashed(_) => {
                let mut del = item("purge", "Delete Permanently", "delete", "Shift+Del");
                del.destructive = true;
                vec![item("restore", "Restore", "arrow_counterclockwise", ""), del]
            }
            MenuKind::MoveTo(_) => {
                let mut v: Vec<MenuItem> = self.sorted_albums().into_iter().map(|a| item(&format!("album:{}", a.id), &a.name, "folder", "")).collect();
                let mut n = item("newalbum", "New Album", "add", "");
                n.sep_before = !v.is_empty();
                v.push(n);
                v
            }
        }
    }

    pub fn open_menu(&mut self, kind: MenuKind, x: i32, y: i32) {
        let items = self.menu_items_for(&kind);
        let h = menu_height(&items);
        let rect = (x.min(self.size.0 - MENU_W - 4).max(4), y.min(self.size.1 - h - 4).max(4), MENU_W, h);
        self.menu = Some(Menu { kind, items, rect, t_open: self.now_ms, t_close: None });
    }

    /// Dismiss the menu with the 80 ms fade out.
    pub fn close_menu(&mut self) {
        let now = self.now_ms;
        let reduced = self.reduced_motion;
        if let Some(m) = &mut self.menu {
            if m.t_close.is_none() {
                m.t_close = Some(now);
            }
            if reduced {
                self.menu = None;
            }
        }
    }

    pub(super) fn step_menu(&mut self) {
        if let Some(m) = &self.menu {
            if m.t_close.is_some_and(|t| self.now_ms - t >= OUT_MS) {
                self.menu = None;
            }
        }
    }

    /// How visible the menu is: the standard-ease fade in over 140 ms, and out over 80 ms.
    pub fn menu_alpha(&self) -> f32 {
        let Some(m) = &self.menu else { return 0.0 };
        if self.reduced_motion {
            return 1.0;
        }
        let k_in = bezier((self.now_ms - m.t_open) / FAST_MS, STANDARD) as f32;
        match m.t_close {
            Some(t) => k_in.min(1.0 - bezier((self.now_ms - t) / OUT_MS, STANDARD) as f32),
            None => k_in,
        }
    }

    /// Right button: on a picture, an album (row or tile) or a deleted picture it opens that menu; elsewhere it closes one.
    pub fn context_at(&mut self, x: i32, y: i32) -> bool {
        self.fm.pointer();
        let was = self.menu.is_some();
        if was {
            self.menu = None;
        }
        let Some(id) = self.hits.at(x, y).map(str::to_string) else { return was };
        if let Some(a) = id.strip_prefix("album:").or_else(|| id.strip_prefix("albumtile:")).and_then(|n| n.parse::<u64>().ok()) {
            self.open_menu(MenuKind::Album(a), x, y);
            return true;
        }
        if let Some(i) = id.strip_prefix("tile:").and_then(|n| n.parse::<usize>().ok()) {
            self.cursor = Some(i);
            let idxs = self.targets_of(i);
            let kind = if self.section == Section::Deleted { MenuKind::Trashed(idxs) } else { MenuKind::Photos(idxs) };
            self.open_menu(kind, x, y);
            return true;
        }
        was
    }

    /// Run a menu row.
    pub fn menu_action(&mut self, id: &str) {
        let Some(kind) = self.menu.as_ref().map(|m| m.kind.clone()) else { return };
        match (&kind, id) {
            (MenuKind::Photos(idxs), "moveto") => {
                let idxs = idxs.clone();
                let items = self.menu_items_for(&MenuKind::MoveTo(idxs.clone()));
                if let Some(m) = &mut self.menu {
                    let h = menu_height(&items);
                    m.rect.3 = h;
                    m.rect.1 = m.rect.1.min(self.size.1 - h - 4).max(4);
                    m.kind = MenuKind::MoveTo(idxs);
                    m.items = items;
                }
                return;
            }
            (MenuKind::Photos(idxs), "open") => {
                if let Some(&i) = idxs.first() {
                    self.open_in_viewer(i);
                }
            }
            (MenuKind::Photos(idxs), "edit") => {
                if let Some(&i) = idxs.first() {
                    self.menu = None;
                    self.start_edit(i);
                    return;
                }
            }
            (MenuKind::Photos(idxs), "favourite") => {
                let idxs = idxs.clone();
                self.toggle_favourite(&idxs);
            }
            (MenuKind::Photos(idxs), "share") => {
                let idxs = idxs.clone();
                self.lib.selection_mode = true;
                for p in &mut self.lib.photos {
                    p.selected = false;
                }
                for i in idxs {
                    if let Some(p) = self.lib.photos.get_mut(i) {
                        p.selected = true;
                    }
                }
                self.menu = None;
                self.open_share();
                return;
            }
            (MenuKind::Photos(idxs), "delete") => {
                let idxs = idxs.clone();
                self.delete_photos(&idxs);
            }
            (MenuKind::MoveTo(idxs), "newalbum") => {
                let idxs = idxs.clone();
                let nid = self.albums.iter().map(|a| a.id).max().unwrap_or(0) + 1;
                self.albums.push(Album { id: nid, name: "Untitled album".into(), modified_secs: self.now_secs, photos: vec![] });
                self.add_to_album(nid, &idxs);
                self.menu = None;
                self.begin_rename(nid);
                return;
            }
            (MenuKind::MoveTo(idxs), other) if other.starts_with("album:") => {
                if let Some(aid) = other.strip_prefix("album:").and_then(|n| n.parse::<u64>().ok()) {
                    let idxs = idxs.clone();
                    self.add_to_album(aid, &idxs);
                    let name = self.album(aid).map(|a| a.name.clone()).unwrap_or_default();
                    self.notice = Some(format!("Added {} to {name}", count_label(idxs.len())));
                }
            }
            (MenuKind::Album(a), "rename") => {
                let a = *a;
                self.menu = None;
                self.begin_rename(a);
                return;
            }
            (MenuKind::Album(a), "deletealbum") => {
                let a = *a;
                self.delete_album(a);
            }
            (MenuKind::Trashed(idxs), "restore") => {
                let idxs = idxs.clone();
                self.restore_photos(&idxs);
            }
            (MenuKind::Trashed(idxs), "purge") => {
                let entries: Vec<TrashEntry> = idxs.iter().filter_map(|&i| self.lib.photos.get(i).and_then(|p| self.trash_entries.iter().find(|e| e.path == p.path).cloned())).collect();
                self.menu = None;
                if !entries.is_empty() {
                    self.dialog = Some(Dialog { entries, t_open: self.now_ms });
                }
                return;
            }
            _ => {}
        }
        self.close_menu();
    }

    // ---- the permanent-delete confirmation ----

    pub fn dialog_alpha(&self) -> f32 {
        let Some(d) = &self.dialog else { return 0.0 };
        if self.reduced_motion {
            return 1.0;
        }
        bezier((self.now_ms - d.t_open) / SLOW_MS, STANDARD) as f32
    }

    pub fn dialog_confirm(&mut self) {
        if let Some(d) = self.dialog.take() {
            self.purge_photos(&d.entries);
        }
    }

    pub fn dialog_cancel(&mut self) {
        self.dialog = None;
    }

    pub(super) fn draw_menu(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) -> Option<Vec<FocusItem>> {
        self.menu.as_ref()?;
        let alpha = self.menu_alpha();
        let m = self.menu.as_ref()?;
        let k_in = if self.reduced_motion { 1.0 } else { bezier((self.now_ms - m.t_open) / FAST_MS, STANDARD) as f32 };
        let dy = (-4.0 * (1.0 - k_in)).round() as i32;
        let (kind_items, rect0) = (m.items.clone(), m.rect);
        let rect = (rect0.0, rect0.1 + dy, rect0.2, rect0.3);
        let region = (rect.0 - 48, rect.1 - 48, rect.2 + 96, rect.3 + 96);
        let snap = snapshot(buf, region);
        elevation::shadow(buf, theme, 2, rect.0, rect.1, rect.2, rect.3, 10.0, 1.0);
        glass_popover(buf, rect, 10.0, theme);
        let tint = theme.token("popover").unwrap_or(theme.panel);
        // the perimeter ring (edge 0.12) and the inner catch-light (0.035)
        stroke(buf, rect, 10.0, mix(tint, theme.fg, 0.12), tint);
        stroke(buf, (rect.0 + 1, rect.1 + 1, rect.2 - 2, rect.3 - 2), 9.0, mix(tint, theme.fg, 0.035), tint);
        let mut items = vec![];
        let mut y = rect.1 + MENU_PAD;
        for it in &kind_items {
            if it.sep_before {
                fill(buf, (rect.0 + 8, y + 4, rect.2 - 16, 1), mix(tint, tok(theme, "divider"), 0.4));
                y += MENU_SEP_H;
            }
            let r = (rect.0 + MENU_PAD, y, rect.2 - 2 * MENU_PAD, MENU_ROW_H);
            let hid = format!("menu:{}", it.id);
            let k = self.hover_alpha(&hid);
            if k > 0.0 {
                rrect_a(buf, r, 10.0, tok(theme, "hover"), k);
            }
            let ic = if it.destructive { theme.danger } else { tok(theme, "text_secondary") };
            self.glyphs.draw(buf, it.icon, 18, r.0 + 8, r.1 + (r.3 - 18) / 2, ic);
            text_row(buf, &mut fonts.body, r.0 + 8 + 18 + 8, r.1, r.3, &it.label, tok(theme, "text_primary"));
            if !it.shortcut.is_empty() {
                text_right(buf, &mut fonts.caption, r.0 + r.2 - 8, r.1, r.3, it.shortcut, tok(theme, "text_muted"));
            }
            self.reg(&mut items, r, &hid, &it.label, FRole::MenuItem, 8.0);
            y += MENU_ROW_H;
        }
        restore_mix(buf, region, &snap, alpha);
        Some(items)
    }

    pub(super) fn draw_dialog(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) -> Option<Vec<FocusItem>> {
        let d = self.dialog.as_ref()?;
        let n = d.entries.len();
        let alpha = self.dialog_alpha();
        let (x, y) = ((self.size.0 - DIALOG_W) / 2, (self.size.1 - DIALOG_H) / 2);
        let rect = (x, y, DIALOG_W, DIALOG_H);
        let region = (x - 48, y - 48, DIALOG_W + 96, DIALOG_H + 96);
        let snap = snapshot(buf, region);
        elevation::shadow(buf, theme, 2, x, y, DIALOG_W, DIALOG_H, 10.0, 1.0);
        let panel = mix(theme.panel, theme.fg, 0.07);
        rrect(buf, rect, 10.0, panel);
        stroke(buf, rect, 10.0, tok(theme, "border"), panel);
        text(buf, &mut fonts.title3, x + 24, y + 24, "Delete permanently?", tok(theme, "text_primary"));
        let body = if n == 1 { "This picture will be deleted for good. This cannot be undone.".to_string() } else { format!("These {n} pictures will be deleted for good. This cannot be undone.") };
        let wf = |s: &str| text_w(&fonts.body, s) as f32;
        let mut ly = y + 24 + 24 + 12;
        for l in crate::ui::wrap_text_lines(&body, (DIALOG_W - 48) as f32, &wf) {
            text(buf, &mut fonts.body, x + 24, ly, &l, tok(theme, "text_secondary"));
            ly += 18;
        }
        let mut items = vec![];
        let cw = text_w(&fonts.headline, "Cancel") + 32;
        let dw = text_w(&fonts.headline, "Delete Permanently") + 32;
        let confirm = (x + DIALOG_W - 24 - dw, y + DIALOG_H - 24 - 32, dw, 32);
        let cancel = (confirm.0 - 8 - cw, confirm.1, cw, 32);
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, self.hover.as_deref() == Some("dialog:cancel"));
        // the destructive action is filled with the danger colour
        rrect(buf, confirm, 10.0, theme.danger);
        text_center(buf, &mut fonts.headline, confirm, "Delete Permanently", tok(theme, "accent_fg"));
        self.reg(&mut items, cancel, "dialog:cancel", "Cancel", FRole::Button, 10.0);
        self.reg(&mut items, confirm, "dialog:confirm", "Delete Permanently", FRole::Button, 10.0);
        restore_mix(buf, region, &snap, alpha);
        Some(items)
    }
}
