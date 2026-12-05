//! BL2649: visual feedback for touchpad gestures where the touchpad has no haptic motor (docs: fluid.md section 14 micro-motion timing). A three-finger swipe
//! shows a directional arrow at the gesture's origin that fades in 200 ms; a pinch shows its scale as a percentage badge near the pointer; a long press (a
//! hold) shows a progress ring that completes at the trigger threshold. All of it is off when a haptic device is present. The drawing is
//! `shell/gesture_feedback.rs`.
use crate::shortcut_overlay::standard_ease;
use std::time::{Duration, Instant};

/// The arrow's and the badge's fade.
pub const FADE: Duration = Duration::from_millis(200);
/// A hold is a long press after this long (the compositor's long-press threshold, `seat::emoji_picker::LONG_PRESS_MS`): the ring is full then.
pub const HOLD_TRIGGER: Duration = Duration::from_millis(300);
/// A swipe shorter than this (logical px, either axis) shows no arrow.
pub const MIN_SWIPE: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// The dominant direction of a swipe of (`tx`, `ty`).
pub fn direction(tx: f64, ty: f64) -> Dir {
    if tx.abs() >= ty.abs() {
        if tx < 0.0 { Dir::Left } else { Dir::Right }
    } else if ty < 0.0 {
        Dir::Up
    } else {
        Dir::Down
    }
}

#[derive(Debug, Clone)]
pub struct Arrow {
    pub origin: (f64, f64),
    pub dir: Dir,
    pub at: Instant,
}

#[derive(Debug, Clone)]
pub struct Badge {
    pub percent: u32,
    pub pos: (f64, f64),
    /// The pinch is still going (the badge is fully there); after it ends the badge fades from `ended`.
    pub ended: Option<Instant>,
}

#[derive(Debug, Clone)]
pub struct Hold {
    pub origin: (f64, f64),
    pub started: Instant,
    /// Released after the trigger: the full ring fades from here. A hold released earlier is gone at once.
    pub ended: Option<Instant>,
}

#[derive(Debug, Default, Clone)]
pub struct GestureFeedback {
    /// A haptic device is present: the touchpad itself gives the feedback, so none is drawn.
    pub haptic: bool,
    pub swipe_origin: Option<(f64, f64)>,
    pub swipe: Option<Arrow>,
    pub pinch: Option<Badge>,
    pub hold: Option<Hold>,
}

fn fade(since: Instant, now: Instant) -> f32 {
    1.0 - standard_ease(now.saturating_duration_since(since).as_secs_f32() / FADE.as_secs_f32())
}

impl GestureFeedback {
    pub fn swipe_begin(&mut self, origin: (f64, f64)) {
        if !self.haptic {
            self.swipe_origin = Some(origin);
        }
    }

    pub fn swipe_cancel(&mut self) {
        self.swipe_origin = None;
    }

    /// A swipe with `fingers` fingers ended after moving (`tx`, `ty`): the arrow, for three fingers.
    pub fn swipe_end(&mut self, fingers: i32, tx: f64, ty: f64, now: Instant) {
        let origin = self.swipe_origin.take();
        if self.haptic || fingers != 3 || tx.abs().max(ty.abs()) < MIN_SWIPE {
            return;
        }
        if let Some(origin) = origin {
            self.swipe = Some(Arrow { origin, dir: direction(tx, ty), at: now });
        }
    }

    /// A pinch update: its cumulative `scale` (1.0 = none) with the pointer at `pos`.
    pub fn pinch_update(&mut self, scale: f64, pos: (f64, f64)) {
        if self.haptic || !scale.is_finite() || scale <= 0.0 {
            return;
        }
        self.pinch = Some(Badge { percent: (scale * 100.0).round() as u32, pos, ended: None });
    }

    pub fn pinch_end(&mut self, now: Instant) {
        if let Some(b) = self.pinch.as_mut() {
            b.ended.get_or_insert(now);
        }
    }

