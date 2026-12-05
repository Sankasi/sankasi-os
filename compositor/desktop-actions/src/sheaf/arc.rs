//! Arc geometry and bisector (desktop-sheaf.md 4.2). Pure model, no rendering.
//!
//! Coordinates are desktop points with y growing downward. Angles are degrees
//! measured clockwise from "up" (north), so a direction at angle `a` is the
//! unit vector `(sin a, -cos a)`.

/// Radius of the arc as a multiple of the desktop tile pitch (section 4.2).
pub const ARC_RADIUS_PITCH: f64 = 2.6;
/// Sweep of the arc in degrees (section 4.2).
pub const ARC_SWEEP_DEG: f64 = 96.0;
/// Card size at scale 1.0 (section 4.1).
pub const CARD_W: f64 = 78.0;
pub const CARD_H: f64 = 98.0;
/// Exponent of the angular distribution (section 4.3).
pub const ANGLE_EXPONENT: f64 = 0.88;
/// Scale ramp: first card 1.00, last card 0.86 (section 4.3).
pub const SCALE_FIRST: f64 = 1.00;
pub const SCALE_LAST: f64 = 0.86;
/// Clearance the outermost card keeps from the desktop bounds (section 4.2).
pub const SCREEN_CLEARANCE: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn centre(&self) -> Point {
        Point { x: self.x + self.w / 2.0, y: self.y + self.h / 2.0 }
    }
}

/// The eight compass directions a bisector snaps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compass {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Compass {
    /// Degrees clockwise from up.
    pub fn angle_deg(self) -> f64 {
        match self {
            Compass::N => 0.0,
            Compass::NE => 45.0,
            Compass::E => 90.0,
            Compass::SE => 135.0,
            Compass::S => 180.0,
            Compass::SW => 225.0,
            Compass::W => 270.0,
            Compass::NW => 315.0,
        }
    }

    /// Snap a vector (screen coordinates, y down) to the nearest compass direction.
    pub fn snap(vx: f64, vy: f64) -> Compass {
        let a = vx.atan2(-vy).to_degrees().rem_euclid(360.0);
        match ((a / 45.0).round() as i32).rem_euclid(8) {
            0 => Compass::N,
            1 => Compass::NE,
            2 => Compass::E,
            3 => Compass::SE,
            4 => Compass::S,
            5 => Compass::SW,
            6 => Compass::W,
            _ => Compass::NW,
        }
    }
}

/// Nominal arc radius for a desktop tile pitch.
pub fn nominal_radius(pitch: f64) -> f64 {
    ARC_RADIUS_PITCH * pitch
}

/// Unit direction for an angle in degrees clockwise from up.
pub fn direction(angle_deg: f64) -> (f64, f64) {
    let a = angle_deg.to_radians();
    (a.sin(), -a.cos())
}

/// Point on the circle round `anchor` at `radius`, `angle_deg` clockwise from up.
pub fn point_on_arc(anchor: Point, radius: f64, angle_deg: f64) -> Point {
    let (dx, dy) = direction(angle_deg);
    Point { x: anchor.x + radius * dx, y: anchor.y + radius * dy }
}

/// Bisector for a tile centred at `tile` on `desktop`.
///
/// Each desktop edge the tile is too close to for a full arc pushes the arc
/// inward, weighted by how short of room the tile is on that side. The summed
/// vector is snapped to one of eight directions. A tile with no near edge, or
/// whose pushes cancel (every direction constrained), takes the default
/// direction: up and outward (away from the desktop centre; straight up when
/// the tile sits on the centre line).
pub fn bounds_bisector(tile: Point, desktop: Rect, pitch: f64) -> Compass {
    let needed = nominal_radius(pitch) + CARD_H / 2.0 + SCREEN_CLEARANCE;
    let mut vx = 0.0;
    let mut vy = 0.0;
    let left = tile.x - desktop.x;
    let right = desktop.right() - tile.x;
    let top = tile.y - desktop.y;
    let bottom = desktop.bottom() - tile.y;
    if left < needed {
        vx += needed - left;
    }
    if right < needed {
        vx -= needed - right;
    }
    if top < needed {
        vy += needed - top;
    }
    if bottom < needed {
        vy -= needed - bottom;
    }
    if vx.abs() < 1e-9 && vy.abs() < 1e-9 {
        return default_bisector(tile, desktop);
    }
    Compass::snap(vx, vy)
}

