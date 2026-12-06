//! Sheaf hit testing (desktop-sheaf.md 7.1). Pure model, no rendering.
//!
//! * A uniform 8 pt bucket grid over the desktop plane, rebuilt **once at the start of each transition** against the
//!   cards' **final** positions (a rebuild counter makes that testable).
//! * While a transition runs, each card is tested at its **interpolated frame** instead (the override): a card still
//!   travelling is clickable where it is drawn, and a vacated position stops hitting as soon as the card has left it.
//! * The contracted tablet is its own target (the tile while gathered, the 0.55-scaled collapse target while unfurled).
//!
//! Cards are rotated rectangles (their local up axis points along the radius), so the exact test inverse-rotates the
//! point into the card's frame; the grid only narrows candidates by axis-aligned bounds.

use super::arc::{self, Point, Rect, CARD_H, CARD_W};
use super::state::{Intent, SheafMachine, SheafState};
#[cfg(test)]
use super::state::{GATHER_MS, UNFURL_MS};
use std::collections::HashMap;

/// Side of a grid bucket, points (section 7.1).
pub const BUCKET: f64 = 8.0;
/// Scale of the contracted tablet while unfurled (section 5.3).
pub const TABLET_UNFURLED_SCALE: f64 = 0.55;
/// Per-card stagger and its cap, milliseconds (section 5.1): unfurl, gather.
pub const UNFURL_STAGGER_MS: u32 = 7;
pub const UNFURL_STAGGER_CAP_MS: u32 = 70;
pub const GATHER_STAGGER_MS: u32 = 5;
pub const GATHER_STAGGER_CAP_MS: u32 = 50;
/// Backing-edge spacing and count of the gathered tablet (section 3; same values as the tablet painter).
pub const BACKING_OFFSET: f64 = 3.0;
pub const MAX_BACKING_EDGES: usize = 3;
/// A card in the stack is drawn at the contracted tablet's scale.
pub const STACK_CARD_SCALE: f64 = TABLET_UNFURLED_SCALE;

/// `cubic-bezier(0.22, 1.00, 0.30, 1.00)`, the sheaf curve (section 5.1): never overshoots.
pub fn ease(t: f64) -> f64 {
    sankasi_motion::sheaf::tokens().unfurl.ease(t)
}

/// Where one card is drawn: centre, rotation (degrees clockwise from up, the arc angle) and scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardFrame {
    pub centre: Point,
    pub angle_deg: f64,
    pub scale: f64,
}

impl CardFrame {
    /// Is `p` inside the rotated card rectangle?
    pub fn contains(&self, p: Point) -> bool {
        let (hw, hh) = (CARD_W * self.scale / 2.0, CARD_H * self.scale / 2.0);
        let a = self.angle_deg.to_radians();
        let (dx, dy) = (p.x - self.centre.x, p.y - self.centre.y);
        // rotate by -angle into the card's local axes (local up = -y)
        let lx = dx * a.cos() + dy * a.sin();
        let ly = -dx * a.sin() + dy * a.cos();
        lx.abs() <= hw && ly.abs() <= hh
    }

    /// Axis-aligned bounds of the rotated rectangle.
    pub fn bounds(&self) -> Rect {
        let (hw, hh) = (CARD_W * self.scale / 2.0, CARD_H * self.scale / 2.0);
        let a = self.angle_deg.to_radians();
        let ex = hw * a.cos().abs() + hh * a.sin().abs();
        let ey = hw * a.sin().abs() + hh * a.cos().abs();
        Rect::new(self.centre.x - ex, self.centre.y - ey, 2.0 * ex, 2.0 * ey)
    }

    fn lerp(from: CardFrame, to: CardFrame, t: f64) -> CardFrame {
        CardFrame {
            centre: Point { x: from.centre.x + (to.centre.x - from.centre.x) * t, y: from.centre.y + (to.centre.y - from.centre.y) * t },
            angle_deg: to.angle_deg,
            scale: from.scale + (to.scale - from.scale) * t,
        }
    }
}

/// What a point lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Card `i` of the arc, innermost first.
    Card(usize),
    /// The tablet: the tile while gathered, the contracted collapse target while unfurled.
    Tablet,
}

