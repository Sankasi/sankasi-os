//! BL9650: touchscreen tap-to-click + drag-to-scroll for every toolkit app.
//!
//! BL9605 bound wl_touch so a touchscreen drag scrolls every app list. A tap
//! must still ACTIVATE (PC5: tapping the Settings sidebar did nothing): a
//! touch down+up that moved < 8 logical px and lifted within 300 ms is a
//! click at the down point — a BTN_LEFT (0x110) press+release preceded by a
//! pointer motion, exactly the event sequence a real pointer click delivers,
//! so every app's existing click handling works without per-app changes.
//! Scrolling starts only after the finger exceeds the 8 px slop, and once a
//! drag has begun it scrolls on EVERY motion until the finger lifts (the
//! first BL9650 attempt stopped scrolling after the slop-crossing motion).
//!
//! The gesture recogniser lives here, separate from the wl_touch dispatch, so
//! the exact shipped decision path is testable without a Wayland connection:
//! `window.rs`'s `Dispatch<wl_touch::WlTouch>` forwards every event here and
//! queues the returned `WindowEvent`s for the app.

use crate::window::WindowEvent;
use std::time::Instant;

/// Movement slop: a touch that stays within 8 logical px of its down point
/// can still be a tap; beyond it the gesture is a drag and scrolls.
pub const TAP_SLOP_PX: f64 = 8.0;
/// A tap lifts within 300 ms of the down; a longer press is not a click.
pub const TAP_MAX_MS: u128 = 300;
/// BTN_LEFT — the button code wl_pointer delivers and every app's click
/// handling matches (`button == 0x110`). The first BL9650 attempt emitted
/// `button: 1`, which no app handles, so taps still did nothing.
const BTN_LEFT: u32 = 0x110;

/// One touchscreen gesture: down → (motion…) → up, or cancel.
///
/// Tracks a single touch slot (the first finger down); other fingers are
/// ignored until it lifts, so a resting second finger cannot hijack or
/// prematurely end the gesture. `down` and `up` take the event time so tests
/// can drive the 300 ms boundary without sleeping.
#[derive(Default, Debug)]
pub struct TouchGesture {
    /// The wl_touch slot (id) of the finger this gesture tracks.
    slot: Option<i32>,
    /// Where the finger went down — the click point of a tap.
    origin: Option<(f64, f64)>,
    /// When the finger went down.
    down_at: Option<Instant>,
    /// The finger's last position, for scroll deltas.
    last: Option<(f64, f64)>,
    /// The finger exceeded the slop: this gesture is a drag, never a tap,
    /// even if it returns to the origin before lifting.
    dragging: bool,
}

impl TouchGesture {
    /// A finger went down at (x, y). Records the gesture and emits a pointer
    /// motion (hover); the button press is deferred until up proves it a tap,
    /// so a drag never presses on the row it started on. A second finger
    /// while one is tracked is ignored.
    pub fn down(&mut self, slot: i32, x: f64, y: f64, now: Instant) -> Vec<WindowEvent> {
        self.down_with_serial(slot, x, y, 0, now)
    }

    pub fn down_with_serial(&mut self, slot: i32, x: f64, y: f64, serial: u32, now: Instant) -> Vec<WindowEvent> {
        if self.slot.is_some() {
            return Vec::new();
        }
        self.slot = Some(slot);
        self.origin = Some((x, y));
        self.down_at = Some(now);
        self.last = Some((x, y));
        self.dragging = false;
        if serial == 0 {
            vec![WindowEvent::PointerMotion { x, y }]
        } else {
            vec![WindowEvent::TouchDown { serial, x, y }, WindowEvent::PointerMotion { x, y }]
        }
    }

    /// The finger moved to (x, y). Within the slop: hover only, no scroll.
    /// Past the slop the gesture becomes a drag and every motion from then on
    /// emits a scroll delta (positive dy = content moves up, i.e. towards the
    /// end of a list, matching the wheel) plus a pointer motion.
    pub fn motion(&mut self, slot: i32, x: f64, y: f64) -> Vec<WindowEvent> {
        if self.slot != Some(slot) {
            return Vec::new();
        }
        let Some((ox, oy)) = self.origin else { return Vec::new() };
        if !self.dragging {
            let dist_sq = (x - ox).powi(2) + (y - oy).powi(2);
            if dist_sq > TAP_SLOP_PX * TAP_SLOP_PX {
                self.dragging = true;
            }
        }
        let mut out = Vec::new();
        if self.dragging {
            if let Some((lx, ly)) = self.last {
                out.push(WindowEvent::Scroll { dx: lx - x, dy: ly - y });
            }
        }
        out.push(WindowEvent::PointerMotion { x, y });
        self.last = Some((x, y));
        out
    }

