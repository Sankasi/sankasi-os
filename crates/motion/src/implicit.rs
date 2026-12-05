//! BL2028: implicit animation policy (docs/design/fluid.md section 9.1). Implicit animation is off by default at the scene
//! layer and opt-in per component context: an unmarked property change jumps, a marked one animates with its token, and a
//! marked context that names no token (or one that does not suit the property) is a configuration error, never a guess.

use crate::fluid::{self, Motion, Property, Settings};
use crate::property::AnimatedProperty;
use crate::spring::Spring;
use std::collections::BTreeMap;

/// A component context: whether it opted in to implicit animation, and with which token.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Context {
    pub name: String,
    /// opted in
    pub implicit: bool,
    /// the Appendix B token a marked change animates with
    pub token: Option<String>,
}

impl Context {
    /// A context that did not opt in: its changes jump.
    pub fn unmarked(name: &str) -> Self {
        Context { name: name.into(), implicit: false, token: None }
    }
    /// A context that opted in with `token`.
    pub fn marked(name: &str, token: &str) -> Self {
        Context { name: name.into(), implicit: true, token: Some(token.into()) }
    }
    /// A context that opted in and forgot the token: setting through it is an error.
    pub fn marked_without_token(name: &str) -> Self {
        Context { name: name.into(), implicit: true, token: None }
    }
}

/// A timed change (a duration token): from, to, over `ms`, easing out.
#[derive(Debug, Clone, Copy)]
struct Tween {
    from: f64,
    to: f64,
    ms: f64,
    elapsed_ms: f64,
}

impl Tween {
    fn value(&self) -> f64 {
        let t = (self.elapsed_ms / self.ms.max(1e-6)).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(3))
    }
    fn done(&self) -> bool {
        self.elapsed_ms >= self.ms
    }
}

#[derive(Debug)]
struct Prop {
    kind: Property,
    spring: AnimatedProperty,
    tween: Option<Tween>,
}

/// The scene layer's properties.
#[derive(Debug, Default)]
pub struct SceneLayer {
    props: BTreeMap<String, Prop>,
    settings: Settings,
}

