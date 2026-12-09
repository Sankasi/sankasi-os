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
    /// small card (one row tall) instead of the old two-by-two slab. BL4973: the battery
    /// is two cells wide so the full charging label ("Charging - 1 h 20 min to full")
    /// fits without clipping in every language width.
    pub fn default_size(self) -> (u16, u16) {
        match self {
            Kind::Weather => (2, 1),
            Kind::NowPlaying => (2, 1),
            Kind::Battery => (2, 1),
            Kind::Notes => (2, 2),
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
        let (dc, dr) = kind.default_size();
        (cols.max(1).min(dc.max(2)), rows.max(1).min(dr.max(2)))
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
    /// The default set shipped on first boot (BL4949): a small weather card and the
    /// battery, top-right and clear of the icon columns. No clock, no calendar — the
    /// top bar already shows the time and date.
    pub fn default_set() -> Self {
        Widgets {
            list: vec![
                Widget { kind: Kind::Weather, col: 8, row: 0, cols: 2, rows: 1 },
                Widget { kind: Kind::Battery, col: 8, row: 1, cols: 1, rows: 1 },
            ],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Add `kind` at the first free spot that fits its requested span inside the grid of
    /// `grid_cols` x `grid_rows` cells (scan rows top down). A widget of the same kind is
    /// not added twice; nothing is added when nothing fits inside the bounds.
    pub fn add(&mut self, kind: Kind, cols: u16, rows: u16, grid_cols: u16, grid_rows: u16) -> Option<usize> {
        if self.list.iter().any(|w| w.kind == kind) {
            return None;
        }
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
        let w = Widgets::default_set();
        assert_eq!(w.list.len(), 2, "a small weather card and the battery only");
        assert!(!w.list.iter().any(|x| x.kind.label() == "Clock & Date"));
        assert!(w.list.iter().all(|x| x.col + x.cols <= GC && x.row + x.rows <= GR), "inside the usable bounds");
        assert!(w.list.iter().any(|x| x.kind == Kind::Weather && x.rows == 1), "weather is one small card");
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

    #[test]
    fn bl4949_move_snaps_refuses_overlap_and_stays_in_bounds() {
        let mut w = Widgets::default_set();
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
        let mut w = Widgets::default_set();
        assert!(w.resize(Kind::Weather, 1, 1, GC, GR));
        assert_eq!(w.list.iter().find(|x| x.kind == Kind::Weather).unwrap().cols, 1);
        assert!(!w.resize(Kind::Weather, 5, 5, GC, GR), "spans clamp to the kind's max");
    }

    #[test]
    fn bl4949_remove_and_at_cell() {
        let mut w = Widgets::default_set();
        assert_eq!(w.at_cell(8, 0), Some(Kind::Weather));
        assert!(w.remove(Kind::Weather));
        assert!(!w.remove(Kind::Weather));
        assert_eq!(w.at_cell(8, 0), None);
    }

    #[test]
    fn bl4949_clamp_into_grid_fixes_saved_out_of_bounds() {
        let mut w = Widgets::default_set();
        // a saved layout from a bigger display: off the right and bottom edges
        w.list[0].col = 20;
        w.list[1].row = 30;
        assert!(w.clamp_into_grid(GC, GR));
        assert!(w.list.iter().all(|x| x.col + x.cols <= GC && x.row + x.rows <= GR), "every widget back inside the bounds");
        assert_eq!(w.list.len(), 2, "nothing dropped when the display is big enough");
        // already in bounds: no change
        let mut fine = Widgets::default_set();
        assert!(!fine.clamp_into_grid(GC, GR));
    }

    #[test]
    fn bl4949_compact_packs_top_right_without_overlaps() {
        let mut w = Widgets::default_set();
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
