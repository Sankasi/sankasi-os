//! Micro-motion helpers (docs/design/fluid.md section 14).
//!
//! `text_transition`: changing numeric or label text (the clock minute, a battery or volume percent, a Settings value)
//! cross-fades the old text into the new with a slight vertical shift, on the `light.fade` token (120 ms). The new value is
//! readable at the first frame, the shift is at most 4 px, and under Reduce motion the text swaps at once.

use crate::fluid::{self, Motion, Property};

/// The largest vertical shift of either text, pixels.
pub const TEXT_SHIFT_PX: f64 = 4.0;
/// How much of the new text shows at the very first frame, so the new value is readable at once. The old text shows the
/// rest: the two always sum to 1.
pub const FIRST_FRAME_NEW_ALPHA: f64 = 0.4;

/// Both texts at one instant of a content transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextFrame {
    /// Opacity of the text being replaced (0 once done).
    pub old_alpha: f64,
    /// Opacity of the new text (1 once done).
    pub new_alpha: f64,
    /// Vertical offsets in pixels, positive down: the old text leaves upward, the new text settles from below.
    pub old_dy: f64,
    pub new_dy: f64,
    /// Only the new text remains.
    pub done: bool,
}

impl TextFrame {
    const DONE: TextFrame = TextFrame { old_alpha: 0.0, new_alpha: 1.0, old_dy: 0.0, new_dy: 0.0, done: true };
}

/// The duration of the text transition in ms: the `light.fade` token (0 under Reduce motion).
pub fn text_transition_ms(reduce_motion: bool) -> f64 {
    if reduce_motion {
        return 0.0;
    }
    let settings = fluid::Settings { reduce_motion: false, ..Default::default() };
    match fluid::resolve("light.fade", Property::Opacity, &settings).map(|r| r.motion) {
        Ok(Motion::Duration { ms, .. }) => ms,
        _ => 120.0,
    }
}

/// The two texts `elapsed_ms` after the value changed.
pub fn text_transition(elapsed_ms: f64, reduce_motion: bool) -> TextFrame {
    let ms = text_transition_ms(reduce_motion);
    if ms <= 0.0 || elapsed_ms >= ms {
        return TextFrame::DONE;
    }
    let curve = {
        let settings = fluid::Settings::default();
        match fluid::resolve("light.fade", Property::Opacity, &settings).map(|r| r.motion) {
            Ok(Motion::Duration { curve: Some(name), .. }) => crate::registry().curve(&name),
            _ => crate::registry().curve("ease-out"),
        }
    };
    let e = curve.eval((elapsed_ms.max(0.0) / ms).clamp(0.0, 1.0));
    let new_alpha = FIRST_FRAME_NEW_ALPHA + (1.0 - FIRST_FRAME_NEW_ALPHA) * e;
    TextFrame { old_alpha: 1.0 - new_alpha, new_alpha, old_dy: -TEXT_SHIFT_PX * e, new_dy: TEXT_SHIFT_PX * (1.0 - e), done: false }
}

/// The text a surface holds across changes: the shown value, the value it replaced and when it changed.
#[derive(Clone, Debug, Default)]
pub struct AnimatedText {
    current: String,
    previous: String,
    changed_ms: Option<f64>,
    started: bool,
}

impl AnimatedText {
    /// Offer the text the surface now shows at time `now_ms`. The first text appears with no transition; a different text
    /// starts one.
    pub fn set(&mut self, text: &str, now_ms: f64) {
        if !self.started {
            self.current = text.to_string();
            self.started = true;
        } else if text != self.current {
            self.previous = std::mem::replace(&mut self.current, text.to_string());
            self.changed_ms = Some(now_ms);
        }
    }

    pub fn current(&self) -> &str {
        &self.current
    }

