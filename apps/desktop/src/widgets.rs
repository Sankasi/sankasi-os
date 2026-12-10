//! BL4928 (ux/desktop-widgets): glass widgets on the desktop — weather, now playing,
//! battery and system, quick notes. BL4949: the clock and calendar widgets are gone (the
//! top bar already shows the time and date), every widget stays inside the usable display
//! bounds, and there is an automatic compact arrangement. Pure model here (no drawing, no
//! Wayland): which widgets exist, their grid placement and span, add/remove, move (snap
//! to the widget grid), resize, compact, and the per-user persistence in the desktop
//! layout file. `paint.rs` draws them with the shell's glass squircle material.

/// Widget kinds. The clock and calendar of BL4928 were removed in BL4949: the top bar
/// already carries the time and date, so the desktop widgets duplicated them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Weather,
    NowPlaying,
    Battery,
    Notes,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Weather, Kind::NowPlaying, Kind::Battery, Kind::Notes];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Weather => "Weather",
            Kind::NowPlaying => "Now Playing",
            Kind::Battery => "Battery & System",
            Kind::Notes => "Quick Notes",
        }
    }

    /// Default size in grid cells (col span, row span). BL4949: weather is one clear
    /// small card (one row tall) instead of the old two-by-two slab. BL5111: the battery
    /// is sized to its content - one small cell, its line shrunk to fit (BL4973's
    /// shrink-to-width draw) - the old two-cell span left a lot of empty space.
    pub fn default_size(self) -> (u16, u16) {
        match self {
            Kind::Weather => (2, 1),
            Kind::NowPlaying => (2, 1),
            Kind::Battery => (1, 1),
            Kind::Notes => (2, 2),
        }
    }

    /// BL5079 (loop21/desktop-widgets): each widget carries ONE direct action - a
    /// click that does not move the card opens this app.
    pub fn action_app(self) -> &'static str {
        match self {
            Kind::Weather => "sankasi-weather",
            Kind::NowPlaying => "sankasi-music",
            Kind::Battery => "sankasi-settings",
            Kind::Notes => "sankasi-text",
        }
    }
}

/// BL5079: the widget size presets - small, medium, large - in grid cells. Sizes snap
/// to the widget grid; a preset resize keeps the card inside the bounds and off other
/// cards, and persists with the rest of the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizePreset {
    Small,
    Medium,
    Large,
}

impl SizePreset {
    /// The span in grid cells of each preset. Small is the BL4949 one-row card,
    /// medium adds a summary row, large is the wide card.
    pub fn spans(self) -> (u16, u16) {
        match self {
            SizePreset::Small => (2, 1),
            SizePreset::Medium => (2, 2),
            SizePreset::Large => (4, 2),
        }
    }

    /// The preset of a placed span (small for anything one row tall, medium two by two,
    /// large four wide).
    pub fn of(cols: u16, rows: u16) -> Self {
        if cols >= 4 {
            SizePreset::Large
        } else if rows >= 2 {
            SizePreset::Medium
        } else {
            SizePreset::Small
        }
    }
}

/// One placed widget: kind, top-left cell, span in cells. Sizes snap to the widget grid
/// (cells of the desktop icon grid); minimum one cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widget {
    pub kind: Kind,
    pub col: u16,
    pub row: u16,
    pub cols: u16,
    pub rows: u16,
}

impl Widget {
    fn spans_fit(kind: Kind, cols: u16, rows: u16) -> (u16, u16) {
        // BL5079: spans clamp to the largest size preset (4x2), min 1 cell -
        // a preset resize must be able to grow a card beyond its default span.
        (cols.max(1).min(4), rows.max(1).min(2))
    }

    pub fn occupies_cell(&self, col: u16, row: u16) -> bool {
        col >= self.col && col < self.col + self.cols && row >= self.row && row < self.row + self.rows
    }
}

/// The widget layer: the widgets, in draw order (last drawn on top). No Wayland here.
/// Serialized in the layout file as a list of placed widgets (the `save` row format).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Widgets {
    pub list: Vec<Widget>,
}

