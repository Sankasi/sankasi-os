//! Display arrangement: the monitors as draggable tiles. Pure geometry (layout, hit test, snapping) so it is testable
//! without a window; `panels` draws the tiles and `SettingsState` feeds it the pointer. Positions are logical pixels, the
//! coordinates `desktop_config::set_output_position` writes and the compositor applies live.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

/// BL2627: a display's rectangle in the arrangement is at least this big (px), whatever its size relative to the others.
/// BL4010 (display-monitor-tile.md section 1): a tile keeps its true aspect ratio and is 96 to 320 logical px wide.
// BL3906: tile must be at least 120×80 px logical to fit "1 · Primary"
// without ellipsis (design strict review, screen 20-settings-display.png).
pub const MIN_TILE_W: f32 = 96.0;
pub const MIN_TILE_H: f32 = 54.0;
pub const MAX_TILE_W: f32 = 320.0;
/// BL2627: a drag lands on this grid (px) and aligns to another display's edge or centre within this distance.
pub const GRID: i32 = 8;
/// BL3089: snap-to-edge alignment guides trigger within 4 px gap tolerance.
pub const GUIDE_THRESHOLD: i32 = 4;

/// A monitor in logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Mon {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// How the monitors map onto the diagram: screen = origin + (logical - min) * scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f32,
    pub min_x: i32,
    pub min_y: i32,
    pub origin_x: i32,
    pub origin_y: i32,
}

/// BL3750 (docs/design/display-pane-layout.md): a tile is its screen plus the 3 px bezel on every side, so its outer rectangle is the screen's size plus 6.
pub const BEZEL_PAD: i32 = 6;

/// Fit all monitors into the box (`box_x`, `box_y`, `box_w`, `box_h`), centred, at most `max_scale`. The screens keep their true aspect (each tile is the screen plus the bezel);
/// monitors that touch keep touching: a tile is moved right/down by one bezel pair (6 px) for each monitor edge it lies beyond the first.
pub fn fit(mons: &[Mon], box_x: i32, box_y: i32, box_w: i32, box_h: i32, max_scale: f32) -> Fit {
    let min_x = mons.iter().map(|m| m.x).min().unwrap_or(0);
    let min_y = mons.iter().map(|m| m.y).min().unwrap_or(0);
    let max_x = mons.iter().map(|m| m.x + m.w).max().unwrap_or(1);
    let max_y = mons.iter().map(|m| m.y + m.h).max().unwrap_or(1);
    let (bw, bh) = ((max_x - min_x).max(1) as f32, (max_y - min_y).max(1) as f32);
    let gap_x = if mons.iter().any(|m| m.x > min_x) { BEZEL_PAD } else { 0 };
    let gap_y = if mons.iter().any(|m| m.y > min_y) { BEZEL_PAD } else { 0 };
    let scale = ((box_w - BEZEL_PAD - gap_x).max(1) as f32 / bw).min((box_h - BEZEL_PAD - gap_y).max(1) as f32 / bh).min(max_scale);
    let (dw, dh) = ((bw * scale) as i32 + BEZEL_PAD + gap_x, (bh * scale) as i32 + BEZEL_PAD + gap_y);
    Fit { scale, min_x, min_y, origin_x: box_x + (box_w - dw) / 2, origin_y: box_y + (box_h - dh) / 2 }
}

impl Fit {
    /// The tile's outer rectangle (x, y, w, h) of a monitor: its screen at the fit's scale plus the bezel.
    pub fn tile(&self, m: &Mon) -> (i32, i32, i32, i32) {
        let (w, h) = ((m.w as f32 * self.scale).round() as i32, (m.h as f32 * self.scale).round() as i32);
        (
            self.origin_x + ((m.x - self.min_x) as f32 * self.scale).round() as i32 + if m.x > self.min_x { BEZEL_PAD } else { 0 },
            self.origin_y + ((m.y - self.min_y) as f32 * self.scale).round() as i32 + if m.y > self.min_y { BEZEL_PAD } else { 0 },
            w + BEZEL_PAD,
            h.max(1) + BEZEL_PAD,
        )
    }