    /// What to draw at `now_ms`: the frame, and the old text it fades. After the transition `previous` is empty.
    pub fn frame(&self, now_ms: f64, reduce_motion: bool) -> (TextFrame, &str) {
        let Some(at) = self.changed_ms else { return (TextFrame::DONE, "") };
        let f = text_transition(now_ms - at, reduce_motion);
        (f, if f.done { "" } else { &self.previous })
    }

    /// A transition is still running at `now_ms` (the surface keeps redrawing).
    pub fn animating(&self, now_ms: f64, reduce_motion: bool) -> bool {
        self.changed_ms.map_or(false, |at| !text_transition(now_ms - at, reduce_motion).done)
    }
}

/// A disclosure (docs/design/fluid.md section 14): the rotation of its chevron and the height of the disclosed region are
/// two readings of ONE progress value, so they cannot drift apart. The progress runs on `geometry.quick` with no
/// overshoot, retargets from where it is (keeping its velocity) and snaps under Reduce motion.
#[derive(Clone, Debug)]
pub struct Disclosure {
    progress: crate::property::AnimatedProperty,
    open: bool,
}

/// Chevron rotation of a fully open disclosure, degrees (pointing right when closed, down when open).
pub const CHEVRON_OPEN_DEG: f64 = 90.0;

fn quick_spring() -> crate::spring::Spring {
    match fluid::resolve("geometry.quick", Property::Size, &fluid::Settings::default()).map(|r| r.motion) {
        Ok(Motion::Spring(s)) => s,
        _ => crate::spring::SpringToken::named("geometry.quick").expect("geometry.quick").spring(),
    }
}

impl Disclosure {
    pub fn new(open: bool) -> Self {
        let v = if open { 1.0 } else { 0.0 };
        Disclosure { progress: crate::property::AnimatedProperty::new("disclosure", v, quick_spring()), open }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open or close. Under Reduce motion the state changes at once (progress and velocity snap).
    pub fn set_open(&mut self, open: bool, reduce_motion: bool) {
        let v = if open { 1.0 } else { 0.0 };
        if reduce_motion {
            self.progress.commit(v, quick_spring(), true);
        } else if open != self.open {
            self.progress.retarget(v, quick_spring(), crate::property::VelocityPolicy::Preserve);
        }
        self.open = open;
    }

    /// Advance `dt_s` seconds.
    pub fn advance(&mut self, dt_s: f64) {
        self.progress.advance(dt_s.max(0.0));
    }

    /// The one progress, 0 (closed) to 1 (open).
    pub fn fraction(&self) -> f64 {
        self.progress.presentation.clamp(0.0, 1.0)
    }

    /// Chevron rotation now, degrees.
    pub fn rotation_deg(&self) -> f64 {
        CHEVRON_OPEN_DEG * self.fraction()
    }

    /// Height of the disclosed region now, given its full height.
    pub fn height(&self, full: f64) -> f64 {
        full * self.fraction()
    }

    pub fn animating(&self) -> bool {
        !self.progress.is_at_rest()
    }
}

/// Selection motion (docs/design/fluid.md section 14): the tint of a selected row fades on the light curve (`light.fade`,
/// 120 ms) and the selection bar travels between rows on a spring (`geometry.quick`), retargeting from where it is, with its
/// velocity, when the selection changes mid-move. Under Reduce motion the bar is at its row at once and the tint still
/// cross-fades. Rows are named by a key the caller chooses.
#[derive(Clone, Debug, Default)]
pub struct SelectionMotion {
    bar: Option<crate::property::AnimatedProperty>,
    selected: Option<i64>,
    /// (row key, fade progress 0..=1, target 0 or 1)
    tints: Vec<(i64, f64, f64)>,
    last_ms: Option<f64>,
}

impl SelectionMotion {
    fn fade_ms() -> f64 {
        text_transition_ms(false)
    }

