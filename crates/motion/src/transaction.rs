//! Property-level transactions (docs/design/fluid.md section 7.3): the atomic application of many animated changes.
//!
//! The surface-level model (`compositor/src/transaction.rs`, OR2) makes the surfaces of one window change in one frame; this
//! is the same rule one level down, for properties. A transaction stages changes (invisible until commit), and one commit
//! starts every property on the same frame with one duration and one timing function, so a frame never shows only some
//! of the properties changed. Completion fires exactly once, after the last property it drives has settled.

use crate::Curve;
use std::collections::BTreeMap;

/// A transaction under construction: staged property changes and how they animate.
pub struct Transaction {
    changes: Vec<(String, f64)>,
    duration: f64,
    timing: Curve,
    actions_disabled: bool,
    completion: Option<Box<dyn FnOnce()>>,
}

impl Transaction {
    /// Begin a transaction with `duration` seconds on the linear timing function.
    pub fn begin(duration: f64) -> Self {
        Transaction { changes: Vec::new(), duration, timing: Curve::Linear, actions_disabled: false, completion: None }
    }

    pub fn timing(mut self, curve: Curve) -> Self {
        self.timing = curve;
        self
    }

    /// With actions disabled the change applies at once: no animation, velocity zero (section 9.5 rule 4).
    pub fn actions_disabled(mut self, disabled: bool) -> Self {
        self.actions_disabled = disabled;
        self
    }

    /// Run `f` once when the transaction is complete.
    pub fn on_complete(mut self, f: impl FnOnce() + 'static) -> Self {
        self.completion = Some(Box::new(f));
        self
    }

    /// Stage a change; nothing is visible before [`Scene::commit`].
    pub fn set(mut self, property: &str, target: f64) -> Self {
        self.changes.push((property.to_string(), target));
        self
    }
}

struct Driver {
    from: f64,
    to: f64,
}

struct Running {
    id: u64,
    elapsed: f64,
    duration: f64,
    timing: Curve,
    drivers: BTreeMap<String, Driver>,
    completion: Option<Box<dyn FnOnce()>>,
}

/// The presented value of every property, advanced a frame at a time.
#[derive(Default)]
pub struct Scene {
    values: BTreeMap<String, f64>,
    running: Vec<Running>,
    next_id: u64,
}

impl Scene {
    pub fn new() -> Self {
        Scene::default()
    }

    /// Declare a property at rest.
    pub fn insert(&mut self, property: &str, value: f64) {
        self.values.insert(property.to_string(), value);
    }

    pub fn value(&self, property: &str) -> Option<f64> {
        self.values.get(property).copied()
    }

    /// The coherent visual state of this frame: every property's presented value.
    pub fn snapshot(&self) -> BTreeMap<String, f64> {
        self.values.clone()
    }

    pub fn is_animating(&self) -> bool {
        !self.running.is_empty()
    }

    /// Commit: every staged change starts now, from where its property is on screen. A later transaction takes over a
    /// property from an earlier one; the earlier one completes when it has nothing left to drive.
    pub fn commit(&mut self, mut tx: Transaction) {
        let instant = tx.actions_disabled || tx.duration <= 0.0;
        // supersede first so an earlier transaction may complete, then start (or apply) the new one
        let props: Vec<String> = tx.changes.iter().map(|c| c.0.clone()).collect();
        for r in &mut self.running {
            for p in &props {
                r.drivers.remove(p);
            }
        }
        if instant {
            for (p, target) in &tx.changes {
                self.values.insert(p.clone(), *target);
            }
            if let Some(f) = tx.completion.take() {
                f();
            }
            self.reap();
            return;
        }
        let mut drivers = BTreeMap::new();
        for (p, target) in &tx.changes {
            let from = self.values.get(p).copied().unwrap_or(*target);
            drivers.insert(p.clone(), Driver { from, to: *target });
            self.values.entry(p.clone()).or_insert(*target);
        }
        self.next_id += 1;
        self.running.push(Running {
            id: self.next_id,
            elapsed: 0.0,
            duration: tx.duration,
            timing: tx.timing,
            drivers,
            completion: tx.completion.take(),
        });
        self.reap();
    }

    /// Advance one frame of `dt` seconds. Every running transaction moves all of its properties together.
    pub fn advance(&mut self, dt: f64) {
        for r in &mut self.running {
            r.elapsed += dt;
            // a frame clock accumulates rounding error: within a nanosecond of the end is the end
            let u = if r.elapsed >= r.duration - 1e-9 { 1.0 } else { r.elapsed / r.duration };
            let eased = r.timing.eval(u);
            for (p, d) in &r.drivers {
                self.values.insert(p.clone(), if u >= 1.0 { d.to } else { d.from + (d.to - d.from) * eased });
            }
            if u >= 1.0 {
                r.drivers.clear();
            }
        }
        self.reap();
    }

