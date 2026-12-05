//! The Control Center tiles' visuals that move or carry a number (BL3120, BL3121, BL3122): the Do Not Disturb badge (the count of
//! notifications held back, fading in and out over `light.fade`, 120 ms), the Night Light icon tint (cool #93C5FD to warm #F59E0B by the
//! colour temperature, changing over `light.settle`, 200 ms) and the Airplane Mode tile's fill (switching over the instant token, 80 ms).
//! Pure, so the tests step a clock instead of waiting.

use sankasi_ui::theme::Rgb;
use std::time::{Duration, Instant};

/// fluid.md Appendix B: `light.fade`, 120 ms ease-out.
pub const BADGE_FADE_MS: f32 = 120.0;
/// fluid.md Appendix B: `light.settle`, 200 ms ease-in-out.
pub const NIGHT_FADE_MS: f32 = 200.0;
/// look-and-feel section 9: the instant token.
pub const AIRPLANE_FADE_MS: f32 = 80.0;
pub const BADGE_MIN_W: f32 = 18.0;
pub const BADGE_H: f32 = 18.0;
pub const NIGHT_COOL: Rgb = [0x93, 0xC5, 0xFD];
pub const NIGHT_WARM: Rgb = [0xF5, 0x9E, 0x0B];
/// The Night Light range the compositor accepts (Kelvin): 6500 is neutral (cool tint), 1000 the warmest.
pub const NIGHT_COOL_K: f32 = 6500.0;
pub const NIGHT_WARM_K: f32 = 1000.0;
pub const AIRPLANE_TOOLTIP: &str = "All wireless disabled";

