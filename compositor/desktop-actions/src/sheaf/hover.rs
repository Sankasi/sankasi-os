//! Card hover (desktop-sheaf.md section 7.3): hovering an unfurled card raises it 6pt along its outward normal and lifts
//! its shadow (18pt / 0.22 to 26pt / 0.28) over 120ms; leaving returns it the same way. There is no preview panel, no
//! second thumbnail and no extra surface: hover changes two numbers on a card that already exists.
//!
//! The duration and the curve are the motion registry's `sheaf.card.hover` event (`sankasi_motion::plan`), with Reduce
//! Motion resolved there too (instant). A reversal retargets from the value on screen: the new run starts at the current
//! presentation value, so nothing jumps, and it takes the part of the 120ms that the remaining distance is.

use super::arc::{direction, Point};
use super::hit::CardFrame;
use sankasi_motion::{plan, Plan, Settings};

/// Hover raise along the outward normal, points.
pub const HOVER_RAISE_PT: f64 = 6.0;
/// The motion event holding the hover duration and curve.
pub const HOVER_EVENT: &str = "sheaf.card.hover";
/// Shadow at rest and hovered: (blur pt, alpha). Rest is the card shadow of section 4.1.
pub const SHADOW_REST: (f64, f64) = (18.0, 0.22);
pub const SHADOW_HOVER: (f64, f64) = (26.0, 0.28);

/// One card hover value, 0 (at rest) to 1 (fully hovered), on its way somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    from: f64,
    to: f64,
    /// milliseconds into this run
    elapsed: f64,
    /// this run length: the full duration scaled by the distance it covers
    length: f64,
}

impl Run {
    fn at_rest(v: f64) -> Run {
        Run { from: v, to: v, elapsed: 0.0, length: 0.0 }
    }
}

/// Per-card hover for one sheaf.
#[derive(Clone, Debug)]
pub struct CardHover {
    runs: Vec<Run>,
    /// The card the pointer is on.
    target: Option<usize>,
    plan: Plan,
}

impl CardHover {
    /// `reduce_motion`: the OS Reduce Motion setting, resolved by the motion registry.
    pub fn new(n_cards: usize, reduce_motion: bool) -> Self {
        CardHover { runs: vec![Run::at_rest(0.0); n_cards], target: None, plan: plan(HOVER_EVENT, &Settings::with_os_reduce(reduce_motion)) }
    }

    pub fn n_cards(&self) -> usize {
        self.runs.len()
    }

    /// The hover duration in milliseconds, from the registry (0 under Reduce Motion).
    pub fn duration_ms(&self) -> f64 {
        if self.plan.animates() { self.plan.duration_ms } else { 0.0 }
    }

    /// The pointer is on card `i` (None: on no card). Only one card is hovered at a time. Every card whose goal changes
    /// retargets from its value on screen.
    pub fn set_target(&mut self, i: Option<usize>) {
        let new = i.filter(|&i| i < self.runs.len());
        if new == self.target {
            return;
        }
        self.target = new;
        let d = self.duration_ms();
        for k in 0..self.runs.len() {
            let to = if Some(k) == new { 1.0 } else { 0.0 };
            let now = self.value(k);
            if self.runs[k].to != to {
                self.runs[k] = if d <= 0.0 { Run::at_rest(to) } else { Run { from: now, to, elapsed: 0.0, length: d * (to - now).abs() } };
            }
        }
    }

    pub fn target(&self) -> Option<usize> {
        self.target
    }

    /// Advance `dt_ms`.
    pub fn tick(&mut self, dt_ms: f64) {
        for r in &mut self.runs {
            r.elapsed = (r.elapsed + dt_ms).min(r.length);
        }
    }

    /// The hover value of card `i` on screen now, 0..=1: the registry curve over the run.
    pub fn value(&self, i: usize) -> f64 {
        let Some(r) = self.runs.get(i) else { return 0.0 };
        if r.length <= 0.0 || r.elapsed >= r.length {
            return r.to;
        }
        r.from + (r.to - r.from) * self.plan.curve.eval(r.elapsed / r.length)
    }

    /// Drawn lift of card `i` along its outward normal, points (0..=6).
    pub fn raise(&self, i: usize) -> f64 {
        HOVER_RAISE_PT * self.value(i)
    }

    /// Shadow of card `i` now: (blur pt, alpha), between the rest and hovered values.
    pub fn shadow(&self, i: usize) -> (f64, f64) {
        let e = self.value(i);
        (SHADOW_REST.0 + (SHADOW_HOVER.0 - SHADOW_REST.0) * e, SHADOW_REST.1 + (SHADOW_HOVER.1 - SHADOW_REST.1) * e)
    }

