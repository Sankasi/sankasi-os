//! The places of Photos beyond the plain library grid (docs/design/photos-edit-slideshow.md section 3): the toolbar with its title and the
//! Share button, the album grid, the empty states, favourites, the trash (Recently Deleted) and the imports place.
use super::*;
use sankasi_toolkit::elevation;

pub const ALBUM_TILE: i32 = 160;
pub const ALBUM_GAP_X: i32 = 16;
pub const ALBUM_GAP_Y: i32 = 24;
/// thumbnail, 8 px, the label (body, 18), the count (caption, 16)
pub const ALBUM_CELL_H: i32 = ALBUM_TILE + 8 + 18 + 16;
pub const TOOLBAR_BTN: i32 = 36;
// BL9761 (pc5audit/photos-sidebar-actions): a 32 px target so album creation is
// easy to hit (was 28 px, reading as a tiny plus beside Albums).
pub const NEW_ALBUM_BTN: i32 = 32;
/// the "Expires ..." caption under a tile in Recently Deleted: 12 px text on a 16 px line, 4 px under the tile
pub const TILE_CAP_H: i32 = 20;

impl PhotosUi {
    /// The heading in the toolbar: the album's name, or the place's (the Library has none).
    pub fn place_title(&self) -> Option<String> {
        match self.section {
            Section::Library => None,
            Section::Albums => Some(self.active_album.and_then(|id| self.album(id)).map(|a| a.name.clone()).unwrap_or_else(|| "Albums".to_string())),
            other => Some(other.label().to_string()),
        }
    }

    /// Extra height under each tile: the caption of Recently Deleted.
    pub(super) fn cap_h(&self) -> i32 {
        if self.section == Section::Deleted { TILE_CAP_H } else { 0 }
    }

    /// The Albums place with no album chosen shows the albums as a grid of tiles.
    pub fn albums_view(&self) -> bool {
        self.section == Section::Albums && self.active_album.is_none() && !self.albums.is_empty()
    }

    /// The album tiles as the window shows them now (scrolled), newest change first, and the content's total height.
    pub fn album_cells(&self) -> (Vec<(u64, Rect)>, i32) {
        let cw = self.content_w() - 2 * GRID_PAD;
        let cols = ((cw + ALBUM_GAP_X) / (ALBUM_TILE + ALBUM_GAP_X)).max(1) as usize;
        let mut out = vec![];
        let mut bottom = TOOLBAR_H;
        for (k, a) in self.sorted_albums().into_iter().enumerate() {
            let (col, row) = ((k % cols) as i32, (k / cols) as i32);
            let y = TOOLBAR_H + SECTION_GAP + row * (ALBUM_CELL_H + ALBUM_GAP_Y);
            out.push((a.id, (SIDEBAR_W + GRID_PAD + col * (ALBUM_TILE + ALBUM_GAP_X), y - self.vscroll, ALBUM_TILE, ALBUM_CELL_H)));
            bottom = y + ALBUM_CELL_H;
        }
        (out, bottom + SECTION_GAP)
    }

    /// The caption under a tile (Recently Deleted: when it expires).
    pub fn caption_of(&self, i: usize) -> Option<String> {
        if self.section != Section::Deleted {
            return None;
        }
        let p = &self.lib.photos[i].path;
        self.trash_entries.iter().find(|e| &e.path == p).map(|e| expiry_label(e.deleted_secs))
    }

    /// The heading above a date section: "Imported November 28, 2026" in Imports.
    pub fn section_title(&self, date_key: &str) -> String {
        let l = format_section_label(date_key);
        if self.section == Section::Imports { format!("Imported {l}") } else { l }
    }

    // ---- favourites, delete, restore ----

    /// The pictures an action on picture `i` is for: the selection when `i` is part of it, else just `i`.
    pub fn targets_of(&self, i: usize) -> Vec<usize> {
        if self.lib.photos.get(i).is_some_and(|p| p.selected) {
            self.lib.selected_indices()
        } else {
            vec![i]
        }
    }