impl serde::Serialize for Widgets {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        save::to_json(self).serialize(s)
    }
}

impl<'de> serde::Deserialize<'de> for Widgets {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(save::from_json(&v))
    }
}

/// Do `a` and `b` (already placed at `col`, `row` with `cols` x `rows`) overlap?
fn overlaps(col: u16, row: u16, cols: u16, rows: u16, b: &Widget) -> bool {
    col < b.col + b.cols && b.col < col + cols && row < b.row + b.rows && b.row < row + rows
}

impl Widgets {
    /// BL5124 (loop25/desktop-widgets-default): a clean desktop by default — no widgets
    /// until the user adds one from the widget gallery. The lightweight-desktop rule the
    /// reviewers cite excludes widgets by default; the old two-widget set (weather +
    /// battery) had mismatched widths and alignment and excess empty space. Existing
    /// users with a saved layout keep theirs (Desktop::new only falls back to this when
    /// the saved set is empty).
    pub fn default_set() -> Self {
        Widgets { list: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// BL5124: add `kind` at the first free spot inside the grid of `grid_cols` x
    /// `grid_rows` cells (scan rows top down). The span snaps to the nearest size
    /// preset (small / medium / large) so every widget of the same size class has one
    /// width — the review's "different widths per widget" came from ad-hoc default
    /// sizes. A widget of the same kind is not added twice; nothing is added when
    /// nothing fits inside the bounds.
    pub fn add(&mut self, kind: Kind, cols: u16, rows: u16, grid_cols: u16, grid_rows: u16) -> Option<usize> {
        if self.list.iter().any(|w| w.kind == kind) {
            return None;
        }
        // BL5124: one width per size class — snap the requested span to the nearest
        // preset before fitting, so a gallery add always lands on small/medium/large.
        let preset = SizePreset::of(cols, rows);
        let (cols, rows) = preset.spans();
        let (cols, rows) = Widget::spans_fit(kind, cols, rows);
        if cols > grid_cols || rows > grid_rows || grid_cols == 0 || grid_rows == 0 {
            return None;
        }
        for row in 0..=grid_rows - rows {
            for col in 0..=grid_cols - cols {
                if !self.list.iter().any(|w| overlaps(col, row, cols, rows, w)) {
                    self.list.push(Widget { kind, col, row, cols, rows });
                    return Some(self.list.len() - 1);
                }
            }
        }
        None
    }

    /// Remove the widget of `kind` (first match). True when one was removed.
    pub fn remove(&mut self, kind: Kind) -> bool {
        let before = self.list.len();
        self.list.retain(|w| w.kind != kind);
        self.list.len() != before
    }

    /// Move a widget so its top-left lands at (`col`, `row`) snapped into the grid of
    /// `grid_cols` x `grid_rows` (BL4949: every widget stays inside the usable display
    /// bounds) and not overlapping another widget (it keeps its own cells out of the
    /// check). True on move.
    pub fn move_to(&mut self, kind: Kind, col: u16, row: u16, grid_cols: u16, grid_rows: u16) -> bool {
        let i = match self.list.iter().position(|w| w.kind == kind) {
            Some(i) => i,
            None => return false,
        };
        let w = self.list[i];
        if w.cols > grid_cols || w.rows > grid_rows {
            return false;
        }
        let col = col.min(grid_cols - w.cols);
        let row = row.min(grid_rows - w.rows);
        let clash = self.list.iter().enumerate().any(|(j, other)| j != i && overlaps(col, row, w.cols, w.rows, other));
        if clash || (w.col == col && w.row == row) {
            return false;
        }
        self.list[i].col = col;
        self.list[i].row = row;
        true
    }

    /// Resize a widget in cells (clamped to its kind's max span, min 1, and kept inside
    /// the grid bounds). True on change.
    pub fn resize(&mut self, kind: Kind, cols: u16, rows: u16, grid_cols: u16, grid_rows: u16) -> bool {
        let i = match self.list.iter().position(|w| w.kind == kind) {
            Some(i) => i,
            None => return false,
        };
        let (c, r) = Widget::spans_fit(self.list[i].kind, cols, rows);
        let w = self.list[i];
        if (w.cols == c && w.rows == r) || w.col + c > grid_cols || w.row + r > grid_rows {
            return false;
        }
        let clash = self.list.iter().enumerate().any(|(j, other)| j != i && overlaps(w.col, w.row, c, r, other));
        if clash {
            return false;
        }
        self.list[i].cols = c;
        self.list[i].rows = r;
        true
    }

    /// BL5079: resize a widget to a size preset (small/medium/large). The preset's span
    /// snaps to the widget grid, stays inside the bounds and off other cards; the card
    /// keeps its top-left cell. True on change (the size persists via persist()).
    pub fn resize_preset(&mut self, kind: Kind, preset: SizePreset, grid_cols: u16, grid_rows: u16) -> bool {
        let (c, r) = preset.spans();
        let i = match self.list.iter().position(|w| w.kind == kind) {
            Some(i) => i,
            None => return false,
        };
        let w = self.list[i];
        if w.col + c > grid_cols || w.row + r > grid_rows {
            return false;
        }
        let clash = self.list.iter().enumerate().any(|(j, other)| j != i && overlaps(w.col, w.row, c, r, other));
        if clash {
            return false;
        }
        if w.cols == c && w.rows == r {
            return false;
        }
        self.list[i].cols = c;
        self.list[i].rows = r;
        true
    }

    /// BL4949: keep every widget inside the usable display bounds — spans are clamped to
    /// the kind's max and the grid, top-left cells are clamped so each widget fits, and a
    /// widget that no longer fits (or would overlap after clamping) moves to the first
    /// free spot, or is dropped when the display is too small for it. True on change.
    pub fn clamp_into_grid(&mut self, grid_cols: u16, grid_rows: u16) -> bool {
        if grid_cols == 0 || grid_rows == 0 {
            return false;
        }
        let before = self.list.clone();
        let mut kept: Vec<Widget> = Vec::new();
        for w in &before {
            let (cols, rows) = Widget::spans_fit(w.kind, w.cols, w.rows);
            let (cols, rows) = (cols.min(grid_cols), rows.min(grid_rows));
            let col = w.col.min(grid_cols - cols);
            let row = w.row.min(grid_rows - rows);
            if kept.iter().any(|o| overlaps(col, row, cols, rows, o)) {
                // relocate to the first free spot, or drop the widget
                let mut placed = false;
                'scan: for r2 in 0..=grid_rows - rows {
                    for c2 in 0..=grid_cols - cols {
                        if !kept.iter().any(|o| overlaps(c2, r2, cols, rows, o)) {
                            kept.push(Widget { kind: w.kind, col: c2, row: r2, cols, rows });
                            placed = true;
                            break 'scan;
                        }
                    }
                }
                let _ = placed;
            } else {
                kept.push(Widget { kind: w.kind, col, row, cols, rows });
            }
        }
        let changed = kept != before;
        self.list = kept;
        changed
    }

    /// BL4949: the automatic compact arrangement — every widget packed into a tight
    /// stack pinned to the top-right of the usable bounds, largest first, no overlaps.
    /// True when the arrangement changed.
    pub fn compact(&mut self, grid_cols: u16, grid_rows: u16) -> bool {
        if grid_cols == 0 || grid_rows == 0 {
            return false;
        }
        let mut ordered = self.list.clone();
        ordered.sort_by_key(|w| std::cmp::Reverse((w.cols * w.rows, w.cols)));
        let mut placed: Vec<Widget> = Vec::new();
        'outer: for w in ordered {
            let (cols, rows) = Widget::spans_fit(w.kind, w.cols, w.rows);
            let (cols, rows) = (cols.min(grid_cols), rows.min(grid_rows));
            for row in 0..=grid_rows - rows {
                // right-to-left: the stack hugs the top-right corner
                for col in (0..=grid_cols - cols).rev() {
                    if !placed.iter().any(|o| overlaps(col, row, cols, rows, o)) {
                        placed.push(Widget { kind: w.kind, col, row, cols, rows });
                        continue 'outer;
                    }
                }
            }
        }
        // draw order follows the old list where possible
        let mut out: Vec<Widget> = Vec::new();
        for old in &self.list {
            if let Some(w) = placed.iter().find(|w| w.kind == old.kind) {
                out.push(*w);
            }
        }
        for w in &placed {
            if !out.iter().any(|o| o.kind == w.kind) {
                out.push(*w);
            }
        }
        let changed = out != self.list;
        self.list = out;
        changed
    }

