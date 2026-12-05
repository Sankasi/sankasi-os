//! Phases (docs/design/fluid.md section 9.6, BL1644): a small ordered set of states, each with its own animation token and
//! trigger. A phase that plays motion names the spring token it animates with; a trigger moves the machine to another phase
//! by retargeting the one animated property, so a reversal in the middle of a motion keeps the position and the velocity
//! (section 9.5 rule 2) instead of restarting from the end. A resting phase plays nothing; a moving phase hands over to the
//! phase named in `settles_to` when the property comes to rest.

use crate::property::{AnimatedProperty, MotionRetargeted, VelocityPolicy};
use crate::spring::SpringToken;

/// One phase of a [`PhaseSet`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Phase {
    pub name: &'static str,
    /// the spring token of the motion this phase plays; `None` for a resting phase
    pub token: Option<&'static str>,
    /// the value of the animated property this phase heads for
    pub target: f64,
    /// (trigger, phase entered): what moves the machine out of this phase
    pub on: &'static [(&'static str, &'static str)],
    /// the phase entered by itself when the motion settles
    pub settles_to: Option<&'static str>,
}

/// The ordered phases of a feature.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaseSet {
    pub name: &'static str,
    pub phases: &'static [Phase],
}

impl PhaseSet {
    pub fn index(&self, name: &str) -> Option<usize> {
        self.phases.iter().position(|p| p.name == name)
    }

    /// The set is well formed: unique names, every trigger and settle target names a phase, every token exists, and only a
    /// moving phase settles.
    pub fn validate(&self) -> Result<(), String> {
        for (i, p) in self.phases.iter().enumerate() {
            if self.phases[..i].iter().any(|q| q.name == p.name) {
                return Err(format!("{}: phase {} is declared twice", self.name, p.name));
            }
            for (trigger, to) in p.on {
                if self.index(to).is_none() {
                    return Err(format!("{}: trigger {trigger} of {} names the unknown phase {to}", self.name, p.name));
                }
            }
            if let Some(to) = p.settles_to {
                if self.index(to).is_none() {
                    return Err(format!("{}: {} settles to the unknown phase {to}", self.name, p.name));
                }
                if p.token.is_none() {
                    return Err(format!("{}: {} is a resting phase and cannot settle", self.name, p.name));
                }
            }
            if let Some(t) = p.token {
                if SpringToken::named(t).is_none() {
                    return Err(format!("{}: phase {} names the unknown token {t}", self.name, p.name));
                }
            }
        }
        Ok(())
    }
}

/// The launcher: closed, opening, open, closing. Opening settles like any geometry (geometry.standard); closing leaves
/// faster (geometry.quick). Show during closing and hide during opening reverse the motion where it is.
pub const LAUNCHER: PhaseSet = PhaseSet {
    name: "launcher",
    phases: &[
        Phase { name: "closed", token: None, target: 0.0, on: &[("show", "opening")], settles_to: None },
        Phase { name: "opening", token: Some("geometry.standard"), target: 1.0, on: &[("hide", "closing")], settles_to: Some("open") },
        Phase { name: "open", token: None, target: 1.0, on: &[("hide", "closing")], settles_to: None },
        Phase { name: "closing", token: Some("geometry.quick"), target: 0.0, on: &[("show", "opening")], settles_to: Some("closed") },
    ],
};

/// A running phase machine: the current phase and the one property it animates (0 to 1 for the launcher).
#[derive(Debug, Clone)]
pub struct PhaseMachine {
    set: PhaseSet,
    current: usize,
    prop: AnimatedProperty,
    visited: Vec<&'static str>,
    retargets: Vec<MotionRetargeted>,
}

impl PhaseMachine {
    /// At rest in phase `start`. Panics on a malformed set: sets are constants, checked by their own tests.
    pub fn new(set: PhaseSet, start: &str) -> PhaseMachine {
        set.validate().expect("a well formed phase set");
        let current = set.index(start).expect("the start phase exists");
        let target = set.phases[current].target;
        let spring = SpringToken::named("geometry.standard").expect("geometry.standard").spring();
        PhaseMachine { set, current, prop: AnimatedProperty::new(set.name, target, spring), visited: vec![set.phases[current].name], retargets: Vec::new() }
    }