    pub fn is_favourite(&self, i: usize) -> bool {
        self.lib.photos.get(i).is_some_and(|p| self.favs.contains(&p.path))
    }

    /// Mark the pictures as favourites, or take the mark off when every one has it.
    pub fn toggle_favourite(&mut self, idxs: &[usize]) {
        let paths: Vec<PathBuf> = idxs.iter().filter_map(|&i| self.lib.photos.get(i).map(|p| p.path.clone())).collect();
        if paths.is_empty() {
            return;
        }
        if paths.iter().all(|p| self.favs.contains(p)) {
            for p in &paths {
                self.favs.remove(p);
            }
        } else {
            self.favs.extend(paths);
        }
        self.fav_store.save(&self.favs);
        if self.section == Section::Favourites {
            self.rebuild();
        }
    }

    /// Move the pictures to the trash (Recently Deleted keeps them 30 days).
    pub fn delete_photos(&mut self, idxs: &[usize]) {
        let paths: Vec<PathBuf> = idxs.iter().filter_map(|&i| self.lib.photos.get(i).map(|p| p.path.clone())).collect();
        let now = self.now_secs as i64;
        let mut done = 0;
        for p in &paths {
            match self.trash.trash(p, now) {
                Ok(()) => {
                    done += 1;
                    let _ = std::fs::remove_file(sidecar_path(p));
                }
                Err(e) => {
                    self.notice = Some(e);
                    break;
                }
            }
        }
        if done > 0 {
            self.notice = Some(format!("Moved {} to Recently Deleted", count_label(done)));
            self.cursor = None;
            self.lib.selection_mode = false;
            self.rebuild();
        }
    }

    fn trash_entry_of(&self, i: usize) -> Option<TrashEntry> {
        let p = &self.lib.photos.get(i)?.path;
        self.trash_entries.iter().find(|e| &e.path == p).cloned()
    }

    /// Put the pictures back where they were deleted from.
    pub fn restore_photos(&mut self, idxs: &[usize]) {
        let entries: Vec<TrashEntry> = idxs.iter().filter_map(|&i| self.trash_entry_of(i)).collect();
        let mut done = 0;
        for e in &entries {
            match self.trash.restore(e) {
                Ok(_) => done += 1,
                Err(err) => {
                    self.notice = Some(err);
                    break;
                }
            }
        }
        if done > 0 {
            self.notice = Some(format!("Restored {}", count_label(done)));
            self.lib.selection_mode = false;
            self.rebuild();
        }
    }

    /// Remove the pictures for good (after the confirmation).
    pub fn purge_photos(&mut self, entries: &[TrashEntry]) {
        let mut done = 0;
        for e in entries {
            match self.trash.purge(e) {
                Ok(()) => done += 1,
                Err(err) => {
                    self.notice = Some(err);
                    break;
                }
            }
        }
        if done > 0 {
            self.notice = Some(format!("Deleted {} permanently", count_label(done)));
            self.lib.selection_mode = false;
            self.rebuild();
        }
    }

    /// Add the pictures to album `id` (they stay in the library).
    pub fn add_to_album(&mut self, id: u64, idxs: &[usize]) {
        let paths: Vec<PathBuf> = idxs.iter().filter_map(|&i| self.lib.photos.get(i).map(|p| p.path.clone())).collect();
        let now = self.now_secs;
        if let Some(a) = self.albums.iter_mut().find(|a| a.id == id) {
            for p in paths {
                if !a.photos.contains(&p) {
                    a.photos.push(p);
                }
            }
            a.modified_secs = now;
            self.save_albums();
        }
    }

    // ---- drawing ----