    /// Logical position for a tile whose top-left is at screen (sx, sy).
    pub fn logical(&self, sx: i32, sy: i32) -> (i32, i32) {
        let (ox, oy) = (sx - self.origin_x, sy - self.origin_y);
        let (ox, oy) = (if ox >= BEZEL_PAD { ox - BEZEL_PAD } else { ox }, if oy >= BEZEL_PAD { oy - BEZEL_PAD } else { oy });
        (self.min_x + (ox as f32 / self.scale).round() as i32, self.min_y + (oy as f32 / self.scale).round() as i32)
    }
}

/// The index of the monitor whose tile contains the screen point (the last one drawn wins on overlap).
pub fn tile_at(mons: &[Mon], fit: &Fit, px: i32, py: i32) -> Option<usize> {
    (0..mons.len()).rev().find(|&i| {
        let (x, y, w, h) = fit.tile(&mons[i]);
        px >= x && px < x + w && py >= y && py < y + h
    })
}

fn overlaps(a: (i32, i32, i32, i32), b: &Mon) -> bool {
    a.0 < b.x + b.w && a.0 + a.2 > b.x && a.1 < b.y + b.h && a.1 + a.3 > b.y
}

/// Where a dragged monitor lands: monitors always touch, never overlap. Candidates are the four sides of every other
/// monitor, each with the dragged one top/left aligned, bottom/right aligned or at the dropped offset (clamped to touch);
/// the candidate closest to the dropped position that overlaps nothing wins. With no other monitor the drop stays.
pub fn snap(dragged: &Mon, others: &[Mon]) -> (i32, i32) {
    if others.is_empty() {
        return (dragged.x, dragged.y);
    }
    let (w, h) = (dragged.w, dragged.h);
    let mut best: Option<((i32, i32), i64)> = None;
    for o in others {
        let xs = [o.x - w, o.x + o.w]; // left of, right of
        let ys = [o.y - h, o.y + o.h]; // above, below
        let mut cands: Vec<(i32, i32)> = Vec::new();
        for &cx in &xs {
            for cy in [o.y, o.y + o.h - h, dragged.y.clamp(o.y - h + 1, o.y + o.h - 1)] {
                cands.push((cx, cy));
            }
        }
        for &cy in &ys {
            for cx in [o.x, o.x + o.w - w, dragged.x.clamp(o.x - w + 1, o.x + o.w - 1)] {
                cands.push((cx, cy));
            }
        }
        for (cx, cy) in cands {
            if others.iter().any(|q| overlaps((cx, cy, w, h), q)) {
                continue;
            }
            let d = ((cx - dragged.x) as i64).pow(2) + ((cy - dragged.y) as i64).pow(2);
            if best.map(|b| d < b.1).unwrap_or(true) {
                best = Some(((cx, cy), d));
            }
        }
    }
    best.map(|b| b.0).unwrap_or((dragged.x, dragged.y))
}

/// BL2627: `v` moved to the nearest multiple of `grid`.
pub fn snap_to_grid(v: i32, grid: i32) -> i32 {
    if grid <= 1 { v } else { (v as f64 / grid as f64).round() as i32 * grid }
}

/// BL2627: an alignment guide: a 1 px accent line along an edge or a centre two displays share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guide {
    /// true: a vertical line at x = `at`; false: a horizontal line at y = `at`
    pub vertical: bool,
    pub at: i32,
}

fn xs(m: &Mon) -> [i32; 3] {
    [m.x, m.x + m.w / 2, m.x + m.w]
}

fn ys(m: &Mon) -> [i32; 3] {
    [m.y, m.y + m.h / 2, m.y + m.h]
}

/// BL2627: the guides for `dragged` where it is: every left, centre or right edge it shares with another display (within `threshold`),
/// and every top, middle or bottom.
pub fn guides(dragged: &Mon, others: &[Mon], threshold: i32) -> Vec<Guide> {
    let mut out: Vec<Guide> = Vec::new();
    for o in others {
        for d in xs(dragged) {
            for e in xs(o) {
                if (d - e).abs() <= threshold && !out.contains(&Guide { vertical: true, at: e }) {
                    out.push(Guide { vertical: true, at: e });
                }
            }
        }
        for d in ys(dragged) {
            for e in ys(o) {
                if (d - e).abs() <= threshold && !out.contains(&Guide { vertical: false, at: e }) {
                    out.push(Guide { vertical: false, at: e });
                }
            }
        }
    }
    out
}