    pub fn phase(&self) -> &'static str {
        self.set.phases[self.current].name
    }

    /// Where the property is now.
    pub fn progress(&self) -> f64 {
        self.prop.presentation
    }

    /// How fast it is moving, units per second.
    pub fn velocity(&self) -> f64 {
        self.prop.velocity
    }

    /// Take over a motion that something else was playing: the property is at `progress` moving at `velocity` (units per
    /// second), so the next retarget carries them.
    pub fn seed(&mut self, progress: f64, velocity: f64) {
        self.prop.presentation = progress;
        self.prop.velocity = velocity;
    }

    /// The phases entered, in order, starting with the start phase.
    pub fn visited(&self) -> &[&'static str] {
        &self.visited
    }

    /// The retarget records of reversals since the last call.
    pub fn take_retargets(&mut self) -> Vec<MotionRetargeted> {
        std::mem::take(&mut self.retargets)
    }

    fn enter(&mut self, to: usize) {
        let from_moving = self.set.phases[self.current].token.is_some();
        self.current = to;
        self.visited.push(self.set.phases[to].name);
        let p = self.set.phases[to];
        match p.token {
            Some(t) => {
                // retarget: position and velocity are kept, the new spring starts from them
                let spring = SpringToken::named(t).expect("validated token").spring();
                let rec = self.prop.retarget(p.target, spring, VelocityPolicy::Preserve);
                if from_moving {
                    self.retargets.push(rec);
                } else {
                    self.prop.take_events();
                }
            }
            None => {
                self.prop.model = p.target;
            }
        }
    }

    /// A trigger fires. Returns true when it moved the machine; a trigger the current phase does not handle is ignored.
    pub fn fire(&mut self, trigger: &str) -> bool {
        let Some((_, to)) = self.set.phases[self.current].on.iter().find(|(t, _)| *t == trigger) else { return false };
        let to = self.set.index(to).expect("validated");
        self.enter(to);
        true
    }

    /// One frame of `dt` seconds; a moving phase whose property has settled hands over to its `settles_to` phase.
    pub fn advance(&mut self, dt: f64) {
        self.prop.advance(dt);
        let p = self.set.phases[self.current];
        if let (Some(next), true) = (p.settles_to, self.prop.is_at_rest()) {
            let to = self.set.index(next).expect("validated");
            self.current = to;
            self.visited.push(self.set.phases[to].name);
            self.prop.model = self.set.phases[to].target;
        }
    }

    /// True while the property moves.
    pub fn is_moving(&self) -> bool {
        self.set.phases[self.current].token.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 60.0;

    #[test]
    fn the_launcher_phase_set_is_well_formed_and_ordered() {
        LAUNCHER.validate().unwrap();
        let names: Vec<&str> = LAUNCHER.phases.iter().map(|p| p.name).collect();
        assert_eq!(names, ["closed", "opening", "open", "closing"]);
        assert_ne!(LAUNCHER.phases[1].token, LAUNCHER.phases[3].token, "each moving phase has its own token");
    }

    #[test]
    fn a_malformed_set_is_refused_with_the_reason() {
        const BAD: PhaseSet = PhaseSet { name: "bad", phases: &[Phase { name: "a", token: None, target: 0.0, on: &[("go", "nowhere")], settles_to: None }] };
        assert!(BAD.validate().unwrap_err().contains("nowhere"));
        const REST: PhaseSet = PhaseSet { name: "rest", phases: &[Phase { name: "a", token: None, target: 0.0, on: &[], settles_to: Some("a") }] };
        assert!(REST.validate().unwrap_err().contains("resting"));
        const TOKEN: PhaseSet = PhaseSet { name: "tok", phases: &[Phase { name: "a", token: Some("geometry.nope"), target: 0.0, on: &[], settles_to: None }] };
        assert!(TOKEN.validate().unwrap_err().contains("geometry.nope"));
    }

    #[test]
    fn open_then_close_visits_the_phases_in_order() {
        let mut m = PhaseMachine::new(LAUNCHER, "closed");
        assert!(!m.fire("hide"), "closed ignores hide");
        assert!(m.fire("show"));
        for _ in 0..120 {
            m.advance(DT);
        }
        assert_eq!((m.phase(), m.progress()), ("open", 1.0));
        assert!(m.fire("hide"));
        for _ in 0..120 {
            m.advance(DT);
        }
        assert_eq!((m.phase(), m.progress()), ("closed", 0.0));
        assert_eq!(m.visited(), ["closed", "opening", "open", "closing", "closed"]);
    }

    #[test]
    fn a_reversal_in_the_middle_of_opening_retargets_and_keeps_position_and_velocity() {
        let mut m = PhaseMachine::new(LAUNCHER, "closed");
        m.fire("show");
        for _ in 0..8 {
            m.advance(DT);
        }
        let (pos, vel) = (m.progress(), m.velocity());
        assert!(pos > 0.05 && pos < 0.95 && vel > 0.5, "opening is under way: {pos} {vel}");
        assert!(m.fire("hide"));
        assert_eq!(m.phase(), "closing");
        assert_eq!((m.progress(), m.velocity()), (pos, vel), "the reversal does not jump or restart");
        let rec = m.take_retargets();
        assert_eq!(rec.len(), 1);
        assert_eq!((rec[0].old_velocity, rec[0].new_velocity), (vel, vel));
        // continuity: the first frame after the reversal is exactly the closing spring stepped from the opening's position and
        // velocity; a restart from rest would give a different (near zero) velocity
        let quick = SpringToken::named("geometry.quick").unwrap().spring();
        let want = quick.step(crate::spring::SpringState::new(pos, vel), 0.0, DT);
        m.advance(DT);
        assert!((m.velocity() - want.velocity).abs() < 1e-9 && (m.progress() - want.position).abs() < 1e-9, "{} vs {}", m.velocity(), want.velocity);
        for _ in 0..90 {
            m.advance(DT);
        }
        assert_eq!(m.phase(), "closed");
        assert_eq!(m.visited(), ["closed", "opening", "closing", "closed"]);
        assert!(m.progress() >= 0.0, "closing does not undershoot the closed position");
    }

    #[test]
    fn showing_again_during_closing_reverses_back_to_opening() {
        let mut m = PhaseMachine::new(LAUNCHER, "open");
        m.fire("hide");
        for _ in 0..5 {
            m.advance(DT);
        }
        let v = m.velocity();
        assert!(v < 0.0);
        assert!(m.fire("show"));
        assert_eq!((m.phase(), m.velocity()), ("opening", v));
        for _ in 0..120 {
            m.advance(DT);
        }
        assert_eq!(m.visited(), ["open", "closing", "opening", "open"]);
    }
}