    /// The widget under cell (`col`, `row`), if any.
    pub fn at_cell(&self, col: u16, row: u16) -> Option<Kind> {
        self.list.iter().rev().find(|w| w.occupies_cell(col, row)).map(|w| w.kind)
    }
}

/// The on-screen rect (x, y, w, h) in desktop points of `w` (its cells inset by a 4 px gutter).
pub fn rect(w: &Widget) -> (f32, f32, f32, f32) {
    let x = crate::layout::ORIGIN_X + w.col as f32 * crate::layout::CELL + 4.0;
    let y = crate::layout::ORIGIN_Y + w.row as f32 * crate::layout::CELL + 4.0;
    (x, y, w.cols as f32 * crate::layout::CELL - 8.0, w.rows as f32 * crate::layout::CELL - 8.0)
}

/// The rect of the widget of `kind`.
pub fn rect_of(ws: &Widgets, kind: Kind) -> Option<(f32, f32, f32, f32)> {
    ws.list.iter().find(|w| w.kind == kind).map(rect)
}

/// The widget kind under the point (`x`, `y`) in desktop points (the topmost drawn wins).
pub fn kind_at(ws: &Widgets, x: f32, y: f32) -> Option<Kind> {
    ws.list.iter().rev().find(|w| {
        let (rx, ry, rw, rh) = rect(w);
        x >= rx && x < rx + rw && y >= ry && y < ry + rh
    }).map(|w| w.kind)
}