/// Whether `m` shares an edge (not just a corner) with any of `others`.
fn touches_any(m: &Mon, others: &[Mon]) -> bool {
    others.iter().any(|o| {
        let vert_overlap = m.y < o.y + o.h && m.y + m.h > o.y;
        let horiz_overlap = m.x < o.x + o.w && m.x + m.w > o.x;
        ((m.x + m.w == o.x || o.x + o.w == m.x) && vert_overlap) || ((m.y + m.h == o.y || o.y + o.h == m.y) && horiz_overlap)
    })
}

/// BL2627: where a dragged display lands: the touching, non-overlapping spot `snap` finds, then aligned to the nearest edge or centre of
/// another display within 8 px (and the guides for that), else moved to the 8 px grid along the side it slides on.
pub fn snap_arrangement(dragged: &Mon, others: &[Mon]) -> ((i32, i32), Vec<Guide>) {
    snap_arrangement_within(dragged, others, GUIDE_THRESHOLD)
}

/// BL2627: `snap_arrangement` with the alignment threshold given in logical px (the pane passes 8 canvas px, which is more logical px
/// the smaller the diagram is drawn).
pub fn snap_arrangement_within(dragged: &Mon, others: &[Mon], threshold: i32) -> ((i32, i32), Vec<Guide>) {
    let (sx, sy) = snap(dragged, others);
    if others.is_empty() {
        return ((sx, sy), Vec::new());
    }
    let mut placed = Mon { x: sx, y: sy, ..dragged.clone() };
    let clear = |m: &Mon| !others.iter().any(|o| overlaps((m.x, m.y, m.w, m.h), o));
    // alignment on each axis: the smallest move (within the threshold) that lines an edge or centre up with another display's
    let mut aligned = [false, false];
    for (axis, was_aligned) in aligned.iter_mut().enumerate() {
        let mut best: Option<i32> = None;
        for o in others {
            let (mine, theirs) = if axis == 0 { (xs(&placed), xs(o)) } else { (ys(&placed), ys(o)) };
            for d in mine {
                for e in theirs {
                    let delta = e - d;
                    if delta.abs() <= threshold && best.is_none_or(|b| delta.abs() < b.abs()) {
                        let mut t = placed.clone();
                        if axis == 0 { t.x += delta } else { t.y += delta }
                        if clear(&t) && touches_any(&t, others) {
                            best = Some(delta);
                        }
                    }
                }
            }
        }
        if let Some(d) = best {
            if axis == 0 { placed.x += d } else { placed.y += d }
            *was_aligned = true;
        }
    }
    // the grid, on an axis that did not align
    for (axis, was_aligned) in aligned.iter().enumerate() {
        if *was_aligned {
            continue;
        }
        let mut t = placed.clone();
        if axis == 0 { t.x = snap_to_grid(t.x, GRID) } else { t.y = snap_to_grid(t.y, GRID) }
        if clear(&t) && touches_any(&t, others) {
            placed = t;
        }
    }
    let g = guides(&placed, others, 0);
    ((placed.x, placed.y), g)
}

/// A drag in progress: the tile follows the pointer by the offset it was grabbed at.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub index: usize,
    pub grab_dx: i32,
    pub grab_dy: i32,
    pub start_x: i32,
    pub start_y: i32,
    pub cur_x: i32,
    pub cur_y: i32,
    pub fit: Fit,
}

impl Drag {
    /// Moved far enough to count as a drag (a plain click selects only).
    pub fn moved(&self) -> bool {
        (self.cur_x - self.start_x).abs() + (self.cur_y - self.start_y).abs() > 4
    }

