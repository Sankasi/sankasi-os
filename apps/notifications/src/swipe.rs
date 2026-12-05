//! Swiping or flicking a toast away: the gesture (a press on a card dragged sideways), what releasing it means (a click, a
//! dismissal or a spring back), the velocity of a flick, and the eased settle after the release. Pure, with the clock passed in,
//! so the toast surface only has to feed it pointer events.

use std::time::{Duration, Instant};

/// Sideways movement (px) before a press on a card becomes a drag; below it, releasing is a click.
pub const SLOP: i32 = 6;
/// A release this far from rest dismisses the toast.
pub const DISMISS_DISTANCE: i32 = 96;
/// A release moving at least this fast (px/s) in the direction of the drag dismisses it too: a flick.
pub const FLICK_VELOCITY: f32 = 700.0;
/// The fly-out after a dismissal: the registry's `toast.exit` (135 ms).
pub const FLY_MS: u64 = crate::model::TOAST_EXIT_MS;
/// The spring back to rest when a drag was let go too early (`motion.duration.fast`).
pub const SPRING_MS: u64 = 140;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Release {
    /// Barely moved: a click on the card.
    Click,
    /// Thrown away to the left (-1) or right (+1).
    Dismiss(i32),
    SpringBack,
}

/// One press-drag-release on a toast.
#[derive(Clone, Debug)]
pub struct Gesture {
    pub id: u32,
    start: (i32, i32),
    /// How far the card is from rest (px, + to the right).
    pub offset: i32,
    pub active: bool,
    /// Recent (x, time ms) samples, for the velocity of the release.
    samples: Vec<(i32, u64)>,
}

impl Gesture {
    pub fn new(id: u32, at: (i32, i32), t_ms: u64) -> Self {
        Gesture { id, start: at, offset: 0, active: false, samples: vec![(at.0, t_ms)] }
    }

    /// The pointer moved to (`x`, `y`) at `t_ms`: past the slop and mostly sideways it is a drag, and the card follows.
    pub fn motion(&mut self, x: i32, y: i32, t_ms: u64) {
        let (dx, dy) = (x - self.start.0, y - self.start.1);
        if !self.active && dx.abs() > SLOP && dx.abs() >= dy.abs() {
            self.active = true;
        }
        if self.active {
            self.offset = dx;
        }
        self.samples.push((x, t_ms));
        if self.samples.len() > 8 {
            self.samples.remove(0);
        }
    }

    /// Sideways speed (px/s) over the last 80 ms of movement before the release at `t_ms`.
    pub fn velocity(&self, t_ms: u64) -> f32 {
        let recent: Vec<&(i32, u64)> = self.samples.iter().filter(|(_, t)| t_ms.saturating_sub(*t) <= 80).collect();
        let (Some(first), Some(last)) = (recent.first(), recent.last()) else { return 0.0 };
        let dt = last.1.saturating_sub(first.1);
        if dt < 8 {
            return 0.0;
        }
        (last.0 - first.0) as f32 * 1000.0 / dt as f32
    }

    /// What letting go at `t_ms` means.
    pub fn release(&self, t_ms: u64) -> Release {
        if !self.active {
            return Release::Click;
        }
        let v = self.velocity(t_ms);
        let same_way = |a: f32, b: i32| a != 0.0 && b != 0 && (a > 0.0) == (b > 0);
        if self.offset.abs() >= DISMISS_DISTANCE {
            return Release::Dismiss(self.offset.signum());
        }
        if v.abs() >= FLICK_VELOCITY && same_way(v, self.offset) {
            return Release::Dismiss(self.offset.signum());
        }
        Release::SpringBack
    }
}

/// The glide after a release: from where the card was to where it ends (off the surface for a dismissal, rest otherwise).
#[derive(Clone, Copy, Debug)]
pub struct Settle {
    pub from: i32,
    pub to: i32,
    pub started: Instant,
    pub dismiss: bool,
    /// BL2555: an action slide-out runs 80 ms on the standard curve instead of the swipe's own timings.
    pub action: bool,
}

