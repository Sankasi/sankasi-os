//! BL9796 (owner, PC5): kinetic two-finger scrolling. No client here coasts by itself: the Sankasi toolkit scrolls by each
//! axis event and ignores axis_stop, and Chromium on X11 (Chrome, Slack, Claude Desktop) has no touchpad fling. So the
//! compositor coasts, as macOS does: when the fingers lift while still moving, the scroll goes on with the speed they had
//! and slows down by friction, and the finger scroll's axis_stop is sent when it comes to rest. A client that does coast on
//! axis_stop (GTK) sees it at almost no speed, so nothing coasts twice. Fingers put back on the touchpad (libinput's hold
//! gesture), another scroll, a click or the pointer leaving the window stop it at once.
use crate::state::{ScrollEvent, ScrollSource, WindowId};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The finger movement that counts for the speed at lift: the last 100 ms of it.
const WINDOW: Duration = Duration::from_millis(100);
/// Fingers that rested this long before lifting do not throw.
const REST: Duration = Duration::from_millis(60);
/// The slowest lift that coasts, and the speed at which coasting ends (scroll units a second).
pub const START_SPEED: f64 = 150.0;
pub const END_SPEED: f64 = 20.0;
/// The fastest throw (units a second).
const MAX_SPEED: f64 = 8000.0;
/// Friction: the speed falls to 1/e in this time (macOS's momentum lasts about a second and a half from a brisk flick).
pub const TAU: f64 = 0.33;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coast {
    pub vx: f64,
    pub vy: f64,
    pub last: Instant,
    pub target: Option<WindowId>,
}

#[derive(Debug, Default)]
pub struct Kinetic {
    samples: VecDeque<(Instant, f64, f64)>,
    pub coast: Option<Coast>,
    /// BL10033: what the scroll in progress and its coast are multiplied by on their way to the client (None: 1). The speeds above are the
    /// finger's, whatever the client's unit is.
    pub gain: Option<f64>,
}

/// What becomes of a libinput scroll event.
#[derive(Debug, PartialEq)]
pub enum OnScroll {
    /// Hand it to the client as it is.
    Pass,
    /// The fingers lifted at speed: the stop is held back, the scroll coasts.
    Coasting,
}

fn is_stop(sc: &ScrollEvent) -> bool {
    sc.v.unwrap_or(0.0) == 0.0 && sc.h.unwrap_or(0.0) == 0.0
}

impl Kinetic {
    pub fn active(&self) -> bool {
        self.coast.is_some()
    }

    /// A scroll from the device. Any scroll stops a coast (the new one takes over).
    pub fn on_scroll(&mut self, sc: &ScrollEvent, target: Option<WindowId>, now: Instant) -> OnScroll {
        self.coast = None;
        if sc.source != ScrollSource::Finger {
            self.samples.clear();
            return OnScroll::Pass;
        }
        if !is_stop(sc) {
            self.samples.push_back((now, sc.h.unwrap_or(0.0), sc.v.unwrap_or(0.0)));
            while self.samples.front().is_some_and(|(t, ..)| now.duration_since(*t) > WINDOW) {
                self.samples.pop_front();
            }
            return OnScroll::Pass;
        }
        // the fingers lifted
        let samples = std::mem::take(&mut self.samples);
        let (Some(first), Some(last)) = (samples.front(), samples.back()) else { return OnScroll::Pass };
        if now.duration_since(last.0) > REST || samples.len() < 2 {
            return OnScroll::Pass;
        }
        // the distance over the time it took: the first sample's delta happened in the interval before it
        let span = now.duration_since(first.0).as_secs_f64().max(0.008);
        let (dx, dy) = samples.iter().fold((0.0, 0.0), |(x, y), s| (x + s.1, y + s.2));
        let (mut vx, mut vy) = (dx / span, dy / span);
        let speed = vx.hypot(vy);
        if speed < START_SPEED {
            return OnScroll::Pass;
        }
        if speed > MAX_SPEED {
            (vx, vy) = (vx * MAX_SPEED / speed, vy * MAX_SPEED / speed);
        }
        self.coast = Some(Coast { vx, vy, last: now, target });
        OnScroll::Coasting
    }

    /// The next step of a coast at `now`: the scroll to send, and the axis_stop when it has come to rest (the coast then
    /// ends). None when nothing coasts.
    pub fn step(&mut self, now: Instant) -> Option<(ScrollEvent, bool)> {
        let c = self.coast.as_mut()?;
        let dt = now.saturating_duration_since(c.last).as_secs_f64();
        if dt <= 0.0 {
            return None;
        }
        // exact over dt: v(t) = v0 e^(-t/tau), distance = v0 tau (1 - e^(-dt/tau))
        let k = (-dt / TAU).exp();
        let (dx, dy) = (c.vx * TAU * (1.0 - k), c.vy * TAU * (1.0 - k));
        c.vx *= k;
        c.vy *= k;
        c.last = now;
        let done = c.vx.hypot(c.vy) < END_SPEED;
        if done {
            self.coast = None;
        }
        Some((ScrollEvent { source: ScrollSource::Finger, v: Some(dy), h: Some(dx), v120: None, h120: None }, done))
    }