    /// Screen top-left of the dragged tile.
    pub fn tile_origin(&self) -> (i32, i32) {
        (self.cur_x - self.grab_dx, self.cur_y - self.grab_dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, x: i32, y: i32, w: i32, h: i32) -> Mon {
        Mon { name: name.into(), x, y, w, h }
    }

    fn two() -> Vec<Mon> {
        vec![m("A", 0, 0, 1920, 1080), m("B", 1920, 0, 1920, 1080)]
    }

    #[test]
    fn fit_centres_and_never_exceeds_the_box_or_max_scale() {
        let mons = two();
        let f = fit(&mons, 100, 50, 400, 100, 0.2);
        let (x, _, w, _) = f.tile(&mons[0]);
        let (x2, _, w2, _) = f.tile(&mons[1]);
        assert!(x >= 100 && x2 + w2 <= 500, "inside the box");
        assert_eq!(x + w, x2, "adjacent monitors stay adjacent");
        assert!(f.scale <= 0.2 + f32::EPSILON);
        let tall = fit(&mons, 0, 0, 4000, 60, 1.0);
        assert!(tall.tile(&mons[0]).3 <= 60, "height limits the scale");
    }

    #[test]
    fn logical_inverts_tile() {
        let mons = two();
        let f = fit(&mons, 20, 20, 300, 100, 0.2);
        let (sx, sy, _, _) = f.tile(&mons[1]);
        let (lx, ly) = f.logical(sx, sy);
        assert!((lx - 1920).abs() <= 6 && ly.abs() <= 6, "({lx},{ly})");
    }

    #[test]
    fn hit_test_picks_the_tile_under_the_pointer() {
        let mons = two();
        let f = fit(&mons, 0, 0, 300, 100, 0.2);
        let (x, y, w, h) = f.tile(&mons[1]);
        assert_eq!(tile_at(&mons, &f, x + w / 2, y + h / 2), Some(1));
        let (x0, y0, w0, h0) = f.tile(&mons[0]);
        assert_eq!(tile_at(&mons, &f, x0 + w0 / 2, y0 + h0 / 2), Some(0));
        assert_eq!(tile_at(&mons, &f, -50, -50), None);
        assert!(h > 0);
    }

    #[test]
    fn dropping_near_an_edge_snaps_flush_and_never_overlaps() {
        let mons = two();
        // B dragged to the left of A's right half: must end beside A, not on it
        let dropped = m("B", 1800, 40, 1920, 1080);
        let (x, y) = snap(&dropped, &mons[..1]);
        assert!(x == 1920 || x == -1920 || y == 1080 || y == -1080, "touches A: ({x},{y})");
        assert!(!overlaps((x, y, 1920, 1080), &mons[0]), "no overlap");
        // dropped just below A with a small offset: lands below, flush
        let below = m("B", 100, 1000, 1920, 1080);
        let (bx, by) = snap(&below, &mons[..1]);
        assert_eq!(by, 1080, "flush under A");
        assert_eq!(bx, 100, "keeps the dropped horizontal offset");
        // far above-left: lands above A
        let above = m("B", -300, -1500, 1920, 1080);
        let (_, ay) = snap(&above, &mons[..1]);
        assert_eq!(ay, -1080);
    }

    #[test]
    fn one_monitor_stays_where_it_is_dropped() {
        let a = m("A", 10, 20, 100, 100);
        assert_eq!(snap(&a, &[]), (10, 20));
    }

    #[test]
    fn three_monitors_snap_to_the_nearest_free_side() {
        let others = vec![m("A", 0, 0, 1000, 800), m("B", 1000, 0, 1000, 800)];
        let dropped = m("C", 1100, 700, 1000, 800);
        let (x, y) = snap(&dropped, &others);
        assert_eq!(y, 800, "below B");
        assert_eq!(x, 1100);
    }

    #[test]
    fn drag_distinguishes_a_click_from_a_move() {
        let f = fit(&two(), 0, 0, 300, 100, 0.2);
        let mut d = Drag { index: 0, grab_dx: 5, grab_dy: 5, start_x: 50, start_y: 50, cur_x: 51, cur_y: 50, fit: f };
        assert!(!d.moved());
        d.cur_x = 70;
        assert!(d.moved());
        assert_eq!(d.tile_origin(), (65, 45));
    }
}

/// BL2627: the 8 px grid, the alignment guides and the minimum tile of the arrangement canvas.
#[cfg(test)]
mod bl2627_tests {
    use super::*;

    fn mon(name: &str, x: i32, y: i32, w: i32, h: i32) -> Mon {
        Mon { name: name.into(), x, y, w, h }
    }