    /// Advance to `now_ms`, then apply the current selection: `selected` is the selected row's key and `bar_y` the top of
    /// its bar target in the caller's units. The first call shows the selection at rest, with no motion.
    pub fn update(&mut self, selected: Option<i64>, bar_y: f64, now_ms: f64, reduce_motion: bool) {
        if let Some(last) = self.last_ms {
            let dt = (now_ms - last).max(0.0);
            if let Some(bar) = self.bar.as_mut() {
                bar.advance(dt / 1000.0);
            }
            let step = dt / Self::fade_ms();
            for t in &mut self.tints {
                t.1 = if t.1 < t.2 { (t.1 + step).min(t.2) } else { (t.1 - step).max(t.2) };
            }
            self.tints.retain(|t| t.1 > 0.0 || t.2 > 0.0);
        }
        let first = self.last_ms.is_none();
        self.last_ms = Some(now_ms);
        let changed = selected != self.selected || first;
        if changed {
            for t in &mut self.tints {
                t.2 = 0.0;
            }
            if let Some(k) = selected {
                match self.tints.iter_mut().find(|t| t.0 == k) {
                    Some(t) => t.2 = 1.0,
                    None => self.tints.push((k, if first { 1.0 } else { 0.0 }, 1.0)),
                }
            }
            self.selected = selected;
        }
        if selected.is_some() {
            match self.bar.as_mut() {
                None => self.bar = Some(crate::property::AnimatedProperty::new("selection.bar", bar_y, quick_spring())),
                Some(bar) if reduce_motion => bar.commit(bar_y, quick_spring(), true),
                // the same row at another place (the list was laid out again): the bar goes with it, it does not travel
                Some(bar) if !changed && (bar.model - bar_y).abs() > 1e-9 => bar.commit(bar_y, quick_spring(), true),
                Some(bar) if (bar.model - bar_y).abs() > 1e-9 => {
                    bar.retarget(bar_y, quick_spring(), crate::property::VelocityPolicy::Preserve);
                }
                Some(_) => {}
            }
        }
    }

    /// Where the bar is drawn now (None before any selection).
    pub fn bar_y(&self) -> Option<f64> {
        self.bar.as_ref().map(|b| b.presentation)
    }

    /// The speed of the bar now, units per second.
    pub fn bar_velocity(&self) -> f64 {
        self.bar.as_ref().map_or(0.0, |b| b.velocity)
    }

    /// Tint opacity of row `key` now, 0..=1, on the light curve.
    pub fn tint(&self, key: i64) -> f64 {
        let Some(t) = self.tints.iter().find(|t| t.0 == key) else { return 0.0 };
        let curve = match fluid::resolve("light.fade", Property::Opacity, &fluid::Settings::default()).map(|r| r.motion) {
            Ok(Motion::Duration { curve: Some(name), .. }) => crate::registry().curve(&name),
            _ => crate::registry().curve("ease-out"),
        };
        curve.eval(t.1.clamp(0.0, 1.0))
    }