/// The Night Light icon's colour at `kelvin`: cool at 6500 K, warm at 1000 K, mixed in between.
pub fn night_tint(kelvin: f32) -> Rgb {
    let t = ((NIGHT_COOL_K - kelvin) / (NIGHT_COOL_K - NIGHT_WARM_K)).clamp(0.0, 1.0);
    mix(NIGHT_COOL, NIGHT_WARM, t)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// What the badge says: the count, "99+" from a hundred.
pub fn badge_label(n: u32) -> String {
    if n > 99 { "99+".into() } else { n.to_string() }
}

/// The badge's width for a label `text_w` wide: 5 px of padding either side, never narrower than 18 px.
pub fn badge_width(text_w: f32) -> f32 {
    (text_w + 10.0).max(BADGE_MIN_W)
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// A level (0..1) heading for a target over `ms`, started from wherever it was.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    from: f32,
    to: f32,
    t0: Instant,
    ms: f32,
    ease_out: bool,
}

impl Fade {
    pub fn new(level: f32, ms: f32, ease_out: bool, now: Instant) -> Fade {
        Fade { from: level, to: level, t0: now, ms, ease_out }
    }

    fn progress(&self, now: Instant, reduced: bool) -> f32 {
        if reduced {
            return 1.0;
        }
        let t = now.saturating_duration_since(self.t0).as_secs_f32() * 1000.0 / self.ms;
        if self.ease_out { ease_out(t) } else { t.clamp(0.0, 1.0) }
    }

    pub fn at(&self, now: Instant, reduced: bool) -> f32 {
        self.from + (self.to - self.from) * self.progress(now, reduced)
    }

    pub fn retarget(&mut self, to: f32, now: Instant, reduced: bool) {
        if (to - self.to).abs() > f32::EPSILON {
            self.from = self.at(now, reduced);
            self.to = to;
            self.t0 = now;
        }
    }

    pub fn animating(&self, now: Instant, reduced: bool) -> bool {
        !reduced && now.saturating_duration_since(self.t0) < Duration::from_millis(self.ms as u64 + 20) && self.from != self.to
    }
}

/// A colour heading for a target over `light.settle`.
#[derive(Clone, Copy, Debug)]
pub struct Tint {
    from: Rgb,
    to: Rgb,
    t0: Instant,
}

impl Tint {
    pub fn new(c: Rgb, now: Instant) -> Tint {
        Tint { from: c, to: c, t0: now }
    }

    pub fn at(&self, now: Instant, reduced: bool) -> Rgb {
        if reduced {
            return self.to;
        }
        let t = now.saturating_duration_since(self.t0).as_secs_f32() * 1000.0 / NIGHT_FADE_MS;
        mix(self.from, self.to, ease_in_out(t))
    }

    pub fn retarget(&mut self, to: Rgb, now: Instant, reduced: bool) {
        if to != self.to {
            self.from = self.at(now, reduced);
            self.to = to;
            self.t0 = now;
        }
    }

    pub fn animating(&self, now: Instant, reduced: bool) -> bool {
        !reduced && self.from != self.to && now.saturating_duration_since(self.t0) < Duration::from_millis(NIGHT_FADE_MS as u64 + 20)
    }
}

/// The three moving things of the Control Center's tiles.
#[derive(Clone, Copy, Debug)]
pub struct CcVisuals {
    pub badge: Fade,
    pub night: Tint,
    pub airplane: Fade,
}

impl CcVisuals {
    pub fn new(now: Instant) -> CcVisuals {
        CcVisuals { badge: Fade::new(0.0, BADGE_FADE_MS, true, now), night: Tint::new(NIGHT_COOL, now), airplane: Fade::new(0.0, AIRPLANE_FADE_MS, false, now) }
    }

    /// Take what the panel shows now: the badge is visible while Do Not Disturb is on and holds something; the Night Light icon is
    /// `off_colour` when off, else the tint of its temperature; the Airplane tile's fill is on or off.
    pub fn observe(&mut self, dnd_on: bool, suppressed: u32, night_on: bool, night_k: u32, off_colour: Rgb, airplane_on: bool, now: Instant, reduced: bool) {
        self.badge.retarget(if dnd_on && suppressed > 0 { 1.0 } else { 0.0 }, now, reduced);
        let k = if night_k == 0 { crate::control_center::NIGHT_DEFAULT_K } else { night_k as f32 };
        self.night.retarget(if night_on { night_tint(k) } else { off_colour }, now, reduced);
        self.airplane.retarget(if airplane_on { 1.0 } else { 0.0 }, now, reduced);
    }

    pub fn animating(&self, now: Instant, reduced: bool) -> bool {
        self.badge.animating(now, reduced) || self.night.animating(now, reduced) || self.airplane.animating(now, reduced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tint_runs_from_cool_to_warm_with_the_temperature() {
        assert_eq!(night_tint(6500.0), NIGHT_COOL);
        assert_eq!(night_tint(1000.0), NIGHT_WARM);
        assert_eq!(night_tint(9000.0), NIGHT_COOL, "clamped");
        assert_eq!(night_tint(300.0), NIGHT_WARM);
        let mid = night_tint(3750.0);
        assert!(mid[0] > NIGHT_COOL[0] && mid[0] < NIGHT_WARM[0] + 1 && mid[2] < NIGHT_COOL[2] && mid[2] > NIGHT_WARM[2], "{mid:?}");
        // a warmer setting is a warmer colour: red up, blue down
        let (a, b) = (night_tint(3400.0), night_tint(2700.0));
        assert!(b[0] >= a[0] && b[2] <= a[2] && b != a);
    }

    #[test]
    fn badge_text_and_width() {
        assert_eq!(badge_label(1), "1");
        assert_eq!(badge_label(99), "99");
        assert_eq!(badge_label(100), "99+");
        assert_eq!(badge_width(6.0), 18.0, "min-width 18");
        assert_eq!(badge_width(20.0), 30.0);
    }

    #[test]
    fn the_badge_fades_over_120_ms_ease_out() {
        let t0 = Instant::now();
        let mut v = CcVisuals::new(t0);
        v.observe(true, 2, false, 0, [0; 3], false, t0, false);
        assert_eq!(v.badge.at(t0, false), 0.0);
        let mid = v.badge.at(t0 + Duration::from_millis(60), false);
        assert!(mid > 0.5 && mid < 1.0, "ease-out is past the half way mark at half the time: {mid}");
        assert!((v.badge.at(t0 + Duration::from_millis(120), false) - 1.0).abs() < 1e-6);
        assert!(v.animating(t0 + Duration::from_millis(60), false));
        assert!(!v.badge.animating(t0 + Duration::from_millis(200), false));
        // it disappears the same way
        let t1 = t0 + Duration::from_millis(500);
        v.observe(false, 0, false, 0, [0; 3], false, t1, false);
        let down = v.badge.at(t1 + Duration::from_millis(60), false);
        assert!(down > 0.0 && down < 0.5, "{down}");
        assert_eq!(v.badge.at(t1 + Duration::from_millis(130), false), 0.0);
        // Reduce motion: at once
        v.observe(true, 3, false, 0, [0; 3], false, t1, true);
        assert_eq!(v.badge.at(t1, true), 1.0);
    }

    #[test]
    fn no_badge_unless_dnd_is_on_and_holds_something() {
        let t0 = Instant::now();
        let mut v = CcVisuals::new(t0);
        v.observe(true, 0, false, 0, [0; 3], false, t0, true);
        assert_eq!(v.badge.at(t0, true), 0.0);
        v.observe(false, 4, false, 0, [0; 3], false, t0, true);
        assert_eq!(v.badge.at(t0, true), 0.0);
        v.observe(true, 4, false, 0, [0; 3], false, t0, true);
        assert_eq!(v.badge.at(t0, true), 1.0);
    }

    #[test]
    fn the_night_icon_changes_colour_over_200_ms_ease_in_out() {
        let t0 = Instant::now();
        let off = [150, 150, 150];
        let mut v = CcVisuals::new(t0);
        v.observe(false, 0, false, 0, off, false, t0, false);
        // settle on the off colour, then switch on at 2700 K
        let t1 = t0 + Duration::from_secs(1);
        v.observe(false, 0, false, 0, off, false, t1, false);
        v.observe(false, 0, true, 2700, off, false, t1, false);
        assert_eq!(v.night.at(t1, false), v.night.at(t1, false));
        let start = v.night.at(t1, false);
        let mid = v.night.at(t1 + Duration::from_millis(100), false);
        let end = v.night.at(t1 + Duration::from_millis(200), false);
        assert_eq!(end, night_tint(2700.0));
        assert!(start != mid && mid != end, "{start:?} {mid:?} {end:?}");
        assert_eq!(mid, mix(start, end, 0.5), "ease-in-out is half way at half the time");
        // off again: back to the quiet colour
        let t2 = t1 + Duration::from_secs(1);
        v.observe(false, 0, false, 2700, off, false, t2, false);
        assert_eq!(v.night.at(t2 + Duration::from_millis(250), false), off);
    }

    #[test]
    fn the_airplane_fill_switches_in_80_ms() {
        let t0 = Instant::now();
        let mut v = CcVisuals::new(t0);
        v.observe(false, 0, false, 0, [0; 3], true, t0, false);
        assert_eq!(v.airplane.at(t0, false), 0.0);
        assert!((v.airplane.at(t0 + Duration::from_millis(40), false) - 0.5).abs() < 0.01);
        assert_eq!(v.airplane.at(t0 + Duration::from_millis(80), false), 1.0);
        assert!(!v.airplane.animating(t0 + Duration::from_millis(200), false));
    }
}