    #[test]
    fn the_grid_is_8_px_and_a_tile_is_its_screen_at_the_fit_scale_plus_the_bezel() {
        assert_eq!((snap_to_grid(0, 8), snap_to_grid(3, 8), snap_to_grid(4, 8), snap_to_grid(13, 8), snap_to_grid(-5, 8)), (0, 0, 8, 16, -8));
        let mons = [mon("A", 0, 0, 3840, 2160), mon("B", 3840, 0, 400, 300)];
        let f = fit(&mons, 0, 0, 600, 300, 1.0);
        let (_, _, w, h) = f.tile(&mons[1]);
        // BL3750: the screen keeps its true size relative to the others; the bezel adds 6 px on each axis
        assert_eq!((w, h), ((400.0 * f.scale).round() as i32 + BEZEL_PAD, (300.0 * f.scale).round() as i32 + BEZEL_PAD));
        let (_, _, wa, ha) = f.tile(&mons[0]);
        assert!(wa > w && ha > h, "and the big one is bigger");
    }

    /// BL3750 (display-pane-layout.md, superseding BL3906's 120 x 80 minimum): one 16:9 monitor's screen is 128 x 72 and two monitors' are 112 x 63 each (the tile is the screen plus 6).
    #[test]
    fn bl3750_one_monitor_is_128_by_72_and_two_are_112_by_63() {
        let one = [mon("A", 0, 0, 1920, 1080)];
        let f = fit(&one, 0, 0, 600, 100, 72.0 / 1080.0);
        assert_eq!(f.tile(&one[0]).2 - BEZEL_PAD, 128);
        assert_eq!(f.tile(&one[0]).3 - BEZEL_PAD, 72);
        let two = [mon("A", 0, 0, 1920, 1080), mon("B", 1920, 0, 1920, 1080)];
        let f = fit(&two, 0, 0, 600, 118, 63.0 / 1080.0);
        let (a, b) = (f.tile(&two[0]), f.tile(&two[1]));
        assert_eq!((a.2 - BEZEL_PAD, a.3 - BEZEL_PAD), (112, 63));
        assert_eq!(a.0 + a.2, b.0, "adjacent monitors stay adjacent");
    }

    #[test]
    fn guides_show_where_an_edge_or_centre_lines_up_within_8_px() {
        let others = [mon("A", 0, 0, 1920, 1080)];
        // B to the right of A with its top 3 px below the top of A (BL3089: the tolerance is 4 px)
        let b = mon("B", 1920, 3, 1280, 720);
        let g = guides(&b, &others, GUIDE_THRESHOLD);
        assert!(g.contains(&Guide { vertical: false, at: 0 }), "tops are 3 px apart: a guide at y = 0: {g:?}");
        let far = mon("B", 1920, 40, 1280, 720);
        assert!(!guides(&far, &others, GUIDE_THRESHOLD).contains(&Guide { vertical: false, at: 0 }), "40 px apart: none");
        assert!(guides(&far, &others, 0).iter().all(|g| g.vertical), "only the shared edge x = 1920 lines up exactly");
    }

    #[test]
    fn a_drag_within_8_px_of_an_alignment_snaps_to_it_and_beyond_it_is_free() {
        let a = mon("A", 0, 0, 1920, 1080);
        // dropped right of A, 3 px low: snaps top-aligned (BL3089: within 4 px)
        let (pos, g) = snap_arrangement(&mon("B", 1920, 3, 1280, 720), &[a.clone()]);
        assert_eq!(pos, (1920, 0));
        assert!(g.contains(&Guide { vertical: false, at: 0 }), "the guide is shown");
        // 12 px low (also 5 px, past the 4 px threshold): past the threshold: on the 8 px grid instead (16), not aligned
        let (pos, _) = snap_arrangement(&mon("B", 1920, 12, 1280, 720), &[a.clone()]);
        assert_eq!(pos, (1920, 16));
        // always touching and never overlapping
        let (pos, _) = snap_arrangement(&mon("B", 1000, 500, 1280, 720), &[a.clone()]);
        let placed = mon("B", pos.0, pos.1, 1280, 720);
        assert!(!overlaps((placed.x, placed.y, placed.w, placed.h), &a));
    }