    /// The finger lifted. A gesture that never exceeded the slop and lifted
    /// within 300 ms is a tap: a full BTN_LEFT click (motion to the down
    /// point, press, release) — the same sequence a pointer click delivers,
    /// so the app's press/release handling activates the row under the finger.
    /// Otherwise the up just ends the drag. Either way the gesture resets.
    pub fn up(&mut self, slot: i32, now: Instant) -> Vec<WindowEvent> {
        if self.slot != Some(slot) {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let (Some(t0), Some((ox, oy)), Some((lx, ly))) = (self.down_at, self.origin, self.last) {
            let dist_sq = (lx - ox).powi(2) + (ly - oy).powi(2);
            let elapsed = now.saturating_duration_since(t0).as_millis();
            if !self.dragging && elapsed <= TAP_MAX_MS && dist_sq <= TAP_SLOP_PX * TAP_SLOP_PX {
                out.push(WindowEvent::PointerMotion { x: ox, y: oy });
                out.push(WindowEvent::PointerButton { button: BTN_LEFT, pressed: true });
                out.push(WindowEvent::PointerButton { button: BTN_LEFT, pressed: false });
            }
        }
        *self = Self::default();
        out
    }

    /// The compositor cancelled the touch (grab, surface gone): no click,
    /// no scroll, the gesture is forgotten.
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn t0() -> Instant {
        Instant::now()
    }

    fn buttons(events: &[WindowEvent]) -> Vec<(u32, bool)> {
        events
            .iter()
            .filter_map(|e| match e {
                WindowEvent::PointerButton { button, pressed } => Some((*button, *pressed)),
                _ => None,
            })
            .collect()
    }

    fn scrolls(events: &[WindowEvent]) -> Vec<(f64, f64)> {
        events
            .iter()
            .filter_map(|e| match e {
                WindowEvent::Scroll { dx, dy } => Some((*dx, *dy)),
                _ => None,
            })
            .collect()
    }

    /// BL9650: a quick touch down+up is a click at the down point — BTN_LEFT
    /// (0x110, the code every app matches), press then release, preceded by a
    /// motion to the point so the app hit-tests the right row.
    #[test]
    fn bl9650_tap_emits_a_left_click_at_the_down_point() {
        let mut g = TouchGesture::default();
        let start = t0();
        let down = g.down(0, 120.0, 240.0, start);
        assert!(matches!(down.as_slice(), [WindowEvent::PointerMotion { x, y }] if *x == 120.0 && *y == 240.0), "down only moves the pointer: {down:?}");
        assert!(buttons(&down).is_empty(), "no press until the gesture proves a tap");
        let up = g.up(0, start + Duration::from_millis(120));
        assert_eq!(buttons(&up), vec![(0x110, true), (0x110, false)], "a tap is a full BTN_LEFT press+release, not button 1 which no app handles");
        assert!(matches!(up.first(), Some(WindowEvent::PointerMotion { x, y }) if *x == 120.0 && *y == 240.0), "the click lands at the down point: {up:?}");
        assert!(scrolls(&up).is_empty(), "a tap never scrolls");
    }

    /// BL9650: movement within the 8 px slop is still a tap (a finger is not
    /// a stylus), and the click lands at the DOWN point, not the lift point.
    #[test]
    fn bl9650_a_tap_with_small_movement_still_clicks_at_the_down_point() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 200.0, start);
        let moved = g.motion(0, 103.0, 204.0); // 5 px from the origin
        assert!(scrolls(&moved).is_empty(), "within the slop nothing scrolls: {moved:?}");
        let up = g.up(0, start + Duration::from_millis(200));
        assert_eq!(buttons(&up), vec![(0x110, true), (0x110, false)]);
        assert!(matches!(up.first(), Some(WindowEvent::PointerMotion { x, y }) if *x == 100.0 && *y == 200.0));
    }

    /// BL9650 regression on BL9605: once the finger exceeds the slop, EVERY
    /// further motion scrolls. The first BL9650 attempt cleared the down
    /// tracking on the slop-crossing motion, so the rest of the drag emitted
    /// nothing and the list stopped after one delta.
    #[test]
    fn bl9650_drag_scrolls_on_every_motion_until_lift() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 300.0, start);
        let mut all = Vec::new();
        // 10 motions of 8 px upwards: the first stays within the slop (8 px
        // exactly), the rest are a drag and each must scroll.
        for i in 1..=10 {
            all.extend(g.motion(0, 100.0, 300.0 - 8.0 * i as f64));
        }
        let sc = scrolls(&all);
        assert_eq!(sc.len(), 9, "every motion past the slop scrolls, not just the first: {sc:?}");
        assert!(sc.iter().all(|&(dx, dy)| dx == 0.0 && dy == 8.0), "finger up = content towards the end (positive dy): {sc:?}");
        assert!(buttons(&all).is_empty(), "a drag never presses a button");
        let up = g.up(0, start + Duration::from_millis(400));
        assert!(buttons(&up).is_empty(), "lifting after a drag is not a click");
        assert!(scrolls(&up).is_empty());
    }

    /// BL9650: a drag that returns to its origin before lifting is still a
    /// drag — the slop decision is sticky, so no accidental click fires.
    #[test]
    fn bl9650_drag_back_to_origin_does_not_click() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 300.0, start);
        g.motion(0, 100.0, 260.0); // 40 px: a drag
        g.motion(0, 100.0, 300.0); // back to the origin
        let up = g.up(0, start + Duration::from_millis(150));
        assert!(buttons(&up).is_empty(), "a drag that returns to the origin is still a drag: {up:?}");
    }

    /// BL9650: a press held longer than 300 ms is not a tap (it is a hold,
    /// e.g. the start of a slow drag that never moved).
    #[test]
    fn bl9650_a_slow_press_is_not_a_tap() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 200.0, start);
        let up = g.up(0, start + Duration::from_millis(301));
        assert!(buttons(&up).is_empty(), "301 ms down is not a tap: {up:?}");
    }

    /// BL9650 boundaries: 8 px / 300 ms exactly is still a tap (the drag
    /// starts only PAST the slop), so every gesture is either a tap or a
    /// drag with no dead zone between them.
    #[test]
    fn bl9650_slop_and_time_boundaries_are_taps() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 200.0, start);
        g.motion(0, 108.0, 200.0); // exactly 8 px
        let up = g.up(0, start + Duration::from_millis(300)); // exactly 300 ms
        assert_eq!(buttons(&up), vec![(0x110, true), (0x110, false)], "8 px / 300 ms exactly is a tap");

        let mut g = TouchGesture::default();
        g.down(0, 100.0, 200.0, start);
        let past = g.motion(0, 108.5, 200.0); // past 8 px
        assert_eq!(scrolls(&past).len(), 1, "past the slop the gesture scrolls");
        let up = g.up(0, start + Duration::from_millis(100));
        assert!(buttons(&up).is_empty(), "past the slop it is a drag, however quick");
    }

    /// BL9650: a cancelled touch (compositor grab, surface gone) emits no
    /// click and forgets the gesture; the following up is a no-op.
    #[test]
    fn bl9650_cancel_emits_nothing_and_clears() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 200.0, start);
        g.cancel();
        let up = g.up(0, start + Duration::from_millis(50));
        assert!(up.is_empty(), "up after cancel does nothing: {up:?}");
    }

    /// BL9650: a second finger does not hijack the tracked gesture: its
    /// down/motion/up are ignored until the first finger lifts.
    #[test]
    fn bl9650_second_finger_is_ignored() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 200.0, start);
        assert!(g.down(1, 400.0, 500.0, start).is_empty(), "a second down does not restart the gesture");
        assert!(g.motion(1, 400.0, 400.0).is_empty(), "the second finger's motion does not scroll");
        assert!(g.up(1, start + Duration::from_millis(50)).is_empty(), "the second finger's up does not click");
        let up = g.up(0, start + Duration::from_millis(120));
        assert_eq!(buttons(&up), vec![(0x110, true), (0x110, false)], "the first finger still taps");
    }

    /// BL9650: gestures are sequential — after a drag ends, the next tap
    /// works (no stale drag state swallows it).
    #[test]
    fn bl9650_tap_after_a_drag_works() {
        let mut g = TouchGesture::default();
        let start = t0();
        g.down(0, 100.0, 300.0, start);
        g.motion(0, 100.0, 250.0);
        g.up(0, start + Duration::from_millis(400));
        let start2 = start + Duration::from_millis(500);
        g.down(0, 120.0, 240.0, start2);
        let up = g.up(0, start2 + Duration::from_millis(100));
        assert_eq!(buttons(&up), vec![(0x110, true), (0x110, false)], "the tap after a drag clicks: {up:?}");
    }
}