/// A uniform bucket grid over the desktop plane: cell -> the cards whose bounds touch it.
#[derive(Clone, Debug, Default)]
pub struct HitGrid {
    cells: HashMap<(i64, i64), Vec<usize>>,
    frames: Vec<CardFrame>,
}

/// Of the candidate cards, the one whose centre is nearest `p` (ties: the lower index).
fn nearest_centre(cands: impl Iterator<Item = usize>, p: Point, centre: impl Fn(usize) -> Point) -> Option<usize> {
    let d2 = |i: usize| {
        let c = centre(i);
        (c.x - p.x).powi(2) + (c.y - p.y).powi(2)
    };
    cands.min_by(|&a, &b| d2(a).partial_cmp(&d2(b)).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(&b)))
}

fn cell(v: f64) -> i64 {
    (v / BUCKET).floor() as i64
}

impl HitGrid {
    pub fn build(frames: &[CardFrame]) -> Self {
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, f) in frames.iter().enumerate() {
            let b = f.bounds();
            for cy in cell(b.y)..=cell(b.bottom()) {
                for cx in cell(b.x)..=cell(b.right()) {
                    cells.entry((cx, cy)).or_default().push(i);
                }
            }
        }
        HitGrid { cells, frames: frames.to_vec() }
    }

    /// The card at `p`, from its bucket in one step. Where cards overlap, the card whose centre is nearest `p` among those whose
    /// rotated rectangle contains it (ties: the lower index), so the centre of a card always hits that card.
    pub fn hit(&self, p: Point) -> Option<usize> {
        let list = self.cells.get(&(cell(p.x), cell(p.y)))?;
        nearest_centre(list.iter().copied().filter(|&i| self.frames[i].contains(p)), p, |i| self.frames[i].centre)
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// One sheaf's hit model: its machine, the arc it deals and the grid for the current transition.
#[derive(Clone, Debug)]
pub struct SheafHit {
    tile: Rect,
    n_cards: usize,
    arc_frames: Vec<CardFrame>,
    machine: SheafMachine,
    grid: HitGrid,
    rebuilds: u32,
    reduced_motion: bool,
    desktop: Rect,
    pitch: f64,
}

impl SheafHit {
    /// `tile` is the desktop tile the sheaf sits on, `n_cards` the cards its arc shows (the overflow card included).
    pub fn new(tile: Rect, desktop: Rect, pitch: f64, n_cards: usize) -> Self {
        let arc_frames = Self::frames(tile, desktop, pitch, n_cards);
        let mut machine = SheafMachine::new();
        machine.set_cards(n_cards);
        SheafHit { tile, n_cards, arc_frames, machine, grid: HitGrid::default(), rebuilds: 0, reduced_motion: false, desktop, pitch }
    }

    fn frames(tile: Rect, desktop: Rect, pitch: f64, n_cards: usize) -> Vec<CardFrame> {
        arc::layout(tile.centre(), desktop, pitch, n_cards)
            .cards
            .iter()
            .map(|c| CardFrame { centre: c.centre, angle_deg: c.angle_deg, scale: 1.0 })
            .collect()
    }

    /// The tile moved (a drag of the tablet): the arc follows. Not a transition, so `grid_rebuilds` is untouched;
    /// an unfurled sheaf re-keys its grid to the new final positions.
    pub fn move_to(&mut self, tile: Rect, desktop: Rect, pitch: f64) {
        self.tile = tile;
        self.desktop = desktop;
        self.pitch = pitch;
        self.refresh_arc();
    }

    /// The folder gained or lost items (a drop): the arc is laid out again for the new card count.
    pub fn set_card_count(&mut self, n_cards: usize, desktop: Rect, pitch: f64) {
        self.n_cards = n_cards;
        self.machine.set_cards(n_cards);
        self.desktop = desktop;
        self.pitch = pitch;
        self.refresh_arc();
    }

    fn refresh_arc(&mut self) {
        self.arc_frames = Self::frames(self.tile, self.desktop, self.pitch, self.n_cards);
        if self.machine.target() == Intent::Unfurl {
            self.grid = HitGrid::build(&self.arc_frames);
        }
    }

    pub fn with_reduced_motion(mut self, on: bool) -> Self {
        self.reduced_motion = on;
        self.machine.set_reduced_motion(on);
        self
    }

    pub fn tile(&self) -> Rect {
        self.tile
    }
    pub fn n_cards(&self) -> usize {
        self.n_cards
    }
    pub fn machine(&self) -> &SheafMachine {
        &self.machine
    }
    pub fn state(&self) -> SheafState {
        self.machine.state()
    }
    pub fn arc_frames(&self) -> &[CardFrame] {
        &self.arc_frames
    }
    /// How many times the grid has been rebuilt: exactly once per started transition.
    pub fn grid_rebuilds(&self) -> u32 {
        self.rebuilds
    }

    /// Toggle the sheaf (queued when a transition runs). A transition that starts rebuilds the grid once.
    pub fn toggle(&mut self) {
        let was_running = self.machine.is_transitioning();
        self.machine.toggle();
        if !was_running && self.machine.is_transitioning() {
            self.rebuild();
        }
    }

    /// Ask for an explicit end state.
    pub fn request(&mut self, want: Intent) {
        let was_running = self.machine.is_transitioning();
        self.machine.request(want);
        if !was_running && self.machine.is_transitioning() {
            self.rebuild();
        }
    }

    /// Advance time; a queued intent that starts at a completion rebuilds the grid for its transition.
    pub fn tick(&mut self, dt_ms: u32) {
        let t = self.machine.tick(dt_ms);
        if t.started_queued {
            self.rebuild();
        }
    }

    /// Once per transition, against the FINAL positions: the arc when unfurling, nothing when gathering.
    fn rebuild(&mut self) {
        self.rebuilds += 1;
        self.grid = match self.machine.target() {
            Intent::Unfurl => HitGrid::build(&self.arc_frames),
            Intent::Gather => HitGrid::default(),
        };
    }

    /// Where card `i` waits in the stack: the centre of the tablet's `i`-th backing edge, distinct for every card (5.2).
    /// Where card `i` starts when unfurling and ends when gathering: its place in the tablet's stack (BL1778).
    pub fn stack_frame_of(&self, i: usize) -> CardFrame {
        self.stack_frame(i)
    }

    fn stack_frame(&self, i: usize) -> CardFrame {
        let c = super::motion::stack_position(self.tile.centre(), i);
        CardFrame { centre: c, angle_deg: self.arc_frames[i].angle_deg, scale: STACK_CARD_SCALE }
    }

    /// Card `i` as drawn right now, or None when it is not on screen (gathered, not yet dealt, or already stacked).
    /// While Unfurling a card is dealt from the i-th backing edge to its arc slot; while Gathering it returns the same way.
    /// Each card starts after its stagger and ends with the transition (its own run is shortened by the cap).
    pub fn card_frame(&self, i: usize) -> Option<CardFrame> {
        if i >= self.n_cards {
            return None;
        }
        let elapsed = self.machine.elapsed_ms() as f64;
        match self.machine.state() {
            SheafState::Gathered => None,
            SheafState::Unfurled => Some(self.arc_frames[i]),
            SheafState::Unfurling | SheafState::Gathering => {
                use sankasi_motion::sheaf as tokens;
                if self.reduced_motion {
                    // no travel: cards sit at their arc slots (they cross-fade in, section 5.5)
                    return Some(self.arc_frames[i]);
                }
                let dir = if self.machine.state() == SheafState::Unfurling { tokens::Direction::Unfurl } else { tokens::Direction::Gather };
                let frac = tokens::card_fraction(dir, i, self.n_cards, elapsed);
                // not yet dealt / already stacked: not on screen
                if (dir == tokens::Direction::Unfurl && frac <= 0.0) || (dir == tokens::Direction::Gather && frac >= 1.0) {
                    return None;
                }
                let p = tokens::card_progress(dir, i, self.n_cards, elapsed);
                Some(CardFrame::lerp(self.stack_frame(i), self.arc_frames[i], p))
            }
        }
    }

    /// The tablet's hit rectangle now: the tile while gathered (and while gathering, ending as the tile), the contracted
    /// 0.55-scaled collapse target while unfurled, interpolated by the transition in between.
    pub fn tablet_rect(&self) -> Rect {
        use sankasi_motion::sheaf as tokens;
        let c = self.tile.centre();
        let t = self.machine.elapsed_ms() as f64;
        let unfurled = match self.machine.state() {
            SheafState::Gathered => 0.0,
            SheafState::Unfurled => 1.0,
            SheafState::Unfurling => tokens::tablet_unfurled_fraction(tokens::Direction::Unfurl, t),
            SheafState::Gathering => tokens::tablet_unfurled_fraction(tokens::Direction::Gather, t),
        };
        // reduced motion: the tablet does not contract (section 5.5)
        let scale = if self.reduced_motion { 1.0 } else { tokens::tablet_pose(unfurled).0 };
        Rect::new(c.x - self.tile.w * scale / 2.0, c.y - self.tile.h * scale / 2.0, self.tile.w * scale, self.tile.h * scale)
    }

    /// A click at `p`: on the tablet it asks for the opposite of where the sheaf is heading (gather while unfurled, unfurl
    /// while gathered, section 5.3: the contracted tablet is the collapse target). Returns the intent issued.
    pub fn click(&mut self, p: Point) -> Option<Intent> {
        if self.hit(p) != Some(Target::Tablet) {
            return None;
        }
        let want = self.machine.effective_target().opposite();
        self.request(want);
        Some(want)
    }

    /// What is at `p`. Cards win over the tablet; among overlapping cards the one whose centre is nearest `p` wins.
    /// At rest the bucket grid answers; while a transition runs every card is tested at its interpolated frame.
    pub fn hit(&self, p: Point) -> Option<Target> {
        let card = if self.machine.is_transitioning() {
            let frames: Vec<Option<CardFrame>> = (0..self.n_cards).map(|i| self.card_frame(i)).collect();
            nearest_centre((0..self.n_cards).filter(|&i| frames[i].is_some_and(|f| f.contains(p))), p, |i| frames[i].unwrap().centre)
        } else {
            self.grid.hit(p)
        };
        if let Some(i) = card {
            return Some(Target::Card(i));
        }
        let t = self.tablet_rect();
        (p.x >= t.x && p.x < t.right() && p.y >= t.y && p.y < t.bottom()).then_some(Target::Tablet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PITCH: f64 = 96.0;
    fn desk() -> Rect {
        Rect::new(0.0, 0.0, 1920.0, 1080.0)
    }
    fn tile() -> Rect {
        Rect::new(900.0, 600.0, 88.0, 88.0)
    }
    /// Tick a whole transition, stagger included.
    fn finish(s: &mut SheafHit, dir: Intent) {
        let d = s.machine().transition_ms(dir);
        s.tick(d);
    }
    fn sheaf(n: usize) -> SheafHit {
        SheafHit::new(tile(), desk(), PITCH, n)
    }

    #[test]
    fn ease_is_monotone_never_overshoots_and_hits_the_ends() {
        assert!(ease(0.0).abs() < 1e-9);
        assert!((ease(1.0) - 1.0).abs() < 1e-9);
        let mut prev = 0.0;
        for k in 1..=100 {
            let v = ease(k as f64 / 100.0);
            assert!(v >= prev - 1e-12 && v <= 1.0 + 1e-12, "monotone, no overshoot");
            prev = v;
        }
        assert!(ease(0.1) > 0.3, "the curve front-loads the motion");
    }

    #[test]
    fn rotated_card_contains_inside_and_not_outside() {
        let f = CardFrame { centre: Point { x: 100.0, y: 100.0 }, angle_deg: 90.0, scale: 1.0 };
        // turned 90 degrees clockwise: the 78 x 98 card is now 98 wide and 78 tall
        assert!(f.contains(Point { x: 100.0 + 45.0, y: 100.0 }));
        assert!(!f.contains(Point { x: 100.0 + 55.0, y: 100.0 }));
        assert!(f.contains(Point { x: 100.0, y: 100.0 + 35.0 }));
        assert!(!f.contains(Point { x: 100.0, y: 100.0 + 45.0 }));
        let b = f.bounds();
        assert!((b.w - 98.0).abs() < 1e-6 && (b.h - 78.0).abs() < 1e-6);
    }

    #[test]
    fn grid_resolves_a_point_in_one_bucket_and_misses_empty_space() {
        let s = {
            let mut s = sheaf(5);
            s.toggle();
            finish(&mut s, Intent::Unfurl);
            s
        };
        assert_eq!(s.state(), SheafState::Unfurled);
        for (i, f) in s.arc_frames().iter().enumerate() {
            let hit = s.grid.hit(f.centre);
            assert!(hit.is_some() && hit.unwrap() <= i, "card {i}'s centre lands on card {i} or one above it");
        }
        assert_eq!(s.grid.hit(Point { x: 5.0, y: 5.0 }), None);
        // one bucket per 8 pt: every card touches ceil(w/8) x ceil(h/8)-ish buckets, never the whole desktop
        assert!(s.grid.cells.len() < (1920 / 8) * (1080 / 8) / 10, "buckets cover the cards, not the desktop");
    }

    #[test]
    fn interpolated_frame_hits_where_the_card_is_not_where_it_will_be() {
        let mut s = sheaf(5);
        s.toggle();
        s.tick(100); // t = 100 ms of the 260 ms unfurl
        let f = s.card_frame(0).expect("card 0 is on its way");
        let fin = s.arc_frames()[0];
        assert!(f.centre != fin.centre, "card 0 has not arrived at 100 ms");
        assert_eq!(s.hit(f.centre), Some(Target::Card(0)), "the interpolated position hits the card");
        // The curve front-loads the motion, so at 100 ms the card is close to its slot but not on it. A point on the far
        // (outward) edge of the FINAL rectangle is inside the final card and outside the card where it is drawn now.
        let dx = fin.centre.x - f.centre.x;
        let dy = fin.centre.y - f.centre.y;
        let dist = (dx * dx + dy * dy).sqrt();
        assert!(dist > 5.0, "the card has not reached its slot at 100 ms ({dist:.1} pt)");
        let (ux, uy) = arc::direction(fin.angle_deg);
        let far = Point { x: fin.centre.x + ux * 46.0, y: fin.centre.y + uy * 46.0 };
        assert!(fin.contains(far) && !f.contains(far), "the probe is in the final rectangle but not in the drawn one");
        assert_ne!(s.hit(far), Some(Target::Card(0)), "its final position (not yet reached) does not hit it");
        // ... and once the transition completes the grid (built against final positions) answers there
        finish(&mut s, Intent::Unfurl);
        assert_eq!(s.state(), SheafState::Unfurled);
        assert_eq!(s.hit(fin.centre), Some(Target::Card(0)));
    }

    #[test]
    fn vacated_position_stops_hitting_after_gather_starts() {
        let mut s = sheaf(5);
        s.toggle();
        finish(&mut s, Intent::Unfurl);
        let slot = s.arc_frames()[0].centre;
        assert_eq!(s.hit(slot), Some(Target::Card(0)));
        s.toggle(); // gather
        assert_eq!(s.state(), SheafState::Gathering);
        assert_eq!(s.hit(slot), Some(Target::Card(0)), "at t = 0 the card has not moved yet");
        s.tick(100);
        assert_ne!(s.hit(slot), Some(Target::Card(0)), "100 ms into the gather the card has left its slot");
        finish(&mut s, Intent::Gather);
        assert_eq!(s.state(), SheafState::Gathered);
        assert_eq!(s.hit(slot), None, "gathered: nothing at the vacated slot");
    }

    #[test]
    fn grid_is_rebuilt_exactly_once_per_transition() {
        let mut s = sheaf(5);
        assert_eq!(s.grid_rebuilds(), 0);
        s.toggle();
        assert_eq!(s.grid_rebuilds(), 1, "unfurl starts: one rebuild");
        // 288 ms: 260 ms plus the stagger of the last of five cards
        for _ in 0..29 {
            s.tick(10);
            for k in 0..50 {
                let _ = s.hit(Point { x: 800.0 + k as f64 * 5.0, y: 500.0 });
            }
        }
        assert_eq!(s.state(), SheafState::Unfurled);
        assert_eq!(s.grid_rebuilds(), 1, "hit tests and ticks never rebuild it");
        s.toggle();
        assert_eq!(s.grid_rebuilds(), 2, "gather starts: one more");
        s.tick(50);
        s.toggle(); // queued during the gather
        assert_eq!(s.grid_rebuilds(), 2, "a queued toggle is not a transition yet");
        finish(&mut s, Intent::Gather);
        assert_eq!(s.grid_rebuilds(), 3, "the queued unfurl starts at completion: its own rebuild");
        finish(&mut s, Intent::Unfurl);
        assert_eq!(s.grid_rebuilds(), 3);
    }

    #[test]
    fn tablet_is_the_tile_then_the_contracted_collapse_target() {
        let mut s = sheaf(5);
        let centre = tile().centre();
        let corner = Point { x: tile().x + 3.0, y: tile().y + 3.0 };
        assert_eq!(s.hit(corner), Some(Target::Tablet), "gathered: the whole tile");
        s.toggle();
        finish(&mut s, Intent::Unfurl);
        assert_eq!(s.hit(centre), Some(Target::Tablet), "unfurled: the contracted tablet at the centre");
        assert_ne!(s.hit(corner), Some(Target::Tablet), "the 0.55-scaled target no longer covers the tile corner");
    }

    #[test]
    fn reduced_motion_cards_sit_at_their_slots_during_the_transition() {
        let mut s = sheaf(5).with_reduced_motion(true);
        s.toggle();
        s.tick(40);
        for (i, f) in s.arc_frames().to_vec().iter().enumerate() {
            assert_eq!(s.card_frame(i), Some(*f), "card {i} is at its final slot, no interpolation");
        }
    }

    #[test]
    fn cards_are_dealt_from_their_own_backing_edge() {
        let mut s = sheaf(5);
        s.toggle();
        s.tick(UNFURL_MS_STAGGER_FIRST);
        let c = tile().centre();
        let f0 = s.card_frame(0).unwrap();
        assert!((f0.centre.x - c.x).abs() < 30.0 && f0.centre.y < c.y + 1.0, "card 0 starts above the tile centre, on the first edge");
    }

    const UNFURL_MS_STAGGER_FIRST: u32 = 1;

    #[test]
    fn a_click_on_the_tablet_gathers_when_unfurled_and_unfurls_when_gathered() {
        let mut s = sheaf(5);
        let centre = tile().centre();
        assert_eq!(s.click(centre), Some(Intent::Unfurl), "gathered: unfurl");
        finish(&mut s, Intent::Unfurl);
        assert_eq!(s.state(), SheafState::Unfurled);
        assert_eq!(s.click(centre), Some(Intent::Gather), "unfurled: the same point gathers");
        assert_eq!(s.state(), SheafState::Gathering);
        // a click outside the contracted tablet and every card does nothing
        finish(&mut s, Intent::Gather);
        assert_eq!(s.click(Point { x: 5.0, y: 5.0 }), None);
    }

    #[test]
    fn the_motion_constants_here_are_the_motion_tokens() {
        let t = sankasi_motion::sheaf::tokens();
        assert_eq!(TABLET_UNFURLED_SCALE, t.tablet_scale_unfurled);
        assert_eq!((UNFURL_STAGGER_MS as f64, UNFURL_STAGGER_CAP_MS as f64), (t.unfurl.stagger_ms, t.unfurl.stagger_cap_ms));
        assert_eq!((GATHER_STAGGER_MS as f64, GATHER_STAGGER_CAP_MS as f64), (t.gather.stagger_ms, t.gather.stagger_cap_ms));
        assert_eq!((UNFURL_MS as f64, GATHER_MS as f64), (t.unfurl.ms, t.gather.ms));
    }

    #[test]
    fn no_two_stacked_cards_coincide_even_past_three_backing_edges() {
        let mut s = sheaf(12);
        s.toggle();
        s.tick(1);
        let frames: Vec<_> = (0..12).filter_map(|i| s.card_frame(i)).collect();
        for a in 0..frames.len() {
            for b in a + 1..frames.len() {
                let (p, q) = (frames[a].centre, frames[b].centre);
                assert!(((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt() > 0.4, "cards {a} and {b} coincide");
            }
        }
    }

    /// BL2055: real pointer input during a transition per desktop-sheaf.md §7.1.
    /// A click at a card's interpolated centre at 100 ms of the 260 ms unfurl
    /// hits that card (the item opens); a click at its final centre (not yet
    /// reached) hits nothing for that card. The same holds in reverse for
    /// gather: the vacated arc slot stops hitting once the card has left it.
    #[test]
    fn bl2055_clicks_during_unfurl_and_gather_hit_the_interpolated_card_not_the_final_or_vacated_position() {
        let mut s = sheaf(5);
        // --- Unfurl ---
        s.toggle();
        s.tick(100); // 100 ms into the ~260 ms unfurl
        assert_eq!(s.state(), SheafState::Unfurling);
        let interp = s.card_frame(0).expect("card 0 is mid-flight at 100 ms");
        let fin = s.arc_frames()[0];
        assert!(interp.centre != fin.centre, "card 0 has not reached its final slot at 100 ms");
        // Click at the interpolated centre → the item opens (Target::Card(0)).
        assert_eq!(
            s.hit(interp.centre),
            Some(Target::Card(0)),
            "BL2055 unfurl: click at interpolated centre must open the card"
        );
        // A point on the far outward edge of the FINAL rectangle is inside
        // the final card but outside the card where it is drawn now (the
        // curve front-loads motion so at 100 ms the card is close but not
        // there). Clicking it must NOT open the card.
        let (ux, uy) = arc::direction(fin.angle_deg);
        let far = Point { x: fin.centre.x + ux * 46.0, y: fin.centre.y + uy * 46.0 };
        assert!(fin.contains(far), "probe is inside the final card rectangle");
        assert!(!interp.contains(far), "probe is outside the interpolated card rectangle");
        assert_ne!(
            s.hit(far),
            Some(Target::Card(0)),
            "BL2055 unfurl: click at final position (not yet reached) must NOT open the card"
        );
        // Complete the unfurl so we can test gather from the unfurled state.
        finish(&mut s, Intent::Unfurl);
        assert_eq!(s.state(), SheafState::Unfurled);
        // --- Gather ---
        s.toggle();
        assert_eq!(s.state(), SheafState::Gathering);
        let slot = s.arc_frames()[0].centre;
        // At t=0 the card has not moved yet — the slot still hits.
        assert_eq!(s.hit(slot), Some(Target::Card(0)), "BL2055 gather t=0: vacated slot still hits");
        s.tick(100); // 100 ms into the gather
        // The card has left its arc slot — clicking there opens nothing.
        assert_ne!(
            s.hit(slot),
            Some(Target::Card(0)),
            "BL2055 gather: vacated arc slot must NOT be clickable after the card has left"
        );
        // The card's interpolated position during gather IS clickable.
        let gather_interp = s.card_frame(0).expect("card 0 is mid-gather at 100 ms");
        assert_eq!(
            s.hit(gather_interp.centre),
            Some(Target::Card(0)),
            "BL2055 gather: click at interpolated centre must open the card"
        );
    }

    #[test]
    fn the_centre_of_every_card_hits_that_card_for_5_and_12_cards_even_where_they_overlap() {
        for n in [5usize, 12] {
            let mut s = sheaf(n);
            s.toggle();
            finish(&mut s, Intent::Unfurl);
            assert_eq!(s.state(), SheafState::Unfurled);
            for (i, f) in s.arc_frames().to_vec().iter().enumerate() {
                assert_eq!(s.hit(f.centre), Some(Target::Card(i)), "n = {n}: the centre of card {i} hits card {i}");
            }
            // where two cards overlap, the one whose centre is nearer wins, from either side
            let fr = s.arc_frames().to_vec();
            if n == 12 {
                let mid = Point { x: (fr[4].centre.x + fr[5].centre.x) / 2.0 + 0.01 * (fr[5].centre.x - fr[4].centre.x), y: (fr[4].centre.y + fr[5].centre.y) / 2.0 + 0.01 * (fr[5].centre.y - fr[4].centre.y) };
                assert!(fr[4].contains(mid) && fr[5].contains(mid), "cards 4 and 5 overlap at their midpoint");
                assert_eq!(s.hit(mid), Some(Target::Card(5)), "just past the midpoint card 5 is nearer");
            }
        }
    }
}