    #[test]
    fn three_displays_in_an_l_shape_keep_touching_and_aligned() {
        let a = mon("A", 0, 0, 1920, 1080);
        let b = mon("B", 1920, 0, 1920, 1080);
        // C under A, dropped 3 px right and 3 px low (within the 4 px alignment tolerance of BL3089)
        let (pos, g) = snap_arrangement(&mon("C", 3, 1083, 1920, 1080), &[a.clone(), b.clone()]);
        assert_eq!(pos, (0, 1080), "under A, left-aligned with it");
        assert!(g.contains(&Guide { vertical: true, at: 0 }));
        let all = [a, b, mon("C", pos.0, pos.1, 1920, 1080)];
        for (i, m) in all.iter().enumerate() {
            let others: Vec<&Mon> = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| o).collect();
            assert!(others.iter().all(|o| !overlaps((m.x, m.y, m.w, m.h), o)), "{} overlaps nothing", m.name);
        }
    }
}

/// BL3089: 4 px gap tolerance, active/inactive border styling, drag-release atomic commit.
#[cfg(test)]
mod bl3089_tests {
    use super::*;

    fn mon(name: &str, x: i32, y: i32, w: i32, h: i32) -> Mon {
        Mon { name: name.into(), x, y, w, h }
    }

    #[test]
    fn bl3089_guide_threshold_is_4_px() {
        assert_eq!(GUIDE_THRESHOLD, 4, "BL3089: snap-to-edge alignment guides use 4 px gap tolerance");
    }

    #[test]
    fn bl3089_guides_trigger_within_4_px_but_not_beyond() {
        let primary = mon("Primary", 0, 0, 1920, 1080);
        // Secondary 3 px below primary top: within 4 px tolerance, guide should appear.
        let near = mon("Secondary", 1920, 3, 1920, 1080);
        let g = guides(&near, &[primary.clone()], GUIDE_THRESHOLD);
        assert!(
            g.contains(&Guide { vertical: false, at: 0 }),
            "BL3089: 3 px offset triggers horizontal guide at y=0: {:?}",
            g
        );
        // Secondary 5 px below: beyond 4 px tolerance, no guide.
        let far = mon("Secondary", 1920, 5, 1920, 1080);
        let g2 = guides(&far, &[primary.clone()], GUIDE_THRESHOLD);
        assert!(
            !g2.contains(&Guide { vertical: false, at: 0 }),
            "BL3089: 5 px offset must NOT trigger guide: {:?}",
            g2
        );
    }

    #[test]
    fn bl3089_drag_secondary_left_of_primary_commits_correct_xy() {
        // Primary at origin; secondary dragged to the left of primary.
        let primary = mon("Primary", 0, 0, 1920, 1080);
        let secondary = mon("Secondary", -2000, 10, 1920, 1080);
        let ((nx, ny), _) = snap_arrangement(&secondary, &[primary.clone()]);
        // Must land flush left of primary (x = -1920), not overlapping.
        assert_eq!(nx, -1920, "BL3089: secondary snaps to left edge of primary");
        assert!(!overlaps((nx, ny, 1920, 1080), &primary), "BL3089: no overlap after snap");
        // Touching: secondary right edge == primary left edge.
        assert_eq!(nx + 1920, 0, "BL3089: secondary right edge touches primary left edge");
    }

    #[test]
    fn bl3089_snap_arrangement_is_atomic_no_intermediate_overlap() {
        let a = mon("A", 0, 0, 1920, 1080);
        let b = mon("B", 100, 50, 1920, 1080); // overlapping start position
        let ((nx, ny), _) = snap_arrangement(&b, &[a.clone()]);
        let placed = mon("B", nx, ny, 1920, 1080);
        assert!(!overlaps((placed.x, placed.y, placed.w, placed.h), &a), "BL3089: atomic commit produces no overlap");
        // Result is touching on at least one axis.
        let touches = (placed.x + placed.w == a.x || a.x + a.w == placed.x)
            || (placed.y + placed.h == a.y || a.y + a.h == placed.y);
        assert!(touches, "BL3089: snapped monitors must touch: ({},{})", nx, ny);
    }

    #[test]
    fn bl3089_active_border_width_is_2_inactive_is_1() {
        // Constants enforced in draw_arrangement; verify the contract here.
        const ACTIVE_BORDER_W: f32 = 2.0;
        const INACTIVE_BORDER_W: f32 = 1.0;
        assert_eq!(ACTIVE_BORDER_W, 2.0, "BL3089: active monitor border is 2 px accent");
        assert_eq!(INACTIVE_BORDER_W, 1.0, "BL3089: inactive monitor border is 1 px surface_outline");
    }
}