    pub fn hold_begin(&mut self, origin: (f64, f64), now: Instant) {
        if !self.haptic {
            self.hold = Some(Hold { origin, started: now, ended: None });
        }
    }

    pub fn hold_end(&mut self, cancelled: bool, now: Instant) {
        let Some(h) = self.hold.as_mut() else { return };
        if cancelled || now.saturating_duration_since(h.started) < HOLD_TRIGGER {
            self.hold = None;
        } else {
            h.ended.get_or_insert(now);
        }
    }

    pub fn arrow_opacity(&self, now: Instant) -> f32 {
        self.swipe.as_ref().map_or(0.0, |a| fade(a.at, now))
    }

    pub fn badge_opacity(&self, now: Instant) -> f32 {
        self.pinch.as_ref().map_or(0.0, |b| b.ended.map_or(1.0, |e| fade(e, now)))
    }

    /// The long-press ring's (progress 0..1, opacity) now.
    pub fn ring(&self, now: Instant) -> Option<(f32, f32)> {
        let h = self.hold.as_ref()?;
        let progress = (now.saturating_duration_since(h.started).as_secs_f32() / HOLD_TRIGGER.as_secs_f32()).min(1.0);
        Some((progress, h.ended.map_or(1.0, |e| fade(e, now))))
    }

    /// Whether anything is showing (the frames must run).
    pub fn active(&self, now: Instant) -> bool {
        self.arrow_opacity(now) > 0.0 || self.badge_opacity(now) > 0.0 || self.ring(now).is_some_and(|(_, o)| o > 0.0)
    }

    /// Drop what has faded out.
    pub fn tick(&mut self, now: Instant) {
        if self.swipe.as_ref().is_some_and(|a| now.saturating_duration_since(a.at) >= FADE) {
            self.swipe = None;
        }
        if self.pinch.as_ref().is_some_and(|b| b.ended.is_some_and(|e| now.saturating_duration_since(e) >= FADE)) {
            self.pinch = None;
        }
        if self.hold.as_ref().is_some_and(|h| h.ended.is_some_and(|e| now.saturating_duration_since(e) >= FADE)) {
            self.hold = None;
        }
    }
}

/// Whether the text of /proc/bus/input/devices lists a haptic device: a touchpad (or a device named for haptics) whose capability line `B: FF=` has a force
/// feedback bit set. libinput itself reports no haptics, so the evdev capability is read.
pub fn haptic_in_proc_devices(text: &str) -> bool {
    text.split("\n\n").any(|block| {
        let name = block.lines().find_map(|l| l.strip_prefix("N: Name=")).unwrap_or("").to_lowercase();
        let ff = block.lines().find_map(|l| l.trim().strip_prefix("B: FF=")).map(|v| !v.split_whitespace().all(|w| w.trim_matches('0').is_empty())).unwrap_or(false);
        ff && (name.contains("touchpad") || name.contains("trackpad") || name.contains("haptic") || name.contains("force"))
    })
}

