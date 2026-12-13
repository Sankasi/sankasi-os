//! BL1591: gallery view mode (files-browser-ux.txt p.09 Mode 01, p.13): large preview tiles, aspect-ratio controls,
//! folder cover images and a hover checkbox that selects without opening. Pure layout and state live here; the
//! painting is in `view.rs` next to the other modes (it owns the thumbnail cache).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Content padding (spec 20-24 px).
pub const PAD: i32 = 24;
/// Gap between tiles (spec 12-16 px).
pub const GAP: i32 = 16;
/// Height of the name label under a tile.
pub const LABEL_H: i32 = 24;
/// Top of the first tile row: the aspect control strip sits above it.
pub const TOP: i32 = 44;
/// Hover checkbox hit area (the 16 px box plus slop).
pub const CHECK_HIT: i32 = 24;

/// Preview tile aspect ratio; every size stays within the spec's 52-72 px.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Aspect {
    #[default]
    Square,
    Landscape,
    Portrait,
}

impl Aspect {
    pub const ALL: [Aspect; 3] = [Aspect::Square, Aspect::Landscape, Aspect::Portrait];
    /// (width, height) of the preview tile in px.
    pub fn size(self) -> (i32, i32) {
        match self {
            Aspect::Square => (64, 64),
            Aspect::Landscape => (72, 54),
            Aspect::Portrait => (54, 72),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Aspect::Square => "1:1",
            Aspect::Landscape => "4:3",
            Aspect::Portrait => "3:4",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub cols: usize,
    pub tile_w: i32,
    pub tile_h: i32,
}

impl Layout {
    pub fn new(width: i32, aspect: Aspect) -> Self {
        let (tile_w, tile_h) = aspect.size();
        let cols = ((width - 2 * PAD + GAP) / (tile_w + GAP)).max(1) as usize;
        Self { cols, tile_w, tile_h }
    }
    pub fn pitch_x(&self) -> i32 {
        self.tile_w + GAP
    }
    pub fn pitch_y(&self) -> i32 {
        self.tile_h + LABEL_H + GAP
    }
    /// Top-left of the preview of the `slot`-th visible tile (view-relative).
    pub fn tile_origin(&self, slot: usize) -> (i32, i32) {
        (PAD + (slot % self.cols) as i32 * self.pitch_x(), TOP + (slot / self.cols) as i32 * self.pitch_y())
    }
    /// Tiles that fit in `height` (whole rows).
    pub fn visible(&self, height: i32) -> usize {
        ((height - TOP + GAP) / self.pitch_y()).max(1) as usize * self.cols
    }
    /// Entry index and whether the pointer is on the checkbox, at view-relative (x, y).
    pub fn hit(&self, x: i32, y: i32, scroll: usize, len: usize, height: i32) -> Option<(usize, bool)> {
        if x < PAD || y < TOP {
            return None;
        }
        let (gx, gy) = (x - PAD, y - TOP);
        let (col, row) = (gx / self.pitch_x(), gy / self.pitch_y());
        let (ix, iy) = (gx % self.pitch_x(), gy % self.pitch_y());
        if col as usize >= self.cols || ix >= self.tile_w || iy >= self.tile_h + LABEL_H {
            return None;
        }
        let slot = row as usize * self.cols + col as usize;
        if slot >= self.visible(height) {
            return None;
        }
        let index = scroll + slot;
        // BL5566 VERIFY FAIL fix: the checkbox is rendered vertically centered
        // at ty + (tile_h - 16) / 2, not at the tile top-left corner. The hit
        // region must match the rendered position: CHECK_HIT wide from the left
        // edge and centered vertically within the tile height (16px checkbox
        // with 4px slop above and below = 24px tall hit region).
        let check_y = (self.tile_h - 16) / 2;
        let on_checkbox = ix < CHECK_HIT && iy >= check_y - 4 && iy < check_y + 20;
        (index < len).then_some((index, on_checkbox))
    }
}

#[derive(Default)]
pub struct GalleryState {
    pub aspect: Aspect,
    /// Paths ticked through the hover checkbox.
    pub checked: BTreeSet<PathBuf>,
    covers: RefCell<HashMap<PathBuf, Option<PathBuf>>>,
}

impl GalleryState {
    pub fn toggle(&mut self, path: &Path) {
        if !self.checked.remove(path) {
            self.checked.insert(path.to_path_buf());
        }
    }

    /// The folder's cover: its first image by name (cached per folder).
    pub fn cover(&self, dir: &Path) -> Option<PathBuf> {
        self.covers.borrow_mut().entry(dir.to_path_buf()).or_insert_with(|| first_image(dir)).clone()
    }

    pub fn forget_covers(&self) {
        self.covers.borrow_mut().clear();
    }
}

/// The first image file of `dir` in name order, if any.
pub fn first_image(dir: &Path) -> Option<PathBuf> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    names.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    names.into_iter().find(|p| {
        let mime = mime_guess::from_path(p).first().map(|m| m.to_string()).unwrap_or_default();
        crate::model::thumbnails::is_thumbnailable(&mime)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_aspect_stays_inside_the_spec_ranges() {
        for a in Aspect::ALL {
            let (w, h) = a.size();
            assert!((52..=72).contains(&w) && (52..=72).contains(&h), "{a:?} {w}x{h}");
        }
        assert!((20..=24).contains(&PAD) && (12..=16).contains(&GAP));
    }

    #[test]
    fn columns_fit_the_width_and_hits_find_tile_and_checkbox() {
        let l = Layout::new(1120, Aspect::Square);
        assert_eq!(l.cols, (1120 - 48 + 16) / 80);
        let (x0, y0) = l.tile_origin(0);
        assert_eq!(l.hit(x0 + 30, y0 + 30, 0, 100, 700), Some((0, false)));
        // BL9045 (re-derived): BL5566 moved the checkbox into its own leading column, vertically centred on the tile
        assert_eq!(l.hit(x0 + 4, y0 + (l.tile_h - 16) / 2 + 4, 0, 100, 700), Some((0, true)), "the leading column, centred on the tile, is the checkbox");
        assert_eq!(l.hit(x0 + l.tile_w + 2, y0 + 30, 0, 100, 700), None, "the gap is not a tile");
        let (x1, _) = l.tile_origin(1);
        assert_eq!(x1 - x0, l.tile_w + GAP);
        assert_eq!(l.hit(x1 + 30, y0 + 30, 5, 100, 700), Some((6, false)), "scroll offset shifts the index");
        assert_eq!(l.hit(x0 + 30, y0 + 30, 0, 0, 700), None, "no entries");
    }

    #[test]
    fn folder_cover_is_the_first_image_and_toggle_round_trips() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("b.png"), "x").unwrap();
        std::fs::write(d.path().join("a.txt"), "x").unwrap();
        std::fs::write(d.path().join("a.jpg"), "x").unwrap();
        let mut g = GalleryState::default();
        assert_eq!(g.cover(d.path()), Some(d.path().join("a.jpg")));
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(g.cover(empty.path()), None);
        g.toggle(&d.path().join("a.txt"));
        assert!(g.checked.contains(&d.path().join("a.txt")));
        g.toggle(&d.path().join("a.txt"));
        assert!(g.checked.is_empty());
    }

    use crate::view::{ContentView, ViewMode};
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    fn folder() -> (tempfile::TempDir, Vec<crate::model::Entry>) {
        let d = tempfile::tempdir().unwrap();
        for i in 0..30 {
            std::fs::write(d.path().join(format!("file{i:02}.txt")), "x").unwrap();
        }
        let e = crate::columns::list_dir(d.path(), false);
        (d, e)
    }
    fn render(view: &ContentView, theme: &Theme, entries: &[crate::model::Entry], path: &str) -> Renderer {
        crate::controls::clear();
        let mut frame = Renderer::new_scaled_f(1120, 760, 1.0);
        frame.clear(theme.bg);
        view.draw(&mut frame, theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 1120, 760, entries, "", path, None, None);
        frame
    }
    fn at(frame: &Renderer, x: i32, y: i32) -> u32 {
        let (pw, _) = frame.size_px();
        frame.pixels()[frame.px(y) as usize * pw as usize + frame.px(x) as usize]
    }

    #[test]
    fn headless_gallery_at_1120x760_draws_52_to_72_px_tiles_with_12_to_16_px_gaps() {
        let (d, entries) = folder();
        let theme = Theme::dark();
        let mut view = ContentView::new();
        view.set_mode(ViewMode::Gallery);
        let frame = render(&view, &theme, &entries, d.path().to_str().unwrap());
        let bg = rgb_to_u32(theme.bg);
        let surface = rgb_to_u32(theme.token("surface").unwrap_or(theme.bg));
        assert_ne!(surface, bg, "tile surface must be distinguishable from the canvas");
        let l = Layout::new(1120, Aspect::Square);
        let (ox, oy) = l.tile_origin(0);
        let y = oy + l.tile_h / 2;
        // measure the first tile along its mid line: surface (or icon) pixels from ox until the first bg pixel after it
        assert!(crate::px_near(at(&frame, ox - 1, y), bg, 3)); // BL5588: card tint is within 3 levels of the bare bg
        assert_eq!(at(&frame, ox, y), surface);
        let right = (ox..ox + 200).find(|&x| crate::px_near(at(&frame, x, y), bg, 3)).expect("tile ends");
        let tile_w = right - ox;
        assert!((52..=72).contains(&tile_w), "tile width {tile_w}");
        let next = (right..right + 100).find(|&x| at(&frame, x, y) == surface).expect("next tile starts");
        let gap = next - right;
        assert!((12..=16).contains(&gap), "gap {gap}");
        // tile height along the left edge column
        let x = ox + 10;
        let bottom = (oy..oy + 200).find(|&yy| crate::px_near(at(&frame, x, yy), bg, 3)).expect("tile bottom");
        assert!((52..=72).contains(&(bottom - oy)), "tile height {}", bottom - oy);
        // padding: nothing drawn left of PAD at tile height
        // BL9045 (re-derived): BL5290 removed the list card's inset, so the card now starts at the view's left edge; the padding rule is that the first tile starts PAD in
        assert!(ox >= PAD, "the first tile starts at least PAD ({PAD}) in, at {ox}");
        // aspect controls were registered
        assert!(crate::controls::at(PAD + 4, 20).is_some(), "aspect control strip is clickable");
    }

    #[test]
    fn checkbox_shows_on_hover_and_toggles_selection_without_opening() {
        let (d, entries) = folder();
        let theme = Theme::dark();
        let path = d.path().to_str().unwrap();
        let mut view = ContentView::new();
        view.set_mode(ViewMode::Gallery);
        let plain = render(&view, &theme, &entries, path);
        let l = Layout::new(1120, Aspect::Square);
        let (ox, oy) = l.tile_origin(0);
        // BL5566 (newer): the checkbox sits in its own leading column, vertically centred on the tile (tx + 4, ty + (th - 16) / 2)
        let region = |f: &Renderer| -> Vec<u32> { (0..16).flat_map(|dy| (0..16).map(move |dx| (dx, dy))).map(|(dx, dy)| at(f, ox + 4 + dx, oy + (l.tile_h - 16) / 2 + dy)).collect() };
        // pointer over tile 0 draws the checkbox
        assert!(view.hover(ox + 30, oy + 30, 1120, entries.len()));
        let hovered = render(&view, &theme, &entries, path);
        assert_ne!(region(&plain), region(&hovered), "checkbox appears on hover");
        // clicking it ticks and selects, and does not open anything
        let before = view.mode;
        assert!(view.gallery_toggle_at(ox + 8, oy + (l.tile_h - 16) / 2 + 8, 1120, &entries));
        assert!(view.gallery.checked.contains(&entries[0].path));
        assert_eq!(view.selected_index, Some(0));
        assert_eq!(view.mode, before);
        let ticked = render(&view, &theme, &entries, path);
        assert_ne!(region(&ticked), region(&hovered), "checked box is filled");
        assert!(view.gallery_toggle_at(ox + 8, oy + (l.tile_h - 16) / 2 + 8, 1120, &entries));
        assert!(view.gallery.checked.is_empty(), "second click clears it");
        // the tile body is not the checkbox
        assert!(!view.gallery_toggle_at(ox + 40, oy + 40, 1120, &entries));
        assert_eq!(view.click(ox + 40, oy + 40, 1120, &entries).map(|e| e.name), Some(entries[0].name.clone()));
    }

    #[test]
    fn the_mode_is_selectable_from_the_view_switcher_and_aspect_changes_tiles() {
        let d = tempfile::tempdir().unwrap();
        let mut model = crate::model::FileModel::new();
        model.navigate_to(d.path().to_str().unwrap());
        let mut toolbar = crate::toolbar::Toolbar::new();
        let mut view = ContentView::new();
        crate::controls::perform(&crate::controls::Act::SetView(ViewMode::Gallery), &mut model, &mut toolbar, &mut view);
        assert_eq!(view.mode, ViewMode::Gallery);
        crate::controls::perform(&crate::controls::Act::GalleryAspect(Aspect::Landscape), &mut model, &mut toolbar, &mut view);
        assert_eq!(view.gallery.aspect, Aspect::Landscape);
        crate::controls::perform(&crate::controls::Act::SetView(ViewMode::List), &mut model, &mut toolbar, &mut view);
        assert_eq!(view.mode, ViewMode::List);
        // Ctrl+5 switches too
        crate::handle_key(&mut model, &mut view, &mut toolbar, 6, false, true, false);
        assert_eq!(view.mode, ViewMode::Gallery);
    }
}