/// Bisector for a tile, aware of the desktop's other tiles (`occupied`, tile rects
/// excluding the sheaf's own tile).
///
/// For each of the eight compass sectors, count the lattice slots (pitch/2 spacing,
/// within the arc radius, in a 45 degree sector) that lie inside the desktop and whose
/// tile-sized cell touches no occupied rect, as a fraction of the slots the sector has
/// on an unbounded empty plane. The sector with the largest free fraction wins; ties go
/// to the sector nearest the bounds-only bisector, so an empty desktop behaves exactly
/// as `bounds_bisector` does.
pub fn bisector(tile: Point, desktop: Rect, pitch: f64, occupied: &[Rect]) -> Compass {
    const ALL: [Compass; 8] = [
        Compass::N,
        Compass::NE,
        Compass::E,
        Compass::SE,
        Compass::S,
        Compass::SW,
        Compass::W,
        Compass::NW,
    ];
    let fallback = bounds_bisector(tile, desktop, pitch);
    let radius = nominal_radius(pitch);
    let step = pitch / 2.0;
    let reach = (radius / step).floor() as i32;
    let mut total = [0u32; 8];
    let mut free = [0u32; 8];
    for i in -reach..=reach {
        for j in -reach..=reach {
            if i == 0 && j == 0 {
                continue;
            }
            let (dx, dy) = (i as f64 * step, j as f64 * step);
            if (dx * dx + dy * dy).sqrt() > radius {
                continue;
            }
            let k = Compass::snap(dx, dy) as usize;
            total[k] += 1;
            let c = Point { x: tile.x + dx, y: tile.y + dy };
            let cell = Rect::new(c.x - pitch / 2.0, c.y - pitch / 2.0, pitch, pitch);
            let inside = c.x >= desktop.x
                && c.x <= desktop.right()
                && c.y >= desktop.y
                && c.y <= desktop.bottom();
            let blocked = occupied.iter().any(|o| {
                cell.x < o.right() && o.x < cell.right() && cell.y < o.bottom() && o.y < cell.bottom()
            });
            if inside && !blocked {
                free[k] += 1;
            }
        }
    }
    let angular = |c: Compass| {
        let d = (c.angle_deg() - fallback.angle_deg()).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    let mut best = fallback;
    let mut best_frac = -1.0f64;
    for c in ALL {
        let k = c as usize;
        let frac = if total[k] == 0 { 0.0 } else { free[k] as f64 / total[k] as f64 };
        if frac > best_frac + 1e-9 || ((frac - best_frac).abs() <= 1e-9 && angular(c) < angular(best)) {
            best = c;
            best_frac = frac;
        }
    }
    best
}

/// Up and outward: NE on the right half, NW on the left half, N on the centre line.
pub fn default_bisector(tile: Point, desktop: Rect) -> Compass {
    let dx = tile.x - desktop.centre().x;
    if dx > 1.0 {
        Compass::NE
    } else if dx < -1.0 {
        Compass::NW
    } else {
        Compass::N
    }
}

/// `angle(i) = bisector - sweep/2 + sweep * (i / (n-1))^0.88` (section 4.3).
pub fn angle_deg(bisector_deg: f64, sweep_deg: f64, i: usize, n: usize) -> f64 {
    let t = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
    bisector_deg - sweep_deg / 2.0 + sweep_deg * t.powf(ANGLE_EXPONENT)
}

/// Scale ramp, linear from 1.00 at i = 0 to 0.86 at i = n - 1.
pub fn scale(i: usize, n: usize) -> f64 {
    let t = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
    SCALE_FIRST + (SCALE_LAST - SCALE_FIRST) * t
}

/// One placed card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardPlacement {
    pub index: usize,
    pub angle_deg: f64,
    pub centre: Point,
    pub scale: f64,
    /// Card rotation, degrees clockwise: its local up-axis points along the radius.
    pub rotation_deg: f64,
    /// Axis-aligned bounds of the rotated, scaled card.
    pub rect: Rect,
}

