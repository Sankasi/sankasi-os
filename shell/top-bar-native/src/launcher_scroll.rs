//! BL9939 (design review 15 Dec: "I need to see all apps by scrolling"): the launcher's app grid is one list of every app that scrolls freely
//! under the search field and above the footer row. The wheel moves a row a notch, two fingers move it with the fingers (the
//! compositor adds the momentum, and turns a finger's drag on the touchscreen into the same scroll), the keys bring the selected app
//! into view. A thin bar at the right shows the place while it moves and fades away after. Positions are in rows, fractional.

use crate::launcher_grid::{COLS, GAP, GRID_Y, PAD, TILE_H};
use std::time::{Duration, Instant};

pub const PITCH: f32 = TILE_H + GAP;
/// One wheel notch as wl_pointer.axis reports it, and the rows it moves.
pub const NOTCH: f32 = 15.0;
pub const NOTCH_ROWS: f32 = 1.0;
/// The overlay scrollbar: its width, its distance from the edge, its shortest length, and how long it stays and takes to fade.
pub const BAR_W: f32 = 4.0;
pub const BAR_EDGE: f32 = 5.0;
pub const BAR_MIN: f32 = 28.0;
pub const BAR_HOLD: Duration = Duration::from_millis(800);
pub const BAR_FADE: Duration = Duration::from_millis(220);

/// The height the grid is seen through in a grid part `ph` tall: from under the search field to the footer row.
pub fn viewport_h(ph: f32) -> f32 {
    (ph - GRID_Y).max(TILE_H)
}

/// The height of `n` tiles with the padding under the last row.
pub fn content_h(n: usize) -> f32 {
    n.div_ceil(COLS) as f32 * PITCH - GAP + PAD
}

/// The farthest position, where the last row stands above its padding; 0 when every app fits.
pub fn max_scroll(ph: f32, n: usize) -> f32 {
    if n == 0 { 0.0 } else { ((content_h(n) - viewport_h(ph)) / PITCH).max(0.0) }
}

/// `pos` moved as little as it takes to show the whole tile `sel`.
pub fn reveal(pos: f32, ph: f32, n: usize, sel: usize) -> f32 {
    let row = (sel.min(n.saturating_sub(1)) / COLS) as f32;
    let lowest = row + (TILE_H + GAP - viewport_h(ph)) / PITCH; // the position with the row at the bottom, a gap under it
    pos.min(row).max(lowest).clamp(0.0, max_scroll(ph, n))
}

/// The scrollbar's thumb (x, y, w, h) at `pos`, popup-local; None when every app fits.
pub fn thumb(pw: f32, ph: f32, n: usize, pos: f32) -> Option<(f32, f32, f32, f32)> {
    let max = max_scroll(ph, n);
    if max <= 0.0 {
        return None;
    }
    let (top, track) = (GRID_Y, viewport_h(ph) - 6.0);
    let h = (track * viewport_h(ph) / content_h(n)).clamp(BAR_MIN, track);
    Some((pw - BAR_EDGE - BAR_W, top + (track - h) * (pos / max).clamp(0.0, 1.0), BAR_W, h))
}

/// The tile under popup-local (x, y): inside the viewport only.
pub fn tile_at(x: f32, y: f32, pw: f32, ph: f32, pos: f32, n: usize) -> Option<usize> {
    if y >= GRID_Y + viewport_h(ph) {
        return None;
    }
    crate::launcher_grid::tile_at_scroll(x, y, pw, pos, rows_through(ph), n)
}

/// The rows that can show at once, the cut ones included.
pub fn rows_through(ph: f32) -> usize {
    (viewport_h(ph) / PITCH).ceil() as usize + 1
}

/// Where the grid is going: the position drawn eases to `target` (`launcher_grid::ease_scroll`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Scroller {
    pub target: f32,
    /// The tile last brought into view: a wheel scroll away from it is left alone until the selection moves.
    followed: Option<usize>,
    moved: Option<Instant>,
}

impl Scroller {
    fn to(&mut self, target: f32, now: Instant) -> bool {
        let changed = (target - self.target).abs() > 1e-4;
        if changed {
            self.target = target;
            self.moved = Some(now);
        }
        changed
    }

    /// A scroll event of `value` (wl_pointer.axis, down positive) over `n` apps: fingers move the grid by as many px, a wheel by
    /// rows. True when there was somewhere to go.
    pub fn scroll(&mut self, value: f64, fingers: bool, ph: f32, n: usize, now: Instant) -> bool {
        if !value.is_finite() || value == 0.0 {
            return false;
        }
        let rows = if fingers { value as f32 / PITCH } else { value as f32 / NOTCH * NOTCH_ROWS };
        self.to((self.target + rows).clamp(0.0, max_scroll(ph, n)), now)
    }

    /// Before each frame: the list may have changed (clamped), and the selected tile `sel`, when it is another one, comes into view.
    pub fn follow(&mut self, sel: Option<usize>, ph: f32, n: usize, now: Instant) {
        let target = match sel {
            Some(s) if self.followed != Some(s) => reveal(self.target, ph, n, s),
            _ => self.target.clamp(0.0, max_scroll(ph, n)),
        };
        self.followed = sel;
        self.to(target, now);
    }