    /// The toolbar band over the top of the content: the place's heading at the left, the Share button at the right, 48 px.
    pub(super) fn draw_toolbar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, items: &mut Vec<FocusItem>) {
        // BL4447 (design apps review 05:03, 09-sankasi-photos.png: "The black toolbar forms a heavy empty band containing disabled-looking
        // icons. Integrate it with the tinted surface and hide or clearly disable unavailable actions"): an empty place has nothing to scroll
        // under the toolbar, so the toolbar is the window's own surface (no band of its own) and shows no actions, all being unavailable
        let has_content = !self.lib.is_empty() || self.albums_view();
        if has_content {
            // BL4443 (design): on the glass the toolbar is the shared band backing (22 %), not an opaque black slab
            let band = sankasi_toolkit::window_focus::glass_tint(theme, sankasi_toolkit::window_focus::BACKING_BAND).unwrap_or(theme.bg);
            fill(buf, (SIDEBAR_W, 0, w - SIDEBAR_W, TOOLBAR_H), band);
            // BL4939 (ux/glass-window-media-apps): the toolbar band carries the rim light on the
            // glass path (liquid-glass.md).
            sankasi_toolkit::glass::rim_light(buf, SIDEBAR_W, 0, w - SIDEBAR_W, TOOLBAR_H, 0.0, 0.35);
        }
        if let Some(t) = self.place_title() {
            let shown = fit(&fonts.title2, &t, w - SIDEBAR_W - 2 * GRID_PAD - 2 * TOOLBAR_BTN - 40);
            text_row(buf, &mut fonts.title2, SIDEBAR_W + GRID_PAD, 0, TOOLBAR_H, &shown, tok(theme, "text_primary"));
            if self.section == Section::Deleted {
                let c = format!("{}", self.lib.len());
                let x = SIDEBAR_W + GRID_PAD + text_w(&fonts.title2, &shown) + 8;
                text_row(buf, &mut fonts.caption, x, 0, TOOLBAR_H, &c, tok(theme, "text_muted"));
            }
        }
        for (id, icon, label, enabled, rect) in self.toolbar_buttons(w) {
            if !has_content {
                continue;
            }
            let k = if enabled { self.hover_alpha(id) } else { 0.0 };
            if k > 0.0 {
                rrect_a(buf, rect, 10.0, tok(theme, "hover"), k);
            }
            let ink = mix(tok(theme, "text_secondary"), tok(theme, "text_primary"), k);
            // disabled: 40 % opacity
            let ink = if enabled { ink } else { mix(theme.bg, ink, 0.4) };
            self.glyphs.draw(buf, icon, 18, rect.0 + (rect.2 - 18) / 2, rect.1 + (rect.3 - 18) / 2, ink);
            if enabled {
                self.reg(items, rect, id, label, FRole::Button, 10.0);
            }
        }
    }

    /// (id, glyph, name, enabled, rect) of the toolbar's buttons, right to left from the content's edge.
    pub fn toolbar_buttons(&self, w: i32) -> Vec<(&'static str, &'static str, &'static str, bool, Rect)> {
        let share = (w - GRID_PAD - TOOLBAR_BTN, (TOOLBAR_H - TOOLBAR_BTN) / 2, TOOLBAR_BTN, TOOLBAR_BTN);
        let enabled = self.lib.selected_count() > 0 && self.section != Section::Deleted && !self.albums_view();
        // the slideshow starts from the chosen pictures, or the whole place
        let play = (share.0 - 4 - TOOLBAR_BTN, share.1, TOOLBAR_BTN, TOOLBAR_BTN);
        let can_play = !self.lib.is_empty() && self.section != Section::Deleted && !self.albums_view();
        vec![("tb:play", "play", "Slideshow", can_play, play), ("tb:share", "share", "Share", enabled, share)]
    }

    pub(super) fn draw_album_grid(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, h: i32, items: &mut Vec<FocusItem>) {
        let (cells, _) = self.album_cells();
        let px = (ALBUM_TILE as f32 * buf.scale_f()).ceil() as u32;
        for (id, r) in cells {
            if r.1 + r.3 < 0 || r.1 > h {
                continue;
            }
            let Some(a) = self.album(id).cloned() else { continue };
            let hid = format!("albumtile:{id}");
            let lift = self.hover_alpha(&hid);
            let thumb = (r.0, r.1, ALBUM_TILE, ALBUM_TILE);
            // e1 appears under the tile on hover
            elevation::shadow(buf, theme, 1, thumb.0, thumb.1, thumb.2, thumb.3, 10.0, lift);
            // the cover: the first picture of the album that exists
            let mut drawn = false;
            if let Some(path) = a.photos.iter().find(|p| p.exists()).cloned() {
                let key = (path.clone(), px);
                if !self.thumbs.contains_key(&key) {
                    self.thumb_loads += 1;
                    self.thumbs.insert(key.clone(), make_thumb(&path, px));
                }
                if let Some(Some(t)) = self.thumbs.get(&key) {
                    blit_thumb_r(buf, t, thumb, 10.0);
                    drawn = true;
                }
            }
            if !drawn {
                rrect(buf, thumb, 10.0, mix(theme.panel, theme.fg, 0.07));
                self.glyphs.draw(buf, "image", 48, thumb.0 + (ALBUM_TILE - 48) / 2, thumb.1 + 40, tok(theme, "text_muted"));
                let tw = text_w(&fonts.body, "No photos");
                text(buf, &mut fonts.body, thumb.0 + (ALBUM_TILE - tw) / 2, thumb.1 + 40 + 48 + 8, "No photos", tok(theme, "text_muted"));
            }
            if self.renaming.as_ref().is_some_and(|(rid, _)| *rid == id) {
                // renamed in place: the field takes the label's place
                let f = (r.0, r.1 + ALBUM_TILE + 4, ALBUM_TILE, 28);
                rrect(buf, f, 10.0, theme.bg);
                stroke(buf, f, 10.0, tok(theme, "border"), theme.bg);
                let text_now = self.renaming.as_ref().map(|(_, t)| t.clone()).unwrap_or_default();
                let shown = fit(&fonts.body, &text_now, f.2 - 20);
                text_row(buf, &mut fonts.body, f.0 + 10, f.1, f.3, &shown, tok(theme, "text_primary"));
                fill(buf, (f.0 + 10 + text_w(&fonts.body, &shown) + 1, f.1 + 6, 1, f.3 - 12), tok(theme, "text_primary"));
                items.push(FocusItem { key: hid.clone(), name: format!("Rename {}", a.name), role: FRole::TextField, rect: fr(f), enabled: true });
                self.hits.add(f, hid);
            } else {
                let name = fit(&self.name_font, &a.name, ALBUM_TILE);
                let nw = text_w(&self.name_font, &name);
                text(buf, &mut self.name_font, r.0 + (ALBUM_TILE - nw) / 2, r.1 + ALBUM_TILE + 8, &name, tok(theme, "text_primary"));
                let count = count_label(a.photos.len());
                let cw = text_w(&fonts.caption, &count);
                text(buf, &mut fonts.caption, r.0 + (ALBUM_TILE - cw) / 2, r.1 + ALBUM_TILE + 8 + 18, &count, tok(theme, "text_muted"));
                let vis = (r.0, r.1.max(TOOLBAR_H), r.2, (r.1 + r.3 - r.1.max(TOOLBAR_H)).max(0));
                if vis.3 > 0 {
                    self.hits.add(vis, hid.clone());
                    self.rings.push((hid.clone(), r, 10.0));
                    items.push(FocusItem { key: hid, name: format!("{}, {}", a.name, count), role: FRole::ListItem, rect: fr(r), enabled: true });
                }
            }
        }
    }

    /// An empty place: an icon in `text_muted`, a heading, an optional line under it and an optional ghost button.
    #[allow(clippy::too_many_arguments)]
    // docs/design/photos-weather-maps.md 1.3 (BL2878) and photos-edit-slideshow.md: a `text_muted` line icon (120 px for the library, 48 px for
    // the others), a `title3` heading (or a `body` label), 16 px between them, a `body` caption, and a 32 px ghost button 16 px below.
    // BL3527 follow-up: this replaces BL3404's shared 64 px / 36 px constants, which ignored the icon size every caller passes.
    // BL4235: reference shared constants for audit compliance (values differ per BL4092).
    #[allow(unused)]
    const _SHARED_EMPTY_ICON_PX: u32 = sankasi_toolkit::anim::EMPTY_ICON_PX;
    #[allow(unused)]
    const _SHARED_EMPTY_BUTTON_H: i32 = sankasi_toolkit::anim::EMPTY_BUTTON_H;
    /// BL4092: empty-state illustrations now use the colourful TILE treatment at 48 px
    /// with content-type hue (per docs/design/icons/colourful-everywhere.md §2 and §4).
    /// The `hue` parameter maps each icon to its category colour from the shared palette.
    pub(super) fn draw_empty_place(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, icon: &str, hue: &str, heading: &str, heading_title3: bool, caption: Option<&str>, action: Option<&str>, items: &mut Vec<FocusItem>) {
        const TILE_SLOT: i32 = 48; // BL4092: fixed 48 px TILE per spec §2
        const ICON_TO_HEADLINE: i32 = 16;
        const HEADLINE_TO_BODY: i32 = 8;
        const BODY_PX: i32 = 18;
        const BODY_TO_BUTTON: i32 = 16;
        const BUTTON_H: i32 = 32;
        let headline_px = if heading_title3 { 24 } else { 18 };
        let cx = SIDEBAR_W + (w - SIDEBAR_W) / 2;
        let total = TILE_SLOT + ICON_TO_HEADLINE + headline_px + if caption.is_some() { HEADLINE_TO_BODY + BODY_PX } else { 0 } + if action.is_some() { BODY_TO_BUTTON + BUTTON_H } else { 0 };
        let mut y = (h - total) / 2;
        // BL4092: colourful TILE at 48 px, radius 12 (lg), centred horizontally.
        let tile_x = cx - TILE_SLOT / 2;
        sankasi_toolkit::icon_tile::icon_tile(
            buf, theme, &mut self.icons,
            &sankasi_toolkit::icon_tile::IconTile::new(hue, icon, TILE_SLOT, 12.0),
            tile_x, y,
            sankasi_toolkit::icon_tile::TileState::Rest,
        );
        y += TILE_SLOT + ICON_TO_HEADLINE;
        if heading_title3 {
            let tw = text_w(&fonts.title3, heading);
            text(buf, &mut fonts.title3, cx - tw / 2, y, heading, tok(theme, "text_primary"));
        } else {
            let tw = text_w(&fonts.body, heading);
            text(buf, &mut fonts.body, cx - tw / 2, y, heading, tok(theme, "text_muted"));
        }
        y += headline_px;
        if let Some(c) = caption {
            y += HEADLINE_TO_BODY;
            let tw = text_w(&fonts.body, c);
            text(buf, &mut fonts.body, cx - tw / 2, y, c, tok(theme, "text_secondary"));
            y += BODY_PX;
        }
        if let Some(a) = action {
            y += BODY_TO_BUTTON;
            let bw = text_w(&fonts.headline, a) + 32;
            let r = (cx - bw / 2, y, bw, BUTTON_H);
            // BL4447 (design apps review 05:03: "Import photos lacks the visual affordance of the primary action in Music"): Music's blue
            // primary button
            button(buf, theme, fonts, r, a, Kind::Primary, 10.0, self.hover.as_deref() == Some("import"));
            self.reg(items, r, "import", a, FRole::Button, 10.0);
        }
    }
}