impl SceneLayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A property at rest at `value`.
    pub fn insert(&mut self, name: &str, kind: Property, value: f64) {
        let rest = Spring::new(1.0, 1.0, 1.0);
        self.props.insert(name.to_string(), Prop { kind, spring: AnimatedProperty::new(name, value, rest), tween: None });
    }

    pub fn contains(&self, name: &str) -> bool {
        self.props.contains_key(name)
    }

    /// Change `property` to `value` from within `ctx`: unmarked contexts jump (presentation = model, no velocity), marked ones
    /// animate with their token's spring or duration. Errors: unknown property; a marked context without a token; a token
    /// that is not the property's family (`fluid::resolve` names both).
    pub fn set(&mut self, ctx: &Context, property: &str, value: f64) -> Result<(), String> {
        let p = self.props.get_mut(property).ok_or_else(|| format!("no property '{property}' in the scene"))?;
        let rest = Spring::new(1.0, 1.0, 1.0);
        if !ctx.implicit {
            p.tween = None;
            p.spring.commit(value, rest, true);
            return Ok(());
        }
        let token = ctx.token.as_deref().ok_or_else(|| {
            format!("context '{}' opts in to implicit animation but names no motion token (set '{property}' needs one)", ctx.name)
        })?;
        let here = p.tween.map_or(p.spring.presentation, |t| t.value());
        match fluid::resolve(token, p.kind, &self.settings)?.motion {
            Motion::Spring(s) => {
                p.tween = None;
                p.spring.presentation = here;
                p.spring.commit(value, s, false);
            }
            Motion::Duration { ms, .. } => {
                // a timed token: the value eases to the target over its duration
                p.spring.commit(value, rest, true);
                p.spring.presentation = value;
                p.tween = Some(Tween { from: here, to: value, ms, elapsed_ms: 0.0 });
            }
            // a substitute (cross-fade, instant, ...): the value is reached at once
            _ => {
                p.tween = None;
                p.spring.commit(value, rest, true);
            }
        }
        Ok(())
    }

    /// The presentation value (what is drawn).
    pub fn presentation(&self, property: &str) -> Option<f64> {
        self.props.get(property).map(|p| p.tween.map_or(p.spring.presentation, |t| t.value()))
    }

    /// Advance one frame.
    pub fn advance(&mut self, dt: f64) {
        for p in self.props.values_mut() {
            if let Some(t) = p.tween.as_mut() {
                t.elapsed_ms += dt * 1000.0;
                if t.done() {
                    p.tween = None;
                }
            }
            p.spring.advance(dt);
        }
    }

    pub fn is_animating(&self) -> bool {
        self.props.values().any(|p| p.tween.is_some() || !p.spring.is_at_rest())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each property's presentation over `n` frames, advancing the scene once per frame.
    fn frames(scene: &mut SceneLayer, names: &[&str], n: usize) -> Vec<Vec<f64>> {
        let mut v: Vec<Vec<f64>> = names.iter().map(|k| vec![scene.presentation(k).unwrap()]).collect();
        for _ in 0..n {
            scene.advance(1.0 / 60.0);
            for (i, k) in names.iter().enumerate() {
                v[i].push(scene.presentation(k).unwrap());
            }
        }
        v
    }

    #[test]
    fn an_unmarked_change_jumps_and_a_marked_one_animates_with_its_token() {
        let mut scene = SceneLayer::new();
        scene.insert("a.x", Property::Position, 0.0);
        scene.insert("b.x", Property::Position, 0.0);
        scene.set(&Context::unmarked("plain"), "a.x", 100.0).unwrap();
        scene.set(&Context::marked("sheet", "geometry.standard"), "b.x", 100.0).unwrap();
        let seq = frames(&mut scene, &["a.x", "b.x"], 30);
        let (a, b) = (&seq[0], &seq[1]);
        // unmarked: one frame with the final value, then nothing moves
        assert_eq!(a[0], 100.0, "the first frame already has the final value");
        assert!(a.iter().all(|v| *v == 100.0));
        // marked: an interpolated sequence that starts at the old value and arrives at the new
        assert_eq!(b[0], 0.0);
        assert!(b.windows(2).all(|w| w[1] >= w[0]), "monotone for a standard spring");
        assert!(b[1] > 0.0 && b[1] < 100.0 && b[5] > b[1] && b[5] < 100.0, "interpolated: {:?}", &b[..6]);
        assert!((b[30] - 100.0).abs() < 1.0);
        assert!(!scene.is_animating() || b[30] < 100.0);
    }

    #[test]
    fn a_marked_context_without_a_token_or_with_the_wrong_family_is_a_configuration_error() {
        let mut scene = SceneLayer::new();
        scene.insert("w.x", Property::Position, 0.0);
        scene.insert("w.opacity", Property::Opacity, 0.0);
        let e = scene.set(&Context::marked_without_token("sidebar"), "w.x", 5.0).unwrap_err();
        assert!(e.contains("sidebar") && e.contains("no motion token") && e.contains("w.x"), "{e}");
        assert_eq!(scene.presentation("w.x"), Some(0.0), "nothing was changed");
        // a token of the wrong family is refused by name
        let e = scene.set(&Context::marked("fade", "geometry.standard"), "w.opacity", 1.0).unwrap_err();
        assert!(e.contains("Opacity") && e.contains("geometry.standard"), "{e}");
        assert!(scene.set(&Context::unmarked("c"), "nope", 1.0).is_err());
    }

    #[test]
    fn a_marked_context_with_a_duration_token_eases_over_the_token_and_an_unmarked_one_still_jumps() {
        let mut scene = SceneLayer::new();
        scene.insert("w.opacity", Property::Opacity, 1.0);
        scene.insert("v.opacity", Property::Opacity, 1.0);
        scene.set(&Context::marked("rule", "light.fade"), "w.opacity", 0.5).unwrap();
        scene.set(&Context::unmarked("client"), "v.opacity", 0.5).unwrap();
        assert_eq!(scene.presentation("w.opacity"), Some(1.0), "starts where it was");
        assert_eq!(scene.presentation("v.opacity"), Some(0.5), "an unmarked change jumps");
        let mut seen = vec![];
        for _ in 0..10 {
            scene.advance(0.0167);
            seen.push(scene.presentation("w.opacity").unwrap());
        }
        assert!(seen.windows(2).all(|w| w[1] <= w[0]) && seen[0] < 1.0 && seen[0] > 0.5, "{seen:?}");
        assert_eq!(*seen.last().unwrap(), 0.5, "arrived within light.fade's 120 ms");
        assert!(!scene.is_animating());
    }
}
