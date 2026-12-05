//! Animatable properties with a presentation value and a presentation velocity (docs/design/fluid.md section 9.5).
//!
//! Every animatable property carries the value the model says it should have (`model`), the value on screen
//! (`presentation`) and how fast that is changing (`velocity`), advanced each frame by the spring step.

use crate::spring::{Spring, SpringState};

/// A property below this distance from its model value and this speed is at rest (snaps to the model value).
const REST_DISTANCE: f64 = 1e-4;
const REST_SPEED: f64 = 1e-3;

/// What a retarget does with the velocity (section 9.5 rule 2): keep it unless a token explicitly says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VelocityPolicy {
    #[default]
    Preserve,
    /// the token asks for the new spring to start at zero velocity
    Reset,
}

/// The `MotionRetargeted` telemetry record of Appendix D: property, old velocity, new velocity.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionRetargeted {
    pub property: String,
    pub old_velocity: f64,
    pub new_velocity: f64,
}

/// One animatable property.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedProperty {
    pub name: String,
    /// where the property is going
    pub model: f64,
    /// what is on screen now
    pub presentation: f64,
    /// presentation rate of change, units per second
    pub velocity: f64,
    spring: Spring,
    events: Vec<MotionRetargeted>,
    /// true while a pointer owns the property (section 13 rule 6)
    owned: bool,
}

impl AnimatedProperty {
    /// At rest at `value`, driven by `spring`.
    pub fn new(name: &str, value: f64, spring: Spring) -> Self {
        AnimatedProperty { name: name.to_string(), model: value, presentation: value, velocity: 0.0, spring, events: Vec::new(), owned: false }
    }

    pub fn spring(&self) -> &Spring {
        &self.spring
    }

    /// Start moving towards `target` from wherever the property is, with `spring`.
    pub fn animate_to(&mut self, target: f64, spring: Spring) {
        self.model = target;
        self.spring = spring;
    }

    /// Retarget a running property: position and velocity are kept (unless `policy` is [`VelocityPolicy::Reset`]) and the
    /// new spring starts from them. Emits and returns a [`MotionRetargeted`] record.
    pub fn retarget(&mut self, target: f64, spring: Spring, policy: VelocityPolicy) -> MotionRetargeted {
        let old_velocity = self.velocity;
        if policy == VelocityPolicy::Reset {
            self.velocity = 0.0;
        }
        self.model = target;
        self.spring = spring;
        let record = MotionRetargeted { property: self.name.clone(), old_velocity, new_velocity: self.velocity };
        self.events.push(record.clone());
        record
    }

    /// Give the property a velocity (a fling: a pointer release, a scroll gesture) in units per second.
    pub fn fling(&mut self, velocity: f64) {
        self.velocity = velocity;
    }

    /// Commit a new model value in a transaction (sections 9.5 rule 4 and 7.3). With actions disabled the change is applied
    /// at once: presentation = model and velocity = 0, so a fling after the snap cannot glide. Otherwise the property
    /// animates to the value with `spring`, keeping its velocity.
    pub fn commit(&mut self, value: f64, spring: Spring, actions_disabled: bool) {
        if actions_disabled {
            self.model = value;
            self.presentation = value;
            self.velocity = 0.0;
            self.spring = spring;
        } else {
            self.animate_to(value, spring);
        }
    }

    /// The retarget records emitted since the last call (for the motion recorder).
    pub fn take_events(&mut self) -> Vec<MotionRetargeted> {
        std::mem::take(&mut self.events)
    }

    /// A pointer takes the property (section 13 rule 6): the running animation is suspended and its velocity is carried
    /// into the gesture. Returns that velocity.
    pub fn grab(&mut self) -> f64 {
        self.owned = true;
        self.velocity
    }

    /// True while a pointer owns the property.
    pub fn is_owned(&self) -> bool {
        self.owned
    }

    /// The gesture moves the property to `position` over the last `dt` seconds; velocity follows from the movement.
    /// Only the owner writes: ignored (returns false) when nothing has grabbed the property.
    pub fn gesture_move(&mut self, position: f64, dt: f64) -> bool {
        if !self.owned {
            return false;
        }
        if dt > 0.0 {
            self.velocity = (position - self.presentation) / dt;
        }
        self.presentation = position;
        true
    }

    /// The pointer lets go: ownership returns to the spring, which starts from the gesture's position and velocity.
    pub fn release(&mut self) {
        self.owned = false;
    }