    /// Fingers on the touchpad again, a click, the pointer gone to another window: the coast stops where it is. True when
    /// one was coasting (its client is then owed the axis_stop).
    pub fn stop(&mut self) -> Option<Coast> {
        self.samples.clear();
        self.coast.take()
    }
}

/// The axis_stop of a finger scroll.
pub fn stop_event() -> ScrollEvent {
    ScrollEvent { source: ScrollSource::Finger, v: Some(0.0), h: Some(0.0), v120: None, h120: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finger(v: f64) -> ScrollEvent {
        ScrollEvent { source: ScrollSource::Finger, v: Some(v), h: None, v120: None, h120: None }
    }

    /// A swipe as libinput reports it on PC5: +7 units every 8 ms, then the lift (v = 0).
    fn swipe(k: &mut Kinetic, t0: Instant, n: u32, pause_ms: u64) -> (OnScroll, Instant) {
        for i in 0..n {
            assert_eq!(k.on_scroll(&finger(7.0), Some(WindowId(5)), t0 + Duration::from_millis(8 * i as u64)), OnScroll::Pass);
        }
        let lift = t0 + Duration::from_millis(8 * n as u64 + pause_ms);
        (k.on_scroll(&finger(0.0), Some(WindowId(5)), lift), lift)
    }

    #[test]
    fn bl9796_b_a_flick_coasts_and_slows_to_rest_then_stops() {
        let mut k = Kinetic::default();
        let (r, lift) = swipe(&mut k, Instant::now(), 28, 0);
        assert_eq!(r, OnScroll::Coasting, "the lift's axis_stop is held back");
        let v0 = k.coast.unwrap().vy;
        assert!((700.0..1000.0).contains(&v0), "the speed of the fingers: 7 units / 8 ms = 875/s, got {v0}");
        // 60 fps until it rests
        let (mut t, mut total, mut frames, mut last_step) = (lift, 0.0, 0, f64::MAX);
        loop {
            t += Duration::from_micros(16_667);
            let (sc, done) = k.step(t).expect("coasting");
            let d = sc.v.unwrap();
            assert!(d > 0.0 && d <= last_step, "the same way as the fingers, slowing down");
            last_step = d;
            total += d;
            frames += 1;
            if done {
                break;
            }
        }
        assert!(!k.active());
        // v0 * tau less what is left below the end speed
        assert!((total - (v0 - END_SPEED) * TAU).abs() < 2.0, "coasted {total}");
        let secs = frames as f64 / 60.0;
        assert!((0.6..1.8).contains(&secs), "about a second, like macOS: {secs} s");
        assert!(k.step(t + Duration::from_millis(16)).is_none());
    }

    #[test]
    fn bl9796_c_slow_or_rested_fingers_do_not_coast() {
        let mut k = Kinetic::default();
        // fingers that stopped and rested before lifting
        assert_eq!(swipe(&mut k, Instant::now(), 28, 120).0, OnScroll::Pass);
        // a slow drag: 1 unit every 16 ms = 62/s
        let t0 = Instant::now();
        for i in 0..10 {
            k.on_scroll(&finger(1.0), None, t0 + Duration::from_millis(16 * i));
        }
        assert_eq!(k.on_scroll(&finger(0.0), None, t0 + Duration::from_millis(160)), OnScroll::Pass);
        // the wheel never coasts and a stop with no movement is passed on
        assert_eq!(k.on_scroll(&ScrollEvent { source: ScrollSource::Wheel, v: Some(15.0), h: None, v120: Some(120), h120: None }, None, t0), OnScroll::Pass);
        assert_eq!(k.on_scroll(&finger(0.0), None, t0), OnScroll::Pass);
    }

    #[test]
    fn bl9796_d_fingers_down_or_a_new_scroll_stop_the_coast() {
        let mut k = Kinetic::default();
        let (_, lift) = swipe(&mut k, Instant::now(), 28, 0);
        k.step(lift + Duration::from_millis(16));
        assert_eq!(k.stop().map(|c| c.target), Some(Some(WindowId(5))), "a hold or a click ends it and is owed the stop");
        assert!(!k.active());
        let (_, lift) = swipe(&mut k, Instant::now(), 28, 0);
        assert!(k.active());
        assert_eq!(k.on_scroll(&finger(-3.0), Some(WindowId(5)), lift + Duration::from_millis(30)), OnScroll::Pass);
        assert!(!k.active(), "a new scroll takes over");
    }

    #[test]
    fn bl9796_e_a_diagonal_flick_keeps_its_direction_and_a_very_fast_one_is_capped() {
        let mut k = Kinetic::default();
        let t0 = Instant::now();
        for i in 0..10 {
            k.on_scroll(&ScrollEvent { source: ScrollSource::Finger, v: Some(-400.0), h: Some(300.0), v120: None, h120: None }, None, t0 + Duration::from_millis(8 * i));
        }
        assert_eq!(k.on_scroll(&finger(0.0), None, t0 + Duration::from_millis(80)), OnScroll::Coasting);
        let c = k.coast.unwrap();
        assert!((c.vx.hypot(c.vy) - MAX_SPEED).abs() < 1.0);
        assert!((c.vy / c.vx + 4.0 / 3.0).abs() < 1e-6);
    }
}