    /// Card `i` frame with the hover lift applied: moved `raise` points along the outward normal of its arc angle.
    pub fn lifted(&self, i: usize, frame: CardFrame) -> CardFrame {
        let (nx, ny) = direction(frame.angle_deg);
        let r = self.raise(i);
        CardFrame { centre: Point { x: frame.centre.x + nx * r, y: frame.centre.y + ny * r }, ..frame }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheaf::arc::Rect;
    use crate::sheaf::hit::{CardFrame, SheafHit};
    use crate::sheaf::state::SheafState;

    const FRAME_MS: f64 = 1000.0 / 60.0;

    fn unfurled() -> SheafHit {
        let mut h = SheafHit::new(Rect::new(900.0, 600.0, 88.0, 88.0), Rect::new(0.0, 0.0, 1920.0, 1080.0), 96.0, 12);
        h.toggle();
        for _ in 0..40 {
            h.tick(16);
        }
        assert_eq!(h.state(), SheafState::Unfurled);
        h
    }

    fn dist(a: Point, b: Point) -> f64 {
        ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
    }

    #[test]
    fn bl1653_hover_raises_the_card_6pt_along_its_outward_normal_in_120ms() {
        let h = unfurled();
        let rest = h.card_frame(3).unwrap();
        let mut hv = CardHover::new(12, false);
        assert_eq!(hv.duration_ms(), 120.0, "the registry duration of sheaf.card.hover");
        hv.set_target(Some(3));
        let mut t = 0.0;
        while t + FRAME_MS < hv.duration_ms() {
            hv.tick(FRAME_MS);
            t += FRAME_MS;
        }
        assert!(hv.raise(3) < 6.0 - 1e-9, "not there before 120 ms (at {t:.1} ms: {})", hv.raise(3));
        hv.tick(FRAME_MS); // the frame that crosses 120 ms
        let lifted = hv.lifted(3, rest);
        assert!((hv.raise(3) - 6.0).abs() < 1e-9, "reaches 6pt by the first frame at or after 120 ms");
        assert!((dist(lifted.centre, rest.centre) - 6.0).abs() < 1e-9);
        // the displacement points along the outward normal of the card's arc angle
        let (nx, ny) = direction(rest.angle_deg);
        let (dx, dy) = (lifted.centre.x - rest.centre.x, lifted.centre.y - rest.centre.y);
        assert!((dx - 6.0 * nx).abs() < 1e-9 && (dy - 6.0 * ny).abs() < 1e-9);
        // outward = away from the tile centre
        let c = h.tile().centre();
        assert!(dist(lifted.centre, c) > dist(rest.centre, c));
        // and the other cards did not move
        assert_eq!(hv.raise(4), 0.0);
    }

    #[test]
    fn bl1653_the_shadow_layer_changes_18_022_to_26_028() {
        let mut hv = CardHover::new(12, false);
        assert_eq!(hv.shadow(0), (18.0, 0.22));
        hv.set_target(Some(0));
        for _ in 0..8 {
            hv.tick(FRAME_MS);
        }
        let (blur, alpha) = hv.shadow(0);
        assert!((blur - 26.0).abs() < 1e-9 && (alpha - 0.28).abs() < 1e-9, "{blur} {alpha}");
        let mut half = CardHover::new(12, false);
        half.set_target(Some(0));
        half.tick(60.0);
        let (b, a) = half.shadow(0);
        assert!(b > 18.0 && b < 26.0 && a > 0.22 && a < 0.28, "mid-hover shadow is between the two ({b}, {a})");
    }

    #[test]
    fn bl1653_reversal_mid_hover_is_continuous() {
        let mut hv = CardHover::new(12, false);
        hv.set_target(Some(2));
        for _ in 0..3 {
            hv.tick(FRAME_MS);
        }
        let before = hv.raise(2);
        hv.set_target(None);
        assert_eq!(hv.raise(2), before, "leaving changes nothing at the instant of the reversal");
        let mut last = before;
        for _ in 0..8 {
            hv.tick(FRAME_MS);
            let now = hv.raise(2);
            assert!(now <= last, "it returns monotonically");
            assert!((last - now).abs() < 2.5, "no jump between frames ({last} -> {now})");
            last = now;
        }
        assert_eq!(last, 0.0);
        // moving to a neighbour: one card leaves while the other arrives; one hovered at a time
        let mut m = CardHover::new(12, false);
        m.set_target(Some(1));
        m.tick(60.0);
        m.set_target(Some(2));
        m.tick(30.0);
        assert!(m.value(1) < 0.5 && m.value(2) > 0.0);
    }

    #[test]
    fn bl1653_hover_creates_no_extra_surface_or_card() {
        let h = unfurled();
        let frames_before = h.arc_frames().len();
        let grid_before = h.grid_rebuilds();
        let mut hv = CardHover::new(h.n_cards(), false);
        for i in [0usize, 5, 11] {
            hv.set_target(Some(i));
            for _ in 0..10 {
                hv.tick(FRAME_MS);
            }
            let _: CardFrame = hv.lifted(i, h.card_frame(i).unwrap());
        }
        assert_eq!(hv.n_cards(), 12, "no hover-preview card was added");
        assert_eq!(h.arc_frames().len(), frames_before);
        assert_eq!(h.grid_rebuilds(), grid_before, "hover does not rebuild the hit grid");
        assert_eq!(h.state(), SheafState::Unfurled);
    }

    #[test]
    fn bl1653_reduced_motion_hover_is_instant() {
        let mut hv = CardHover::new(4, true);
        hv.set_target(Some(1));
        assert_eq!(hv.raise(1), 6.0);
        hv.set_target(None);
        assert_eq!(hv.raise(1), 0.0);
    }
}