    /// A key was pressed: the selection comes into view even when it stays where it is.
    pub fn key(&mut self) {
        self.followed = None;
    }

    /// The scrollbar's opacity, 0 to 1.
    pub fn bar_alpha(&self, now: Instant, reduce_motion: bool) -> f32 {
        let Some(t) = self.moved.map(|m| now.saturating_duration_since(m)) else { return 0.0 };
        if t <= BAR_HOLD {
            1.0
        } else if reduce_motion {
            0.0
        } else {
            (1.0 - (t - BAR_HOLD).as_secs_f32() / BAR_FADE.as_secs_f32()).max(0.0)
        }
    }

    /// Frames must keep coming: the bar is up or fading. Once it has gone it costs nothing.
    pub fn bar_showing(&self, now: Instant) -> bool {
        self.moved.is_some_and(|m| now.saturating_duration_since(m) <= BAR_HOLD + BAR_FADE + Duration::from_millis(50))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PH: f32 = 480.0;
    const PW: f32 = 584.0;

    /// Whether the whole tile `i` is inside the viewport at `pos`.
    fn whole(i: usize, pos: f32) -> bool {
        let y = ((i / COLS) as f32 - pos) * PITCH;
        y >= -0.1 && y + TILE_H <= viewport_h(PH) + 0.1
    }

    /// BL9939: 60 apps: the wheel and the fingers reach the last one and stop there; back up, the first.
    #[test]
    fn bl9939_the_wheel_and_the_fingers_reach_the_last_app() {
        let now = Instant::now();
        for (value, fingers) in [(15.0, false), (9.0, true)] {
            let mut s = Scroller::default();
            assert!(!whole(59, s.target));
            let mut seen = [false; 60];
            let mut turns = 0;
            loop {
                for (i, v) in seen.iter_mut().enumerate() {
                    *v |= whole(i, s.target);
                }
                if !s.scroll(value, fingers, PH, 60, now) {
                    break;
                }
                turns += 1;
                assert!(turns < 200);
            }
            assert!(whole(59, s.target) && seen.iter().all(|v| *v), "every app was whole on screen on the way ({fingers})");
            let (x, y) = (crate::launcher_grid::tile_rect(59 % COLS, PW).0 + 5.0, GRID_Y + ((59 / COLS) as f32 - s.target) * PITCH + 5.0);
            assert_eq!(tile_at(x, y, PW, PH, s.target, 60), Some(59), "and a click there finds it");
            while s.scroll(-value, fingers, PH, 60, now) {}
            assert_eq!(s.target, 0.0);
        }
    }

    /// The keys: each move shows the selected tile whole; a wheel scroll is not pulled back while the selection stays.
    #[test]
    fn bl9939_the_selection_comes_into_view_and_a_wheel_scroll_is_left_alone() {
        let now = Instant::now();
        let mut s = Scroller::default();
        let mut sel = 0;
        for key in [108, 108, 109, 109, 107, 103, 104, 102, 107] {
            let crate::launcher_grid::GridNav::Grid(i) = crate::launcher_grid::grid_nav(sel, key, 60, 3, 0) else { panic!() };
            sel = i;
            s.follow(Some(sel as usize), PH, 60, now);
            assert!(whole(sel as usize, s.target), "key {key}: tile {sel} at {}", s.target);
        }
        assert_eq!(sel, 59, "End reaches the last app");
        while s.scroll(-15.0, false, PH, 60, now) {}
        s.follow(Some(59), PH, 60, now);
        assert_eq!(s.target, 0.0, "the wheel's place stays");
        s.key();
        s.follow(Some(59), PH, 60, now);
        assert!(whole(59, s.target), "until a key is pressed");
        s.follow(None, PH, 10, now);
        assert_eq!(s.target, 0.0, "a shorter list is never scrolled past its end");
    }

    #[test]
    fn bl9939_the_bar_shows_while_scrolling_and_fades() {
        let now = Instant::now();
        let mut s = Scroller::default();
        assert_eq!(s.bar_alpha(now, false), 0.0);
        assert!(!s.scroll(15.0, false, PH, 14, now) && !s.bar_showing(now), "everything fits: nothing moves, no bar");
        assert!(thumb(PW, PH, 14, 0.0).is_none());
        s.scroll(15.0, false, PH, 60, now);
        assert_eq!(s.bar_alpha(now, false), 1.0);
        assert!((0.2..0.9).contains(&s.bar_alpha(now + BAR_HOLD + BAR_FADE / 2, false)));
        assert_eq!(s.bar_alpha(now + BAR_HOLD + BAR_FADE, false), 0.0);
        assert!(!s.bar_showing(now + Duration::from_secs(2)));
        let (a, b) = (thumb(PW, PH, 60, 0.0).unwrap(), thumb(PW, PH, 60, max_scroll(PH, 60)).unwrap());
        assert!(a.1 == GRID_Y && b.1 > a.1 && b.1 + b.3 <= PH && a.0 + a.2 < PW);
    }
}