    /// Complete (once) every transaction that no longer drives a property.
    fn reap(&mut self) {
        let mut done = Vec::new();
        self.running.retain_mut(|r| {
            if r.drivers.is_empty() {
                done.push(r.completion.take());
                false
            } else {
                true
            }
        });
        for f in done.into_iter().flatten() {
            f();
        }
    }

    #[allow(dead_code)]
    fn running_ids(&self) -> Vec<u64> {
        self.running.iter().map(|r| r.id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn scene() -> Scene {
        let mut s = Scene::new();
        for (p, v) in [("x", 0.0), ("width", 100.0), ("opacity", 1.0)] {
            s.insert(p, v);
        }
        s
    }

    #[test]
    fn a_three_property_commit_never_shows_an_intermediate_state() {
        let mut s = scene();
        let start = s.snapshot();
        let done = Rc::new(Cell::new(0));
        let d = done.clone();
        let tx = Transaction::begin(0.25)
            .timing(Curve::Bezier([0.2, 0.8, 0.2, 1.0]))
            .set("x", 200.0)
            .set("width", 300.0)
            .set("opacity", 0.0)
            .on_complete(move || d.set(d.get() + 1));
        // staged changes are invisible until the commit
        assert_eq!(s.snapshot(), start);
        s.commit(tx);
        let mut frames = vec![s.snapshot()];
        for _ in 0..30 {
            s.advance(1.0 / 60.0);
            frames.push(s.snapshot());
        }
        let targets: BTreeMap<String, f64> = [("x", 200.0), ("width", 300.0), ("opacity", 0.0)].map(|(k, v)| (k.to_string(), v)).into();
        for (i, f) in frames.iter().enumerate() {
            let moved: Vec<bool> = f.iter().map(|(k, v)| *v != start[k]).collect();
            assert!(moved.iter().all(|m| *m) || moved.iter().all(|m| !*m), "frame {i} shows a partial change: {f:?}");
            // and the three agree on how far along they are
            let progress: Vec<f64> = f.iter().map(|(k, v)| (v - start[k]) / (targets[k] - start[k])).collect();
            assert!(progress.windows(2).all(|w| (w[0] - w[1]).abs() < 1e-9), "frame {i} progress {progress:?}");
        }
        assert_eq!(frames.last().unwrap(), &targets);
        assert_eq!(done.get(), 1, "completion fires exactly once");
        assert!(!s.is_animating());
        s.advance(0.5);
        assert_eq!(done.get(), 1, "and not again");
    }

    #[test]
    fn completion_waits_for_the_last_property_and_fires_once() {
        let mut s = scene();
        let done = Rc::new(Cell::new(0));
        let d = done.clone();
        s.commit(Transaction::begin(0.1).set("x", 10.0).set("width", 150.0).on_complete(move || d.set(d.get() + 1)));
        for frame in 1..=5 {
            s.advance(1.0 / 60.0);
            assert_eq!(done.get(), 0, "frame {frame}: still moving");
        }
        s.advance(1.0 / 60.0);
        assert_eq!(done.get(), 1);
        assert_eq!((s.value("x"), s.value("width")), (Some(10.0), Some(150.0)));
    }

    #[test]
    fn actions_disabled_applies_at_once_and_completes() {
        let mut s = scene();
        let done = Rc::new(Cell::new(0));
        let d = done.clone();
        s.commit(Transaction::begin(0.3).actions_disabled(true).set("x", 50.0).set("opacity", 0.5).on_complete(move || d.set(d.get() + 1)));
        assert_eq!((s.value("x"), s.value("opacity")), (Some(50.0), Some(0.5)));
        assert!(!s.is_animating());
        assert_eq!(done.get(), 1);
    }

    #[test]
    fn a_later_commit_takes_over_and_the_earlier_one_still_completes_once() {
        let mut s = scene();
        let (a, b) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (a2, b2) = (a.clone(), b.clone());
        s.commit(Transaction::begin(1.0).set("x", 100.0).on_complete(move || a2.set(a2.get() + 1)));
        for _ in 0..6 {
            s.advance(1.0 / 60.0);
        }
        let mid = s.value("x").unwrap();
        assert!(mid > 0.0 && mid < 100.0);
        s.commit(Transaction::begin(0.5).set("x", 20.0).on_complete(move || b2.set(b2.get() + 1)));
        assert_eq!(s.value("x"), Some(mid), "the new transaction starts from the presented value");
        assert_eq!(a.get(), 1, "the superseded transaction has nothing left to drive");
        for _ in 0..40 {
            s.advance(1.0 / 60.0);
        }
        assert_eq!((a.get(), b.get(), s.value("x")), (1, 1, Some(20.0)));
    }
}
