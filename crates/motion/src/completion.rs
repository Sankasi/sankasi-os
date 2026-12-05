//! BL2027: completion criteria (docs/design/fluid.md section 9.1). Each animation reports *logically complete* when its target
//! is reached and *removed* when its surface leaves the render tree; callers can wait on either. A fade-out is complete when
//! its opacity reaches 0, but its surface is only removed after it is unmapped, which can only follow completion: the
//! ordering is always complete before removed.

use std::collections::BTreeMap;

/// What an animation tells its callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationEvent {
    /// the animation reached its target value
    LogicallyComplete(String),
    /// the animated surface left the render tree
    Removed(String),
}

#[derive(Debug, Default, Clone, Copy)]
struct Life {
    target: f64,
    complete: bool,
    unmapped: bool,
    removed: bool,
}

/// The completion state of the running animations, by name.
#[derive(Debug, Default)]
pub struct Completion {
    lives: BTreeMap<String, Life>,
    events: Vec<AnimationEvent>,
}

/// Within this of its target an animation has arrived (the settle band of the springs).
const ARRIVED: f64 = 1e-3;

impl Completion {
    pub fn new() -> Self {
        Self::default()
    }

    /// An animation named `name` towards `target` begins.
    pub fn begin(&mut self, name: &str, target: f64) {
        self.lives.insert(name.to_string(), Life { target, ..Life::default() });
    }

    /// The animation's presentation value this frame. Fires `LogicallyComplete` once, when the target is reached; a surface
    /// that was unmapped while it still ran is removed right after.
    pub fn value(&mut self, name: &str, value: f64) {
        let Some(l) = self.lives.get_mut(name) else { return };
        if !l.complete && (value - l.target).abs() <= ARRIVED {
            l.complete = true;
            self.events.push(AnimationEvent::LogicallyComplete(name.to_string()));
            if l.unmapped && !l.removed {
                l.removed = true;
                self.events.push(AnimationEvent::Removed(name.to_string()));
            }
        }
    }

    /// The animated surface was unmapped (it left the render tree). Removal is reported once the animation is also complete,
    /// so it never precedes completion.
    pub fn surface_unmapped(&mut self, name: &str) {
        let Some(l) = self.lives.get_mut(name) else { return };
        l.unmapped = true;
        if l.complete && !l.removed {
            l.removed = true;
            self.events.push(AnimationEvent::Removed(name.to_string()));
        }
    }

    /// The animation was replaced or interrupted: it will not complete, and nothing more is reported for it.
    pub fn cancel(&mut self, name: &str) {
        self.lives.remove(name);
    }

    /// Whether the animation is logically complete (a caller may wait on this).
    pub fn is_complete(&self, name: &str) -> bool {
        self.lives.get(name).is_some_and(|l| l.complete)
    }

    /// Whether the animated surface has been removed (a caller may wait on this).
    pub fn is_removed(&self, name: &str) -> bool {
        self.lives.get(name).is_some_and(|l| l.removed)
    }

    /// The events since the last call, in the order they fired.
    pub fn take_events(&mut self) -> Vec<AnimationEvent> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::property::AnimatedProperty;
    use crate::spring::SpringToken;

    #[test]
    fn a_fade_out_completes_at_its_target_and_is_removed_after_the_surface_is_unmapped_in_that_order() {
        let spring = SpringToken::named("geometry.standard").unwrap().spring();
        let mut opacity = AnimatedProperty::new("opacity", 1.0, spring.clone());
        opacity.animate_to(0.0, spring);
        let mut c = Completion::new();
        c.begin("fade-out", 0.0);
        let dt = 1.0 / 60.0;
        let mut frames = 0;
        while !c.is_complete("fade-out") {
            opacity.advance(dt);
            c.value("fade-out", opacity.presentation);
            frames += 1;
            assert!(frames < 600, "the fade-out arrives");
            if !c.is_complete("fade-out") {
                assert!(c.take_events().is_empty(), "nothing fires before the target is reached");
            }
        }
        assert!(opacity.presentation.abs() <= 1e-3, "complete at the target value: {}", opacity.presentation);
        assert!(!c.is_removed("fade-out"), "the surface is still in the tree");
        assert_eq!(c.take_events(), vec![AnimationEvent::LogicallyComplete("fade-out".into())]);

        // the surface is unmapped after the fade: only now is it removed
        c.surface_unmapped("fade-out");
        assert!(c.is_removed("fade-out"));
        assert_eq!(c.take_events(), vec![AnimationEvent::Removed("fade-out".into())]);

        // more frames fire nothing again
        c.value("fade-out", 0.0);
        assert!(c.take_events().is_empty(), "each event fires once");
    }

    #[test]
    fn a_surface_unmapped_while_the_animation_still_runs_is_removed_only_after_it_completes() {
        let mut c = Completion::new();
        c.begin("a", 0.0);
        c.value("a", 0.6);
        c.surface_unmapped("a");
        assert!(!c.is_removed("a"));
        assert!(c.take_events().is_empty());
        c.value("a", 0.0);
        assert_eq!(c.take_events(), vec![AnimationEvent::LogicallyComplete("a".into()), AnimationEvent::Removed("a".into())], "complete before removed");
    }
}