    /// Something is still moving or fading.
    pub fn animating(&self) -> bool {
        self.bar.as_ref().map_or(false, |b| !b.is_at_rest()) || self.tints.iter().any(|t| t.1 != t.2)
    }
}

/// One turn of an indeterminate spinner, ms.
pub const SPINNER_PERIOD_MS: f64 = 900.0;

/// The rotation of an indeterminate spinner `elapsed_ms` into the wait, degrees clockwise. Under Reduce motion the spinner is
/// paused at 0: the surface shows a static indicator and its text label instead (docs/design/fluid.md section 14).
pub fn spinner_angle_deg(elapsed_ms: f64, reduce_motion: bool) -> f64 {
    if reduce_motion {
        0.0
    } else {
        (elapsed_ms.max(0.0) % SPINNER_PERIOD_MS) / SPINNER_PERIOD_MS * 360.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl1753_the_duration_is_the_light_fade_token() {
        assert_eq!(text_transition_ms(false), 120.0);
        assert_eq!(text_transition_ms(true), 0.0);
    }

    #[test]
    fn bl1753_both_texts_are_present_mid_transition_with_summed_opacity_one() {
        for t in [0.0, 16.0, 40.0, 60.0, 90.0, 119.0] {
            let f = text_transition(t, false);
            assert!(!f.done);
            assert!((f.old_alpha + f.new_alpha - 1.0).abs() < 1e-12, "at {t} ms: {} + {}", f.old_alpha, f.new_alpha);
            assert!(f.old_alpha > 0.0 && f.new_alpha > 0.0, "both visible at {t} ms");
            assert!(f.old_dy.abs() <= TEXT_SHIFT_PX && f.new_dy.abs() <= TEXT_SHIFT_PX, "shift within 4 px at {t} ms");
        }
        let first = text_transition(0.0, false);
        assert!(first.new_alpha >= 0.4, "the new value is readable at the first frame ({})", first.new_alpha);
        assert_eq!(first.new_dy, TEXT_SHIFT_PX);
        let mut last = 0.0;
        for t in (0..120).step_by(8) {
            let a = text_transition(t as f64, false).new_alpha;
            assert!(a >= last, "the new text only gets more opaque");
            last = a;
        }
    }

    #[test]
    fn bl1753_the_final_frame_is_only_the_new_text() {
        for t in [120.0, 121.0, 500.0] {
            let f = text_transition(t, false);
            assert!(f.done);
            assert_eq!((f.old_alpha, f.new_alpha, f.old_dy, f.new_dy), (0.0, 1.0, 0.0, 0.0));
        }
    }

    #[test]
    fn bl1753_reduced_motion_swaps_instantly() {
        for t in [0.0, 30.0, 100.0] {
            let f = text_transition(t, true);
            assert!(f.done && f.old_alpha == 0.0 && f.new_alpha == 1.0 && f.new_dy == 0.0);
        }
    }

    #[test]
    fn bl1753_animated_text_keeps_the_old_text_only_while_it_fades() {
        let mut a = AnimatedText::default();
        a.set("40%", 0.0);
        assert_eq!(a.frame(1.0, false).1, "", "the first value appears with no transition");
        a.set("40%", 100.0);
        assert!(!a.animating(100.0, false), "the same text starts nothing");
        a.set("45%", 1000.0);
        let (f, old) = a.frame(1030.0, false);
        assert!(!f.done);
        assert_eq!((old, a.current()), ("40%", "45%"));
        assert!(a.animating(1030.0, false));
        let (f, old) = a.frame(1200.0, false);
        assert!(f.done);
        assert_eq!(old, "");
        assert!(!a.animating(1200.0, false));
        // reduced motion: instant
        a.set("50%", 2000.0);
        assert!(a.frame(2000.0, true).0.done);
    }

    #[test]
    fn bl1754_rotation_and_height_are_one_progress_and_never_overshoot() {
        let mut d = Disclosure::new(false);
        d.set_open(true, false);
        let mut last = 0.0;
        for _ in 0..90 {
            d.advance(1.0 / 60.0);
            let f = d.fraction();
            assert!((d.rotation_deg() / CHEVRON_OPEN_DEG - d.height(84.0) / 84.0).abs() < 1e-12, "one timeline");
            assert!(f >= last - 1e-12 && f <= 1.0, "monotone, no overshoot ({f})");
            last = f;
        }
        assert_eq!(d.fraction(), 1.0);
        assert!(!d.animating());
        // close again: monotone down to 0
        d.set_open(false, false);
        let mut last = 1.0;
        for _ in 0..90 {
            d.advance(1.0 / 60.0);
            assert!(d.fraction() <= last + 1e-12 && d.fraction() >= 0.0);
            last = d.fraction();
        }
        assert_eq!(d.fraction(), 0.0);
    }

    #[test]
    fn bl1754_a_reversal_mid_move_continues_from_where_it_is() {
        let mut d = Disclosure::new(false);
        d.set_open(true, false);
        for _ in 0..6 {
            d.advance(1.0 / 60.0);
        }
        let before = d.fraction();
        assert!(before > 0.05 && before < 0.95);
        d.set_open(false, false);
        assert_eq!(d.fraction(), before, "no jump at the reversal");
        d.advance(1.0 / 60.0);
        assert!((d.fraction() - before).abs() < 0.3, "and no jump on the next frame");
    }

    #[test]
    fn bl1754_reduced_motion_is_an_instant_state() {
        let mut d = Disclosure::new(false);
        d.set_open(true, true);
        assert_eq!((d.fraction(), d.rotation_deg()), (1.0, CHEVRON_OPEN_DEG));
        assert!(!d.animating());
        d.set_open(false, true);
        assert_eq!(d.fraction(), 0.0);
    }

    #[test]
    fn bl1755_bar_travels_on_the_spring_and_the_tint_fades_in_120_ms() {
        let mut m = SelectionMotion::default();
        m.update(Some(0), 0.0, 0.0, false);
        assert_eq!((m.bar_y(), m.tint(0)), (Some(0.0), 1.0), "the first selection is shown at rest");
        m.update(Some(1), 36.0, 100.0, false);
        assert_eq!(m.tint(1), 0.0, "the new tint starts clear");
        let mut last_y = 0.0;
        for ms in (116..=400).step_by(16) {
            m.update(Some(1), 36.0, ms as f64, false);
            let y = m.bar_y().unwrap();
            assert!(y >= last_y - 1e-9 && y <= 36.0 + 1e-9, "{ms}: monotone, no overshoot ({y})");
            last_y = y;
            if ms >= 100 + 120 {
                assert!((m.tint(1) - 1.0).abs() < 1e-9 && m.tint(0) == 0.0, "{ms}: the tint has fully moved");
            }
        }
        for ms in (400..2000).step_by(16) {
            m.update(Some(1), 36.0, ms as f64, false);
        }
        assert_eq!(m.bar_y(), Some(36.0), "the bar ends exactly on its row");
        assert!(!m.animating());
    }

    #[test]
    fn bl1755_retargeting_mid_move_keeps_position_and_velocity() {
        let mut m = SelectionMotion::default();
        m.update(Some(0), 0.0, 0.0, false);
        m.update(Some(1), 36.0, 10.0, false);
        for ms in [26.0, 42.0, 58.0] {
            m.update(Some(1), 36.0, ms, false);
        }
        let (y, v) = (m.bar_y().unwrap(), m.bar_velocity());
        assert!(y > 0.0 && y < 36.0 && v > 0.0);
        m.update(Some(2), 72.0, 58.0, false); // retarget at the same instant
        assert_eq!((m.bar_y().unwrap(), m.bar_velocity()), (y, v), "position and velocity carry over");
        m.update(Some(2), 72.0, 74.0, false);
        assert!(m.bar_y().unwrap() > y, "and it keeps going the same way");
    }

    #[test]
    fn bl1755_reduced_motion_puts_the_bar_on_its_row_and_cross_fades_the_tint() {
        let mut m = SelectionMotion::default();
        m.update(Some(0), 0.0, 0.0, true);
        m.update(Some(1), 36.0, 10.0, true);
        assert_eq!((m.bar_y(), m.bar_velocity()), (Some(36.0), 0.0), "no travel");
        assert!(m.tint(1) < 0.01 && m.tint(0) > 0.99, "the tint cross-fades rather than jumping");
        m.update(Some(1), 36.0, 10.0 + 120.0, true);
        assert!(m.tint(1) > 0.999 && m.tint(0) < 0.001);
    }

    #[test]
    fn bl1756_the_spinner_turns_and_reduced_motion_pauses_it_at_zero() {
        assert_ne!(spinner_angle_deg(0.0, false), spinner_angle_deg(300.0, false));
        assert_eq!(spinner_angle_deg(0.0, false), spinner_angle_deg(SPINNER_PERIOD_MS, false));
        for ms in [0.0, 120.0, 450.0, 1000.0] {
            assert_eq!(spinner_angle_deg(ms, true), 0.0);
        }
    }
}