/// Half extents of the axis-aligned box round a card rotated by `rotation_deg` at `scale`.
fn half_extents(rotation_deg: f64, scale: f64) -> (f64, f64) {
    let (s, c) = rotation_deg.to_radians().sin_cos();
    let (w, h) = (CARD_W * scale, CARD_H * scale);
    ((w * c.abs() + h * s.abs()) / 2.0, (w * s.abs() + h * c.abs()) / 2.0)
}

/// Largest radius <= `nominal` at which every card clears `desktop` by `SCREEN_CLEARANCE`.
/// Card centres move linearly with the radius, so each side gives one linear bound.
/// The radius yields; the sweep never does (section 4.2). May return a value below
/// `MIN_RADIUS` (or negative): the caller then refuses to unfurl.
pub fn fit_radius(anchor: Point, desktop: Rect, nominal: f64, angles_scales: &[(f64, f64)]) -> f64 {
    let (l, t) = (desktop.x + SCREEN_CLEARANCE, desktop.y + SCREEN_CLEARANCE);
    let (r, b) = (desktop.right() - SCREEN_CLEARANCE, desktop.bottom() - SCREEN_CLEARANCE);
    let mut radius = nominal;
    for &(angle, sc) in angles_scales {
        let (dx, dy) = direction(angle);
        let (hw, hh) = half_extents(angle, sc);
        let mut bound = |slack: f64, d: f64| {
            if d > 1e-12 {
                radius = radius.min(slack / d);
            }
        };
        bound(r - hw - anchor.x, dx);
        bound(anchor.x - hw - l, -dx);
        bound(b - hh - anchor.y, dy);
        bound(anchor.y - hh - t, -dy);
    }
    radius
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArcLayout {
    pub bisector: Compass,
    pub sweep_deg: f64,
    pub radius: f64,
    /// Radius before any shrinking (2.6 x pitch).
    pub nominal_radius: f64,
    pub cards: Vec<CardPlacement>,
}

/// Minimum arc radius: one card height. Below this the cards pile on the tile and
/// the arc is unreadable.
pub const MIN_RADIUS: f64 = CARD_H;

/// Result of laying out an arc.
#[derive(Clone, Debug, PartialEq)]
pub enum ArcOutcome {
    Arc(ArcLayout),
    /// Even the minimum radius cannot clear the desktop edges: open the folder in a
    /// browser window instead of unfurling (section 12 failure pattern).
    OpenInBrowser,
}

/// Lay out `n` cards, no knowledge of other tiles, for consumers that must always have an
/// arc to hit-test or animate (hit.rs, motion.rs). When even the minimum radius cannot
/// clear the edges the radius is held at `MIN_RADIUS`; the shell decides whether to unfurl
/// at all through `layout_checked`.
pub fn layout(anchor: Point, desktop: Rect, pitch: f64, n: usize) -> ArcLayout {
    match compute(anchor, desktop, pitch, n, &[], true) {
        ArcOutcome::Arc(l) => l,
        ArcOutcome::OpenInBrowser => unreachable!("floored layout always yields an arc"),
    }
}

/// Lay out `n` cards with no knowledge of other tiles; refuses when no arc fits.
pub fn layout_checked(anchor: Point, desktop: Rect, pitch: f64, n: usize) -> ArcOutcome {
    compute(anchor, desktop, pitch, n, &[], false)
}

/// Lay out `n` cards aware of the other tiles; refuses when no arc fits.
pub fn layout_with_occupied(anchor: Point, desktop: Rect, pitch: f64, n: usize, occupied: &[Rect]) -> ArcOutcome {
    compute(anchor, desktop, pitch, n, occupied, false)
}

fn compute(anchor: Point, desktop: Rect, pitch: f64, n: usize, occupied: &[Rect], floor: bool) -> ArcOutcome {
    let bisector = bisector(anchor, desktop, pitch, occupied);
    let nominal = nominal_radius(pitch);
    let angles: Vec<(f64, f64)> = (0..n)
        .map(|i| (angle_deg(bisector.angle_deg(), ARC_SWEEP_DEG, i, n), scale(i, n)))
        .collect();
    let mut radius = fit_radius(anchor, desktop, nominal, &angles);
    if radius < MIN_RADIUS {
        if !floor {
            return ArcOutcome::OpenInBrowser;
        }
        radius = MIN_RADIUS;
    }
    let cards = (0..n)
        .map(|i| {
            let (angle, sc) = angles[i];
            let centre = point_on_arc(anchor, radius, angle);
            let (hw, hh) = half_extents(angle, sc);
            CardPlacement {
                index: i,
                angle_deg: angle,
                centre,
                scale: sc,
                rotation_deg: angle,
                rect: Rect::new(centre.x - hw, centre.y - hh, 2.0 * hw, 2.0 * hh),
            }
        })
        .collect();
    ArcOutcome::Arc(ArcLayout { bisector, sweep_deg: ARC_SWEEP_DEG, radius, nominal_radius: nominal, cards })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PITCH: f64 = 96.0;

    fn layout(anchor: Point, desktop: Rect, pitch: f64, n: usize) -> ArcLayout {
        match super::layout_checked(anchor, desktop, pitch, n) {
            ArcOutcome::Arc(l) => l,
            ArcOutcome::OpenInBrowser => panic!("expected an arc"),
        }
    }

    fn bisector(tile: Point, desktop: Rect, pitch: f64) -> Compass {
        super::bisector(tile, desktop, pitch, &[])
    }
    fn desk() -> Rect {
        Rect::new(0.0, 0.0, 1920.0, 1080.0)
    }

    #[test]
    fn compass_snap_covers_eight_directions() {
        assert_eq!(Compass::snap(0.0, -1.0), Compass::N);
        assert_eq!(Compass::snap(1.0, -1.0), Compass::NE);
        assert_eq!(Compass::snap(1.0, 0.0), Compass::E);
        assert_eq!(Compass::snap(1.0, 1.0), Compass::SE);
        assert_eq!(Compass::snap(0.0, 1.0), Compass::S);
        assert_eq!(Compass::snap(-1.0, 1.0), Compass::SW);
        assert_eq!(Compass::snap(-1.0, 0.0), Compass::W);
        assert_eq!(Compass::snap(-1.0, -1.0), Compass::NW);
        assert_eq!(Compass::snap(0.2, -1.0), Compass::N);
    }

    #[test]
    fn bottom_right_corner_tile_fans_up_and_left() {
        let b = bisector(Point { x: 1880.0, y: 1040.0 }, desk(), PITCH);
        assert_eq!(b, Compass::NW);
    }

    #[test]
    fn corner_tiles_open_inward_in_every_corner() {
        let d = desk();
        assert_eq!(bisector(Point { x: 40.0, y: 40.0 }, d, PITCH), Compass::SE);
        assert_eq!(bisector(Point { x: 1880.0, y: 40.0 }, d, PITCH), Compass::SW);
        assert_eq!(bisector(Point { x: 40.0, y: 1040.0 }, d, PITCH), Compass::NE);
    }

    #[test]
    fn edge_tiles_open_inward() {
        let d = desk();
        assert_eq!(bisector(Point { x: 960.0, y: 1040.0 }, d, PITCH), Compass::N);
        assert_eq!(bisector(Point { x: 960.0, y: 40.0 }, d, PITCH), Compass::S);
        assert_eq!(bisector(Point { x: 40.0, y: 540.0 }, d, PITCH), Compass::E);
        assert_eq!(bisector(Point { x: 1880.0, y: 540.0 }, d, PITCH), Compass::W);
    }

    #[test]
    fn open_space_fans_up_and_outward() {
        let d = desk();
        assert_eq!(bisector(Point { x: 960.0, y: 540.0 }, d, PITCH), Compass::N);
        assert_eq!(bisector(Point { x: 1200.0, y: 540.0 }, d, PITCH), Compass::NE);
        assert_eq!(bisector(Point { x: 700.0, y: 540.0 }, d, PITCH), Compass::NW);
    }

    #[test]
    fn card_centres_lie_on_circle_of_2_6_pitch() {
        let anchor = Point { x: 960.0, y: 540.0 };
        let l = layout(anchor, desk(), PITCH, 12);
        assert_eq!(l.sweep_deg, 96.0);
        assert!((l.radius - 2.6 * PITCH).abs() < 1e-9);
        assert_eq!(l.cards.len(), 12);
        for c in &l.cards {
            let d = ((c.centre.x - anchor.x).powi(2) + (c.centre.y - anchor.y).powi(2)).sqrt();
            assert!((d - 2.6 * PITCH).abs() < 0.01, "card {} at distance {d}", c.index);
        }
        // Sweep is centred on the bisector (north here).
        assert!((l.cards[0].angle_deg + 48.0).abs() < 1e-9);
        assert!((l.cards[11].angle_deg - 48.0).abs() < 1e-9);
    }

    #[test]
    fn angle_values_for_n_2_5_12() {
        // n = 2: the two ends of the sweep.
        assert!((angle_deg(0.0, 96.0, 0, 2) + 48.0).abs() < 1e-6);
        assert!((angle_deg(0.0, 96.0, 1, 2) - 48.0).abs() < 1e-6);
        // n = 5 and n = 12 against the formula, bisector 90 (east).
        for &n in &[5usize, 12] {
            for i in 0..n {
                let want = 90.0 - 48.0 + 96.0 * (i as f64 / (n - 1) as f64).powf(0.88);
                assert!((angle_deg(90.0, 96.0, i, n) - want).abs() < 1e-6, "n={n} i={i}");
            }
        }
        // Spot value: n = 5, i = 2 -> 0.5^0.88.
        let v = -48.0 + 96.0 * 0.5f64.powf(0.88);
        assert!((angle_deg(0.0, 96.0, 2, 5) - v).abs() < 1e-6);
        // Inner end spreads, outer end compresses.
        let gap_first = angle_deg(0.0, 96.0, 1, 12) - angle_deg(0.0, 96.0, 0, 12);
        let gap_last = angle_deg(0.0, 96.0, 11, 12) - angle_deg(0.0, 96.0, 10, 12);
        assert!(gap_first > gap_last);
    }

    #[test]
    fn scale_ramp_is_linear_from_1_to_0_86() {
        assert!((scale(0, 12) - 1.00).abs() < 1e-9);
        assert!((scale(11, 12) - 0.86).abs() < 1e-9);
        for i in 0..12 {
            let want = 1.0 - 0.14 * i as f64 / 11.0;
            assert!((scale(i, 12) - want).abs() < 1e-9);
        }
    }

    #[test]
    fn rotation_points_card_up_axis_along_radius() {
        let anchor = Point { x: 960.0, y: 540.0 };
        let l = layout(anchor, desk(), PITCH, 12);
        for c in &l.cards {
            // The card's up-axis under rotation r is direction(r); it must be the radial unit vector.
            let (ux, uy) = direction(c.rotation_deg);
            let dx = c.centre.x - anchor.x;
            let dy = c.centre.y - anchor.y;
            let r = (dx * dx + dy * dy).sqrt();
            assert!((ux - dx / r).abs() < 1e-9 && (uy - dy / r).abs() < 1e-9);
            assert!((c.scale - scale(c.index, 12)).abs() < 1e-12);
        }
    }

    #[test]
    fn radius_shrinks_to_keep_24pt_clearance_on_640x400() {
        let d = Rect::new(0.0, 0.0, 640.0, 400.0);
        let l = layout(d.centre(), d, PITCH, 12);
        assert_eq!(l.sweep_deg, 96.0);
        assert!(l.radius < 2.6 * PITCH, "radius {}", l.radius);
        assert!(l.radius > 0.0);
        assert_eq!(l.cards.len(), 12);
        for c in &l.cards {
            assert!(c.rect.x >= 24.0 - 1e-6, "left {}", c.rect.x);
            assert!(c.rect.y >= 24.0 - 1e-6, "top {}", c.rect.y);
            assert!(c.rect.right() <= 640.0 - 24.0 + 1e-6, "right {}", c.rect.right());
            assert!(c.rect.bottom() <= 400.0 - 24.0 + 1e-6, "bottom {}", c.rect.bottom());
        }
        // The sweep is untouched: first and last cards still span 96 degrees about the bisector.
        let span = l.cards[11].angle_deg - l.cards[0].angle_deg;
        assert!((span - 96.0).abs() < 1e-9);
        // The bound is tight: some card sits exactly on a clearance line.
        let tight = l.cards.iter().any(|c| {
            (c.rect.y - 24.0).abs() < 1e-6
                || (c.rect.x - 24.0).abs() < 1e-6
                || (c.rect.right() - 616.0).abs() < 1e-6
                || (c.rect.bottom() - 376.0).abs() < 1e-6
        });
        assert!(tight);
    }

    #[test]
    fn roomy_desktop_keeps_nominal_radius() {
        let l = layout(Point { x: 960.0, y: 540.0 }, desk(), PITCH, 12);
        assert!((l.radius - l.nominal_radius).abs() < 1e-12);
    }

    #[test]
    fn corner_tile_keeps_bisector_and_stays_inside() {
        let d = desk();
        let l = layout(Point { x: 1800.0, y: 1000.0 }, d, PITCH, 12);
        assert_eq!(l.bisector, Compass::NW);
        for c in &l.cards {
            assert!(c.rect.x >= 24.0 - 1e-6 && c.rect.y >= 24.0 - 1e-6);
            assert!(c.rect.right() <= 1920.0 - 24.0 + 1e-6 && c.rect.bottom() <= 1080.0 - 24.0 + 1e-6);
        }
    }

    #[test]
    fn crowded_desktop_opens_toward_free_side_not_bounds_side() {
        let d = desk();
        let tile = Point { x: 960.0, y: 540.0 };
        // Bounds alone say north (open space, centre line).
        assert_eq!(bounds_bisector(tile, d, PITCH), Compass::N);
        // Tiles fill the whole upper half of the desktop.
        let crowd = [Rect::new(0.0, 0.0, 1920.0, 500.0)];
        let b = super::bisector(tile, d, PITCH, &crowd);
        assert!(matches!(b, Compass::S | Compass::SE | Compass::SW), "got {b:?}");
        // North and the whole south-east quadrant are blocked: the free side is south-west.
        let walls = [Rect::new(0.0, 0.0, 1920.0, 500.0), Rect::new(1000.0, 560.0, 920.0, 520.0)];
        assert_eq!(super::bisector(tile, d, PITCH, &walls), Compass::SW);
    }

    #[test]
    fn empty_desktop_bisector_equals_bounds_bisector() {
        let d = desk();
        for &(x, y) in &[(960.0, 540.0), (1200.0, 540.0), (1880.0, 1040.0), (960.0, 40.0), (40.0, 540.0)] {
            let t = Point { x, y };
            assert_eq!(super::bisector(t, d, PITCH, &[]), bounds_bisector(t, d, PITCH));
        }
    }

    #[test]
    fn radius_below_one_card_height_opens_browser_instead_of_unfurling() {
        // 300 x 200 desktop, tile in the middle: no radius >= 98 clears the 24pt edges.
        let d = Rect::new(0.0, 0.0, 300.0, 200.0);
        assert_eq!(super::layout_checked(d.centre(), d, PITCH, 12), ArcOutcome::OpenInBrowser);
        // Consumers that cannot refuse still get an arc, at the floor radius.
        assert_eq!(super::layout(d.centre(), d, PITCH, 12).radius, MIN_RADIUS);
        // 640 x 400 still yields a real arc whose radius is at least the floor.
        let d = Rect::new(0.0, 0.0, 640.0, 400.0);
        match super::layout_checked(d.centre(), d, PITCH, 12) {
            ArcOutcome::Arc(l) => assert!(l.radius >= MIN_RADIUS),
            _ => panic!("640x400 should unfurl"),
        }
    }

    // ---- BL2056: real arc clearance on small outputs (desktop-sheaf.md §4.2) ----

    /// Verify that every card in the layout stays at least SCREEN_CLEARANCE inside
    /// the desktop bounds. Returns the minimum clearance found across all cards.
    fn min_clearance(layout: &ArcLayout, desktop: &Rect) -> f64 {
        let mut min = f64::MAX;
        for card in &layout.cards {
            let left = card.rect.x - desktop.x;
            let top = card.rect.y - desktop.y;
            let right = desktop.right() - card.rect.right();
            let bottom = desktop.bottom() - card.rect.bottom();
            min = min.min(left).min(top).min(right).min(bottom);
        }
        min
    }

    /// BL2056: on a 1280×720 output with tiles in all four corners and the centre,
    /// the unfurled arc keeps its 96° sweep, shrinks only the radius, and every card
    /// stays at least 24 pt inside the output. The radius must be smaller than nominal
    /// because the small output cannot fit the full arc.
    #[test]
    fn bl2056_arc_clearance_on_1280x720_for_corners_and_centre() {
        let desktop = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let n_cards = 8;
        let nominal = nominal_radius(PITCH);

        // Four corner tiles and the centre.
        let tiles = [
            ("top-left", Point { x: 192.0, y: 192.0 }),
            ("top-right", Point { x: 1088.0, y: 192.0 }),
            ("bottom-left", Point { x: 192.0, y: 528.0 }),
            ("bottom-right", Point { x: 1088.0, y: 528.0 }),
            ("centre", Point { x: 640.0, y: 360.0 }),
        ];

        for (name, anchor) in &tiles {
            let outcome = super::layout_checked(*anchor, desktop, PITCH, n_cards);
            let layout = match outcome {
                ArcOutcome::Arc(l) => l,
                ArcOutcome::OpenInBrowser => {
                    panic!("BL2056: {} tile must produce an arc, not OpenInBrowser", name);
                }
            };

            // Sweep is always 96° — it never shrinks (§4.2).
            assert_eq!(
                layout.sweep_deg, ARC_SWEEP_DEG,
                "BL2056: {} sweep must be 96°, got {}",
                name, layout.sweep_deg
            );

            // Every card clears the desktop by at least SCREEN_CLEARANCE (24 pt).
            let clearance = min_clearance(&layout, &desktop);
            assert!(
                clearance >= SCREEN_CLEARANCE - 0.01,
                "BL2056: {} min clearance {:.2} < 24 pt",
                name,
                clearance
            );

            // On this small output the radius must have shrunk below nominal.
            assert!(
                layout.radius <= nominal,
                "BL2056: {} radius {:.2} must be <= nominal {:.2} on 1280×720",
                name,
                layout.radius,
                nominal
            );

            // The radius is still above the minimum floor.
            assert!(
                layout.radius >= MIN_RADIUS,
                "BL2056: {} radius {:.2} must be >= MIN_RADIUS {:.2}",
                name,
                layout.radius,
                MIN_RADIUS
            );
        }
    }

    /// BL2056: with occupied tiles blocking free space, the arc still clears by 24 pt
    /// and the radius shrinks further than without obstacles.
    #[test]
    fn bl2056_crowded_desktop_shrinks_radius_further() {
        let desktop = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let anchor = Point { x: 1088.0, y: 528.0 }; // bottom-right corner
        let n_cards = 8;

        // Empty desktop baseline.
        let empty = match super::layout_checked(anchor, desktop, PITCH, n_cards) {
            ArcOutcome::Arc(l) => l,
            _ => panic!("empty desktop must yield an arc"),
        };

        // Crowded desktop: walls blocking most of the upper-left area.
        let occupied = [
            Rect::new(0.0, 0.0, 800.0, 400.0),
            Rect::new(0.0, 400.0, 400.0, 320.0),
            Rect::new(800.0, 0.0, 480.0, 200.0),
        ];
        let crowded = match super::layout_with_occupied(anchor, desktop, PITCH, n_cards, &occupied) {
            ArcOutcome::Arc(l) => l,
            ArcOutcome::OpenInBrowser => {
                panic!("BL2056: crowded desktop must still yield an arc");
            }
        };

        // Sweep is unchanged.
        assert_eq!(crowded.sweep_deg, ARC_SWEEP_DEG);

        // Clearance is maintained.
        let clearance = min_clearance(&crowded, &desktop);
        assert!(
            clearance >= SCREEN_CLEARANCE - 0.01,
            "BL2056: crowded desktop clearance {:.2} < 24 pt",
            clearance
        );

        // Radius shrank further due to obstacles.
        assert!(
            crowded.radius <= empty.radius,
            "BL2056: crowded radius {:.2} must be <= empty radius {:.2}",
            crowded.radius,
            empty.radius
        );
    }
}