/// BL2555 (docs/design/installer-and-notifications.md 5.3): a notification whose action was clicked slides off to the right in
/// 80 ms (`instant`), on cubic-bezier(0.2, 0.8, 0.2, 1).
pub const ACTION_SLIDE_MS: u64 = 80;

/// The standard curve cubic-bezier(0.2, 0.8, 0.2, 1) at progress `t`.
pub fn standard_ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let bez = |a: f64, b: f64, u: f64| 3.0 * (1.0 - u).powi(2) * u * a + 3.0 * (1.0 - u) * u * u * b + u.powi(3);
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if bez(0.2, 0.2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(0.8, 1.0, 0.5 * (lo + hi))
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

impl Settle {
    pub fn new(from: i32, to: i32, dismiss: bool, now: Instant) -> Self {
        Settle { from, to, started: now, dismiss, action: false }
    }
    /// BL2555: the slide-out after an action button was clicked.
    pub fn action_slide_out(from: i32, to: i32, now: Instant) -> Self {
        Settle { from, to, started: now, dismiss: true, action: true }
    }
    fn duration(&self) -> Duration {
        Duration::from_millis(if self.action { ACTION_SLIDE_MS } else if self.dismiss { FLY_MS } else { SPRING_MS })
    }
    pub fn finished(&self, now: Instant, reduce_motion: bool) -> bool {
        reduce_motion || now.saturating_duration_since(self.started) >= self.duration()
    }
    /// The card's offset now: eased from `from` to `to` (at once under Reduce motion).
    pub fn offset(&self, now: Instant, reduce_motion: bool) -> i32 {
        if self.finished(now, reduce_motion) {
            return self.to;
        }
        let t = now.saturating_duration_since(self.started).as_secs_f64() / self.duration().as_secs_f64();
        (self.from as f64 + (self.to - self.from) as f64 * if self.action { standard_ease(t) } else { ease_out(t) }).round() as i32
    }
}

/// How visible a card dragged `offset` px from rest is: 1 at rest, fading to 0 by 80 % of the card's width.
pub fn swipe_alpha(offset: i32, width: i32) -> f32 {
    (1.0 - offset.abs() as f32 / (width as f32 * 0.8)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drag(g: &mut Gesture, points: &[(i32, i32, u64)]) {
        for &(x, y, t) in points {
            g.motion(x, y, t);
        }
    }

    #[test]
    fn a_press_that_barely_moves_is_a_click() {
        let mut g = Gesture::new(1, (100, 50), 0);
        drag(&mut g, &[(103, 51, 20), (104, 51, 40)]);
        assert!(!g.active && g.offset == 0);
        assert_eq!(g.release(60), Release::Click);
    }

    #[test]
    fn a_sideways_drag_follows_the_pointer_and_a_vertical_one_is_not_a_swipe() {
        let mut g = Gesture::new(1, (100, 50), 0);
        drag(&mut g, &[(120, 52, 30), (150, 53, 60)]);
        assert!(g.active);
        assert_eq!(g.offset, 50);
        let mut v = Gesture::new(2, (100, 50), 0);
        drag(&mut v, &[(103, 90, 30), (104, 130, 60)]);
        assert!(!v.active, "mostly vertical");
    }

    #[test]
    fn far_enough_dismisses_slowly_and_a_short_fast_flick_dismisses_too() {
        // slow drag to 110 px, held: dismissed to the right
        let mut g = Gesture::new(1, (0, 0), 0);
        drag(&mut g, &[(40, 0, 400), (110, 0, 800)]);
        assert_eq!(g.release(1500), Release::Dismiss(1), "past the distance, even at rest");
        // 50 px in 40 ms = 1250 px/s: a flick
        let mut f = Gesture::new(2, (0, 0), 0);
        drag(&mut f, &[(10, 0, 0), (30, 0, 20), (50, 0, 40)]);
        assert!(f.velocity(45) > FLICK_VELOCITY);
        assert_eq!(f.release(45), Release::Dismiss(1));
        // left works the same
        let mut l = Gesture::new(3, (200, 0), 0);
        drag(&mut l, &[(190, 0, 0), (170, 0, 20), (150, 0, 40)]);
        assert_eq!(l.release(45), Release::Dismiss(-1));
    }

    #[test]
    fn a_short_slow_drag_springs_back_and_so_does_a_flick_the_wrong_way() {
        let mut g = Gesture::new(1, (0, 0), 0);
        drag(&mut g, &[(30, 0, 300), (50, 0, 600)]);
        assert_eq!(g.release(900), Release::SpringBack);
        // dragged right to +40, then flicked back left quickly: not a dismissal
        let mut b = Gesture::new(2, (0, 0), 0);
        drag(&mut b, &[(80, 0, 100), (60, 0, 110), (40, 0, 120)]);
        assert!(b.velocity(125) < -FLICK_VELOCITY && b.offset > 0);
        assert_eq!(b.release(125), Release::SpringBack, "the flick is against the drag");
    }

    #[test]
    fn the_settle_eases_to_its_end_and_is_instant_when_reduced() {
        let t0 = Instant::now();
        let fly = Settle::new(100, 380, true, t0);
        assert_eq!(fly.offset(t0, false), 100);
        let mid = fly.offset(t0 + Duration::from_millis(40), false);
        assert!(mid > 100 && mid < 380, "{mid}");
        assert_eq!(fly.offset(t0 + Duration::from_millis(FLY_MS), false), 380);
        assert!(fly.finished(t0 + Duration::from_millis(FLY_MS), false));
        let back = Settle::new(60, 0, false, t0);
        assert!(back.offset(t0 + Duration::from_millis(50), false) < 60);
        assert_eq!(back.offset(t0 + Duration::from_millis(SPRING_MS), false), 0);
        assert!(back.finished(t0, true) && back.offset(t0, true) == 0, "Reduce motion: at once");
    }

    #[test]
    fn a_dragged_card_fades_as_it_leaves() {
        assert_eq!(swipe_alpha(0, 348), 1.0);
        assert!(swipe_alpha(100, 348) < 1.0 && swipe_alpha(100, 348) > swipe_alpha(200, 348));
        assert_eq!(swipe_alpha(-300, 348), 0.0);
        assert_eq!(swipe_alpha(150, 348), swipe_alpha(-150, 348));
    }

    /// BL2555: the slide-out after an action click is 80 ms on the standard curve, off to the right, and instant under Reduce motion.
    #[test]
    fn bl2555_action_slide_out_is_80ms_on_the_standard_curve() {
        let t0 = Instant::now();
        let s = Settle::action_slide_out(0, 380, t0);
        assert!(s.dismiss);
        assert_eq!(s.offset(t0, false), 0);
        assert!(!s.finished(t0 + Duration::from_millis(ACTION_SLIDE_MS - 1), false));
        assert!(s.finished(t0 + Duration::from_millis(ACTION_SLIDE_MS), false), "gone at 80 ms");
        assert_eq!(s.offset(t0 + Duration::from_millis(ACTION_SLIDE_MS), false), 380);
        let xs: Vec<i32> = (0..=80).step_by(8).map(|ms| s.offset(t0 + Duration::from_millis(ms), false)).collect();
        assert!(xs.windows(2).all(|p| p[1] >= p[0]), "it only moves right: {xs:?}");
        assert!(xs[5] > xs[1], "{xs:?}");
        assert!(standard_ease(0.0).abs() < 1e-9 && (standard_ease(1.0) - 1.0).abs() < 1e-9);
        assert!(standard_ease(0.5) > 0.5, "cubic-bezier(0.2, 0.8, 0.2, 1) is front-loaded");
        assert_eq!(s.offset(t0, true), 380, "Reduce motion: removed at once");
    }
}