/// Look for a haptic device now.
pub fn detect_haptic() -> bool {
    std::fs::read_to_string("/proc/bus/input/devices").map(|t| haptic_in_proc_devices(&t)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_three_finger_swipe_shows_an_arrow_at_its_origin_that_fades_in_200_ms() {
        let t0 = Instant::now();
        let mut g = GestureFeedback::default();
        g.swipe_begin((400.0, 300.0));
        g.swipe_end(3, -120.0, 10.0, t0);
        let a = g.swipe.as_ref().unwrap();
        assert_eq!((a.origin, a.dir), ((400.0, 300.0), Dir::Left));
        assert_eq!(g.arrow_opacity(t0), 1.0);
        let at = |ms| g.arrow_opacity(t0 + Duration::from_millis(ms));
        assert!(at(50) < 1.0 && at(50) > at(120) && at(120) > at(199) && at(199) > 0.0, "{} {} {}", at(50), at(120), at(199));
        assert_eq!(at(200), 0.0);
        g.tick(t0 + Duration::from_millis(201));
        assert!(g.swipe.is_none());
        // two fingers, or a tiny movement: no arrow
        g.swipe_begin((1.0, 1.0));
        g.swipe_end(2, -120.0, 0.0, t0);
        g.swipe_begin((1.0, 1.0));
        g.swipe_end(3, 3.0, 2.0, t0);
        assert!(g.swipe.is_none());
        assert_eq!(direction(5.0, -90.0), Dir::Up);
        assert_eq!(direction(5.0, 90.0), Dir::Down);
        assert_eq!(direction(90.0, 5.0), Dir::Right);
    }

    #[test]
    fn a_pinch_shows_its_scale_as_a_percentage_and_fades_after_it_ends() {
        let t0 = Instant::now();
        let mut g = GestureFeedback::default();
        g.pinch_update(1.236, (200.0, 100.0));
        assert_eq!(g.pinch.as_ref().unwrap().percent, 124);
        assert_eq!(g.badge_opacity(t0 + Duration::from_secs(5)), 1.0, "while the pinch goes on it stays");
        g.pinch_end(t0);
        assert!(g.badge_opacity(t0 + Duration::from_millis(100)) < 1.0);
        g.tick(t0 + Duration::from_millis(250));
        assert!(g.pinch.is_none());
    }

    #[test]
    fn a_hold_draws_a_ring_that_completes_at_the_trigger_and_a_shorter_hold_leaves_nothing() {
        let t0 = Instant::now();
        let mut g = GestureFeedback::default();
        g.hold_begin((10.0, 20.0), t0);
        let (p, o) = g.ring(t0 + HOLD_TRIGGER / 2).unwrap();
        assert!((p - 0.5).abs() < 0.01 && o == 1.0, "half way: {p} {o}");
        assert_eq!(g.ring(t0 + HOLD_TRIGGER).unwrap().0, 1.0, "complete at the trigger");
        assert_eq!(g.ring(t0 + HOLD_TRIGGER * 3).unwrap().0, 1.0, "and stays complete");
        g.hold_end(false, t0 + HOLD_TRIGGER + Duration::from_millis(10));
        assert!(g.ring(t0 + HOLD_TRIGGER + Duration::from_millis(110)).unwrap().1 < 1.0, "released after the trigger: the full ring fades");
        // released early: gone at once
        g.hold_begin((10.0, 20.0), t0);
        g.hold_end(false, t0 + Duration::from_millis(100));
        assert!(g.ring(t0 + Duration::from_millis(100)).is_none());
    }

    #[test]
    fn nothing_is_shown_when_a_haptic_device_is_present() {
        let t0 = Instant::now();
        let mut g = GestureFeedback { haptic: true, ..Default::default() };
        g.swipe_begin((1.0, 1.0));
        g.swipe_end(3, -100.0, 0.0, t0);
        g.pinch_update(1.5, (1.0, 1.0));
        g.hold_begin((1.0, 1.0), t0);
        assert!(g.swipe.is_none() && g.pinch.is_none() && g.hold.is_none() && !g.active(t0));
    }

    #[test]
    fn a_touchpad_with_a_force_feedback_capability_is_a_haptic_device() {
        let plain = "I: Bus=0018 Vendor=04f3 Product=3140 Version=0100\nN: Name=\"ELAN Touchpad\"\nB: EV=b\nB: KEY=e520 10000 0 0 0 0\n";
        let haptic = "I: Bus=0003 Vendor=05ac Product=0324 Version=0100\nN: Name=\"Magic Trackpad\"\nB: EV=20000b\nB: FF=7000000 0\n";
        let mouse = "N: Name=\"Gaming Mouse\"\nB: FF=7000000 0\n";
        assert!(!haptic_in_proc_devices(plain));
        assert!(haptic_in_proc_devices(&format!("{plain}\n{haptic}")));
        assert!(!haptic_in_proc_devices(mouse), "a rumble motor in a mouse is not a touchpad's haptics");
    }
}