    /// Advance one frame of `dt` seconds with the spring step; presentation and velocity are updated together. While a
    /// pointer owns the property the animation writes nothing.
    pub fn advance(&mut self, dt: f64) {
        if self.owned {
            return;
        }
        if self.is_at_rest() {
            self.presentation = self.model;
            self.velocity = 0.0;
            return;
        }
        let next = self.spring.step(SpringState::new(self.presentation, self.velocity), self.model, dt);
        self.presentation = next.position;
        self.velocity = next.velocity;
        if self.is_at_rest() {
            self.presentation = self.model;
            self.velocity = 0.0;
        }
    }

    /// True once presentation has reached the model value and stopped.
    pub fn is_at_rest(&self) -> bool {
        (self.presentation - self.model).abs() <= REST_DISTANCE && self.velocity.abs() <= REST_SPEED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard() -> Spring {
        Spring::classic(0.35, 0.86)
    }

    #[test]
    fn velocity_is_the_rate_of_change_of_presentation() {
        let dt = 1.0 / 60.0;
        let mut p = AnimatedProperty::new("x", 0.0, standard());
        p.animate_to(100.0, standard());
        let mut pos = vec![p.presentation];
        let mut vel = vec![p.velocity];
        for _ in 0..3 {
            p.advance(dt);
            pos.push(p.presentation);
            vel.push(p.velocity);
        }
        // the central finite difference of the presentation values brackets the velocity of the frame between them
        let fd = (pos[3] - pos[1]) / (2.0 * dt);
        assert!(fd > 0.0);
        assert!((vel[2] - fd).abs() <= 0.05 * fd, "velocity {} vs finite difference {fd}", vel[2]);
        // the one-sided differences bracket the reported velocity too
        let (back, fwd) = ((pos[2] - pos[1]) / dt, (pos[3] - pos[2]) / dt);
        assert!(back < vel[2] && vel[2] < fwd);
        assert_eq!(p.model, 100.0);
    }

    #[test]
    fn property_settles_at_the_model_value_with_zero_velocity() {
        let mut p = AnimatedProperty::new("x", 0.0, standard());
        p.animate_to(100.0, standard());
        for _ in 0..240 {
            p.advance(1.0 / 60.0);
        }
        assert_eq!((p.presentation, p.velocity), (100.0, 0.0));
        assert!(p.is_at_rest());
    }

    #[test]
    fn retarget_keeps_velocity_and_motion_stays_smooth() {
        let dt = 1.0 / 60.0;
        let mut p = AnimatedProperty::new("x", 0.0, standard());
        p.animate_to(100.0, standard());
        let mut positions = vec![p.presentation];
        let mut retargeted = None;
        for frame in 1..=120 {
            if frame == 7 {
                // t = 0.1 s: the user changes their mind
                let before = (p.presentation, p.velocity);
                let rec = p.retarget(20.0, standard(), VelocityPolicy::Preserve);
                assert!((rec.old_velocity - rec.new_velocity).abs() < 1e-9);
                assert!((rec.old_velocity - before.1).abs() < 1e-9);
                assert_eq!((p.presentation, p.velocity), before, "position and velocity untouched");
                assert!(before.1 > 100.0, "it was moving fast: {}", before.1);
                retargeted = Some(rec);
            }
            p.advance(dt);
            positions.push(p.presentation);
        }
        let rec = retargeted.unwrap();
        assert_eq!(rec.property, "x");
        assert_eq!(p.take_events().len(), 1);
        assert!(p.take_events().is_empty());
        // From the frame before the retarget on: while the motion continues the same way (up to the turning point, where the
        // new target pulls it back) no delta jumps by more than 1.5x the delta before it; past the turning point the
        // velocity ramps up from zero, so there the check is that the delta changes by a bounded step (continuous
        // acceleration, no hitch) instead of a ratio of numbers that start near zero.
        let deltas: Vec<f64> = positions.windows(2).skip(5).map(|w| w[1] - w[0]).collect();
        let peak = deltas.iter().fold(0.0f64, |m, d| m.max(d.abs()));
        let mut continuing = true;
        for w in deltas.windows(2) {
            continuing = continuing && w[0] > 0.0 && w[1] > 0.0;
            if continuing {
                assert!(w[1] <= 1.5 * w[0], "delta jumped from {} to {}", w[0], w[1]);
            }
            assert!((w[1] - w[0]).abs() <= 0.6 * peak, "delta stepped from {} to {}", w[0], w[1]);
        }
        // across the retarget itself the delta shrinks smoothly (it does not restart from zero velocity)
        assert!(deltas[1] > 0.0 && deltas[1] < deltas[0]);
        // it overshoots the new target on the way in (it was moving past 20) and settles on it
        assert!(positions.iter().cloned().fold(0.0, f64::max) > 20.0);
        assert_eq!(p.presentation, 20.0);
    }

    #[test]
    fn velocity_is_continuous_across_the_retarget_frame() {
        // the frame after the retarget continues from the pre-retarget velocity: v1 = spring(v0) not spring(0)
        let dt = 1.0 / 60.0;
        let mut kept = AnimatedProperty::new("x", 0.0, standard());
        kept.animate_to(100.0, standard());
        for _ in 0..6 {
            kept.advance(dt);
        }
        let mut reset = kept.clone();
        kept.retarget(20.0, standard(), VelocityPolicy::Preserve);
        reset.retarget(20.0, standard(), VelocityPolicy::Reset);
        assert_eq!(reset.velocity, 0.0);
        kept.advance(dt);
        reset.advance(dt);
        assert!(kept.presentation > reset.presentation, "kept velocity carries it further");
    }

    #[test]
    fn disabled_actions_commit_zeroes_velocity_and_does_not_glide() {
        let dt = 1.0 / 60.0;
        let mut p = AnimatedProperty::new("x", 0.0, standard());
        p.fling(900.0);
        p.animate_to(0.0, standard());
        for _ in 0..5 {
            p.advance(dt);
        }
        assert!(p.velocity.abs() > 50.0 && p.presentation > 1.0, "flung property is moving");
        p.commit(250.0, standard(), true);
        assert_eq!((p.model, p.presentation, p.velocity), (250.0, 250.0, 0.0));
        for frame in 0..30 {
            p.advance(dt);
            assert_eq!(p.presentation, 250.0, "frame {frame}");
            assert_eq!(p.velocity, 0.0, "frame {frame}");
        }
    }

    #[test]
    fn enabled_actions_commit_animates_and_keeps_the_fling() {
        let dt = 1.0 / 60.0;
        let mut p = AnimatedProperty::new("x", 0.0, standard());
        p.fling(900.0);
        p.commit(250.0, standard(), false);
        assert_eq!(p.velocity, 900.0);
        assert_eq!(p.presentation, 0.0);
        p.advance(dt);
        assert!(p.presentation > 0.0 && p.presentation < 250.0);
    }

    #[test]
    fn a_grab_suspends_the_animation_and_release_hands_back_the_gesture_velocity() {
        let dt = 1.0 / 60.0;
        let mut p = AnimatedProperty::new("x", 0.0, standard());
        p.animate_to(100.0, standard());
        for _ in 0..6 {
            p.advance(dt);
        }
        // t = 0.1 s: grabbed mid-flight
        let anim_velocity = p.velocity;
        let grabbed_at = p.presentation;
        assert!(anim_velocity > 100.0);
        assert_eq!(p.grab(), anim_velocity);
        assert!(p.is_owned());
        // the gesture starts with the animation's velocity
        assert_eq!(p.velocity, anim_velocity);
        // the model animation produces no writes while owned
        for _ in 0..30 {
            p.advance(dt);
        }
        assert_eq!((p.presentation, p.velocity), (grabbed_at, anim_velocity));
        // the pointer drags it at 300 px/s for a few frames
        for i in 1..=4 {
            assert!(p.gesture_move(grabbed_at + 300.0 * dt * i as f64, dt));
        }
        assert!((p.velocity - 300.0).abs() < 1e-9);
        p.advance(dt);
        assert!((p.velocity - 300.0).abs() < 1e-9, "still owned");
        // release: the spring starts from the gesture velocity
        let (pos, vel) = (p.presentation, p.velocity);
        p.release();
        assert!(!p.is_owned());
        let expect = standard().step(SpringState::new(pos, vel), 100.0, dt);
        p.advance(dt);
        assert!((p.presentation - expect.position).abs() < 1e-12 && (p.velocity - expect.velocity).abs() < 1e-12);
        // a gesture write from a property nobody grabbed is refused
        assert!(!p.gesture_move(5.0, dt));
    }
}