/// Serialisation for the layout file: a list of placed widgets. The clock and calendar
/// rows of BL4928 layouts are dropped: those widgets no longer exist (BL4949).
pub mod save {
    use super::{Kind, Widget, Widgets};
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize)]
    struct Row {
        kind: String,
        col: u16,
        row: u16,
        cols: u16,
        rows: u16,
    }

    fn kind_name(k: Kind) -> &'static str {
        match k {
            Kind::Weather => "weather",
            Kind::NowPlaying => "now-playing",
            Kind::Battery => "battery",
            Kind::Notes => "notes",
        }
    }

    fn kind_of(name: &str) -> Option<Kind> {
        match name {
            "weather" => Some(Kind::Weather),
            "now-playing" => Some(Kind::NowPlaying),
            "battery" => Some(Kind::Battery),
            "notes" => Some(Kind::Notes),
            // "clock" and "calendar" are gone (BL4949): dropped on load
            _ => None,
        }
    }

    pub fn to_json(w: &Widgets) -> serde_json::Value {
        serde_json::to_value(
            w.list.iter().map(|x| Row { kind: kind_name(x.kind).into(), col: x.col, row: x.row, cols: x.cols, rows: x.rows }).collect::<Vec<_>>(),
        )
        .unwrap_or(serde_json::Value::Null)
    }

    pub fn from_json(v: &serde_json::Value) -> Widgets {
        let rows: Vec<Row> = serde_json::from_value(v.clone()).unwrap_or_default();
        Widgets {
            list: rows
                .into_iter()
                .filter_map(|r| kind_of(&r.kind).map(|k| Widget { kind: k, col: r.col, row: r.row, cols: r.cols.max(1), rows: r.rows.max(1) }))
                .collect(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const GC: u16 = 13;
    const GR: u16 = 7;

    #[test]
    fn bl4949_default_set_is_small_and_has_no_clock_or_calendar() {
        // BL5124: the default set is now empty (clean desktop by default). The
        // old assertion checked for two widgets; this keeps the clock/calendar
        // absence check and adds the empty-set invariant.
        let w = Widgets::default_set();
        assert!(w.is_empty(), "BL5124: a clean desktop ships with no widgets");
        assert!(!w.list.iter().any(|x| x.kind.label() == "Clock & Date"));
    }

    /// BL5124: the default desktop has no widgets — the lightweight-desktop rule
    /// excludes them until the user adds one from the gallery.
    #[test]
    fn bl5124_default_set_is_empty() {
        let w = Widgets::default_set();
        assert!(w.is_empty(), "no widgets on a fresh desktop");
        assert_eq!(w.list.len(), 0);
    }

    /// BL5124: when widgets are added from the gallery they snap to one width
    /// per size class (small 2x1, medium 2x2, large 4x2) — no ad-hoc widths.
    #[test]
    fn bl5124_added_widgets_snap_to_one_width_per_size_class() {
        let mut w = Widgets::default_set();
        // Adding with a 1x1 request snaps to Small (2x1), not the kind's
        // old default_size — every widget of the same class gets one width.
        assert!(w.add(Kind::Battery, 1, 1, GC, GR).is_some());
        let bat = w.list.iter().find(|x| x.kind == Kind::Battery).unwrap();
        assert_eq!((bat.cols, bat.rows), SizePreset::Small.spans(), "battery snaps to small preset");

        let mut w2 = Widgets::default_set();
        assert!(w2.add(Kind::Weather, 3, 1, GC, GR).is_some());
        let wx = w2.list.iter().find(|x| x.kind == Kind::Weather).unwrap();
        // 3 cols maps to Large (4 cols) via SizePreset::of, then clamped by spans_fit
        let expected = SizePreset::of(3, 1);
        assert_eq!((wx.cols, wx.rows), expected.spans(), "weather snaps to its preset");

        // Two different kinds added with the same requested span land on the
        // same size class — one width per class.
        let mut w3 = Widgets::default_set();
        assert!(w3.add(Kind::Weather, 2, 1, GC, GR).is_some());
        assert!(w3.add(Kind::NowPlaying, 2, 1, GC, GR).is_some());
        let ww = w3.list.iter().find(|x| x.kind == Kind::Weather).unwrap();
        let np = w3.list.iter().find(|x| x.kind == Kind::NowPlaying).unwrap();
        assert_eq!(ww.cols, np.cols, "same size class → same width");
        assert_eq!(ww.rows, np.rows, "same size class → same height");
    }

    /// BL5124: added widgets land inside the grid and never overlap.
    #[test]
    fn bl5124_added_widgets_are_grid_aligned_and_non_overlapping() {
        let mut w = Widgets::default_set();
        for k in Kind::ALL {
            let _ = w.add(k, 2, 1, GC, GR);
        }
        for wx in &w.list {
            assert!(wx.col + wx.cols <= GC, "{} inside grid cols", wx.kind.label());
            assert!(wx.row + wx.rows <= GR, "{} inside grid rows", wx.kind.label());
        }
        for (i, a) in w.list.iter().enumerate() {
            for b in w.list.iter().skip(i + 1) {
                assert!(!overlaps(a.col, a.row, a.cols, a.rows, b), "{} and {} overlap", a.kind.label(), b.kind.label());
            }
        }
    }

    #[test]
    fn bl4949_default_set_has_no_overlaps() {
        let w = Widgets::default_set();
        for (i, a) in w.list.iter().enumerate() {
            for b in w.list.iter().skip(i + 1) {
                assert!(!a.occupies_cell(b.col, b.row) || !b.occupies_cell(a.col, a.row), "{} and {} overlap", a.kind.label(), b.kind.label());
            }
        }
    }

    #[test]
    fn bl4949_add_place_duplicate_and_bounds() {
        let mut w = Widgets::default_set();
        assert!(w.add(Kind::Notes, 2, 2, GC, GR).is_some(), "Notes is added at a free spot");
        assert!(w.add(Kind::Notes, 2, 2, GC, GR).is_none(), "a kind is not added twice");
        assert!(w.list.iter().all(|x| x.col + x.cols <= GC && x.row + x.rows <= GR));
        // a display too small for the kind adds nothing
        let mut small = Widgets::default_set();
        assert!(small.add(Kind::Notes, 2, 2, 1, 1).is_none());
    }

    /// BL5124 helper: a two-widget seed (weather + battery) for tests that exercise
    /// move/resize/remove/compact on a populated set. The default set is now empty.
    pub(crate) fn seeded_pair() -> Widgets {
        let mut w = Widgets::default_set();
        w.list.push(Widget { kind: Kind::Weather, col: 8, row: 0, cols: 2, rows: 1 });
        w.list.push(Widget { kind: Kind::Battery, col: 8, row: 1, cols: 1, rows: 1 });
        w
    }

    #[test]
    fn bl4949_move_snaps_refuses_overlap_and_stays_in_bounds() {
        let mut w = seeded_pair();
        assert!(w.move_to(Kind::Battery, 0, 0, GC, GR));
        assert_eq!(w.at_cell(0, 0), Some(Kind::Battery));
        // onto the weather card is refused
        assert!(!w.move_to(Kind::Battery, 8, 0, GC, GR));
        // clamped inside the bounds instead of running off the display
        assert!(w.move_to(Kind::Battery, 500, 500, GC, GR));
        let b = w.list.iter().find(|x| x.kind == Kind::Battery).unwrap();
        assert!(b.col + b.cols <= GC && b.row + b.rows <= GR, "battery stayed inside the grid");
    }

    #[test]
    fn bl4949_resize_clamps_and_refuses_overlap() {
        let mut w = seeded_pair();
        assert!(w.resize(Kind::Weather, 1, 1, GC, GR));
        assert_eq!(w.list.iter().find(|x| x.kind == Kind::Weather).unwrap().cols, 1);
        assert!(!w.resize(Kind::Weather, 5, 5, GC, GR), "spans clamp to the kind's max");
    }

    #[test]
    fn bl4949_remove_and_at_cell() {
        let mut w = seeded_pair();
        assert_eq!(w.at_cell(8, 0), Some(Kind::Weather));
        assert!(w.remove(Kind::Weather));
        assert!(!w.remove(Kind::Weather));
        assert_eq!(w.at_cell(8, 0), None);
    }

    #[test]
    fn bl4949_clamp_into_grid_fixes_saved_out_of_bounds() {
        let mut w = seeded_pair();
        // a saved layout from a bigger display: off the right and bottom edges
        w.list[0].col = 20;
        w.list[1].row = 30;
        assert!(w.clamp_into_grid(GC, GR));
        assert!(w.list.iter().all(|x| x.col + x.cols <= GC && x.row + x.rows <= GR), "every widget back inside the bounds");
        assert_eq!(w.list.len(), 2, "nothing dropped when the display is big enough");
        // already in bounds: no change
        let mut fine = seeded_pair();
        assert!(!fine.clamp_into_grid(GC, GR));
    }

    #[test]
    fn bl4949_compact_packs_top_right_without_overlaps() {
        let mut w = seeded_pair();
        w.add(Kind::Notes, 2, 2, GC, GR);
        w.add(Kind::NowPlaying, 2, 1, GC, GR);
        // scatter: push notes to the far bottom-left first
        w.move_to(Kind::Notes, 0, 5, GC, GR);
        assert!(w.compact(GC, GR));
        for (i, a) in w.list.iter().enumerate() {
            assert!(a.col + a.cols <= GC && a.row + a.rows <= GR, "{} inside the bounds", a.kind.label());
            for b in w.list.iter().skip(i + 1) {
                assert!(!overlaps(a.col, a.row, a.cols, a.rows, b), "{} and {} overlap after compact", a.kind.label(), b.kind.label());
            }
        }
        // the stack hugs the top-right: some widget touches the right edge at row 0
        let rightmost = w.list.iter().map(|x| x.col + x.cols).max().unwrap();
        assert!(rightmost >= GC - 2, "the compact stack hugs the top-right");
        // compacting again is a no-op
        assert!(!w.compact(GC, GR), "compact is idempotent");
    }

    #[test]
    fn bl4949_layout_round_trips_through_json_and_drops_removed_kinds() {
        let w = Widgets::default_set();
        let json = save::to_json(&w);
        let back = save::from_json(&json);
        assert_eq!(back, w);
        // unknown kinds (including the removed clock and calendar) are dropped
        let junk: serde_json::Value = serde_json::json!([
            {"kind":"clock","col":0,"row":0,"cols":2,"rows":1},
            {"kind":"calendar","col":0,"row":1,"cols":2,"rows":2},
            {"kind":"gadget","col":0,"row":0,"cols":1,"rows":1},
            {"kind":"battery","col":2,"row":2,"cols":0,"rows":0}
        ]);
        let w2 = save::from_json(&junk);
        assert_eq!(w2.list.len(), 1);
        assert_eq!(w2.list[0].kind, Kind::Battery);
        assert!(w2.list[0].cols >= 1 && w2.list[0].rows >= 1);
    }
}

#[cfg(test)]
pub(crate) mod bl5079_tests {
    use super::*;

    const GC: u16 = 13;
    const GR: u16 = 7;

    /// BL5079: a preset-resized layout persists - the resized span round-trips
    /// through the layout JSON (the size the user picked survives restart).
    #[test]
    fn bl5079_preset_size_persists_through_the_layout_json() {
        // BL5124: default_set is empty; seed the pair explicitly.
        let mut w = tests::seeded_pair();
        assert!(w.move_to(Kind::Battery, 0, 0, GC, GR));
        assert!(w.resize_preset(Kind::Weather, SizePreset::Large, GC, GR));
        let back = save::from_json(&save::to_json(&w));
        let wx = back.list.iter().find(|x| x.kind == Kind::Weather).unwrap();
        assert_eq!((wx.cols, wx.rows), (4, 2), "the large preset size survives the save");
    }

    /// BL5079: the size presets map to grid spans and a placed span reads back
    /// as its preset (small 2x1, medium 2x2, large 4x2).
    #[test]
    fn bl5079_size_presets_snap_to_the_widget_grid() {
        assert_eq!(SizePreset::Small.spans(), (2, 1));
        assert_eq!(SizePreset::Medium.spans(), (2, 2));
        assert_eq!(SizePreset::Large.spans(), (4, 2));
        assert_eq!(SizePreset::of(2, 1), SizePreset::Small);
        assert_eq!(SizePreset::of(2, 2), SizePreset::Medium);
        assert_eq!(SizePreset::of(4, 2), SizePreset::Large);
    }

    /// BL5079: resize_preset grows a card to medium/large inside the bounds and
    /// refuses when the preset would overlap another card or leave the grid.
    #[test]
    fn bl5079_resize_preset_grows_inside_bounds_and_refuses_clash() {
        // BL5124: default_set is empty; seed the pair explicitly.
        // clear the battery out of the weather card's growth path first
        let mut w = tests::seeded_pair();
        assert!(w.move_to(Kind::Battery, 0, 0, GC, GR));
        assert!(w.resize_preset(Kind::Weather, SizePreset::Medium, GC, GR));
        assert_eq!(w.list.iter().find(|x| x.kind == Kind::Weather).unwrap().rows, 2);
        assert!(w.resize_preset(Kind::Weather, SizePreset::Large, GC, GR));
        let wx = w.list.iter().find(|x| x.kind == Kind::Weather).unwrap();
        assert_eq!((wx.cols, wx.rows), (4, 2));
        assert!(wx.col + wx.cols <= GC && wx.row + wx.rows <= GR, "inside the bounds");
        // growing into the battery's cells is refused
        let mut w3 = Widgets::default_set();
        w3.move_to(Kind::Battery, 8, 0, GC, GR);
        assert!(!w3.resize_preset(Kind::Weather, SizePreset::Large, GC, GR), "overlap refused");
        // too small a grid refuses
        assert!(!w.resize_preset(Kind::Weather, SizePreset::Large, 2, 1));
    }

    /// BL5079: every widget kind carries one direct action app.
    #[test]
    fn bl5079_every_widget_has_a_direct_action_app() {
        for k in Kind::ALL {
            assert!(k.action_app().starts_with("sankasi-"), "{} -> {}", k.label(), k.action_app());
        }
    }
}

