//! BL2030: the recognizer set (docs/design/fluid.md section 13): click, press, pan, magnification, rotation and the base
//! recognizer, plus one raw event stream. Recognizers compete for a gesture; each can fail or yield to another by declared
//! priority, and the raw stream sees every event in order whatever they decide.
//!
//! Thresholds (the movement that turns a touch into a pan, the hold that makes a press) are constants here, in points.

use std::time::Duration;

/// Movement, in points, after which a touch is a drag and no longer a click or a press.
pub const MOVE_THRESHOLD: f64 = 6.0;
/// How long a touch must be held still to be a press.
pub const PRESS_HOLD: Duration = Duration::from_millis(500);
/// The longest a click may last.
pub const CLICK_MAX: Duration = Duration::from_millis(500);

/// The recognizer classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Click,
    Press,
    Pan,
    Magnification,
    Rotation,
    /// the base class: it sees the gesture and decides nothing
    Base,
}

/// What a recognizer has decided so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Possible,
    Began,
    Changed,
    Ended,
    Failed,
}

/// A pointer event at a time since the gesture began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Down { t: Duration, x: f64, y: f64 },
    Move { t: Duration, x: f64, y: f64 },
    Up { t: Duration, x: f64, y: f64 },
    /// a two-finger gesture's scale and rotation relative to its start
    Pinch { t: Duration, scale: f64, angle: f64 },
}

impl Event {
    fn t(&self) -> Duration {
        match *self {
            Event::Down { t, .. } | Event::Move { t, .. } | Event::Up { t, .. } | Event::Pinch { t, .. } => t,
        }
    }
}

/// One recognizer in an arena.
#[derive(Debug, Clone)]
pub struct Recognizer {
    pub kind: Kind,
    /// the one with the higher priority wins a contest
    pub priority: u8,
    pub state: State,
    /// kinds this recognizer yields to once they begin
    yields_to: Vec<Kind>,
}

/// The recognizers competing for one gesture, and the raw stream.
#[derive(Debug)]
pub struct Arena {
    recognizers: Vec<Recognizer>,
    start: Option<(f64, f64)>,
    moved: bool,
    raw: Vec<Event>,
}

impl Arena {
    /// The standard set: pan outranks press and click (a touch that moves is a pan), pinch and rotation are their own.
    pub fn standard() -> Self {
        let r = |kind, priority, yields: &[Kind]| Recognizer { kind, priority, state: State::Possible, yields_to: yields.to_vec() };
        Arena {
            recognizers: vec![
                r(Kind::Click, 1, &[Kind::Pan, Kind::Press]),
                r(Kind::Press, 2, &[Kind::Pan]),
                r(Kind::Pan, 3, &[]),
                r(Kind::Magnification, 3, &[]),
                r(Kind::Rotation, 3, &[]),
                r(Kind::Base, 0, &[]),
            ],
            start: None,
            moved: false,
            raw: Vec::new(),
        }
    }

    pub fn state(&self, kind: Kind) -> State {
        self.recognizers.iter().find(|r| r.kind == kind).map_or(State::Failed, |r| r.state)
    }

    /// Every event the arena was given, in order: the raw stream.
    pub fn raw_stream(&self) -> &[Event] {
        &self.raw
    }

    fn set(&mut self, kind: Kind, state: State) {
        if let Some(r) = self.recognizers.iter_mut().find(|r| r.kind == kind) {
            if !matches!(r.state, State::Failed | State::Ended) {
                r.state = state;
            }
        }
    }

    /// A kind began: everything that yields to it fails.
    fn began(&mut self, kind: Kind) {
        self.set(kind, State::Began);
        let losers: Vec<Kind> = self.recognizers.iter().filter(|r| r.yields_to.contains(&kind) && r.kind != kind).map(|r| r.kind).collect();
        for l in losers {
            self.set(l, State::Failed);
        }
    }

    /// Feed one event. Every event reaches the raw stream first.
    pub fn feed(&mut self, ev: Event) {
        self.raw.push(ev);
        match ev {
            Event::Down { x, y, .. } => {
                self.start = Some((x, y));
                self.moved = false;
            }
            Event::Move { x, y, .. } => {
                let (sx, sy) = self.start.unwrap_or((x, y));
                if !self.moved && (x - sx).hypot(y - sy) > MOVE_THRESHOLD {
                    self.moved = true;
                    // the touch became a drag: pan begins and click and press yield to it
                    self.began(Kind::Pan);
                } else if self.state(Kind::Pan) == State::Began || self.state(Kind::Pan) == State::Changed {
                    self.set(Kind::Pan, State::Changed);
                }
            }
            Event::Up { t, .. } => {
                for k in [Kind::Pan, Kind::Press] {
                    if matches!(self.state(k), State::Began | State::Changed) {
                        self.set(k, State::Ended);
                    }
                }
                // a click completes only without movement, and in time
                if self.state(Kind::Click) == State::Possible {
                    if !self.moved && t <= CLICK_MAX {
                        self.set(Kind::Click, State::Ended);
                    } else {
                        self.set(Kind::Click, State::Failed);
                    }
                }
                self.set(Kind::Press, State::Failed);
            }
            Event::Pinch { scale, angle, .. } => {
                if (scale - 1.0).abs() > 0.01 {
                    self.began(Kind::Magnification);
                }
                if angle.abs() > 0.01 {
                    self.began(Kind::Rotation);
                }
            }
        }
        // a hold still long enough is a press, and a click no longer
        if self.start.is_some() && !self.moved && ev.t() >= PRESS_HOLD && self.state(Kind::Press) == State::Possible {
            self.began(Kind::Press);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_pan_that_starts_as_a_press_makes_the_press_yield_after_the_movement_threshold() {
        let mut a = Arena::standard();
        a.feed(Event::Down { t: ms(0), x: 100.0, y: 100.0 });
        // held still: the press waits (it is possible), the click waits too
        a.feed(Event::Move { t: ms(100), x: 102.0, y: 100.0 });
        assert_eq!((a.state(Kind::Press), a.state(Kind::Pan), a.state(Kind::Click)), (State::Possible, State::Possible, State::Possible));
        // past the threshold: pan begins, press and click yield
        a.feed(Event::Move { t: ms(150), x: 100.0 + MOVE_THRESHOLD + 1.0, y: 100.0 });
        assert_eq!(a.state(Kind::Pan), State::Began);
        assert_eq!(a.state(Kind::Press), State::Failed, "the press yielded to the pan");
        assert_eq!(a.state(Kind::Click), State::Failed, "and so did the click");
        a.feed(Event::Move { t: ms(200), x: 140.0, y: 100.0 });
        assert_eq!(a.state(Kind::Pan), State::Changed);
        a.feed(Event::Up { t: ms(250), x: 140.0, y: 100.0 });
        assert_eq!(a.state(Kind::Pan), State::Ended);
        assert_eq!(a.state(Kind::Press), State::Failed, "a press never fires after the pan");
    }

    #[test]
    fn a_click_completes_only_without_movement_and_a_long_hold_is_a_press_not_a_click() {
        let mut a = Arena::standard();
        a.feed(Event::Down { t: ms(0), x: 10.0, y: 10.0 });
        a.feed(Event::Up { t: ms(80), x: 10.0, y: 10.0 });
        assert_eq!(a.state(Kind::Click), State::Ended);
        assert_eq!(a.state(Kind::Pan), State::Possible);
        // with movement it is no click
        let mut b = Arena::standard();
        b.feed(Event::Down { t: ms(0), x: 10.0, y: 10.0 });
        b.feed(Event::Move { t: ms(30), x: 30.0, y: 10.0 });
        b.feed(Event::Up { t: ms(60), x: 30.0, y: 10.0 });
        assert_eq!(b.state(Kind::Click), State::Failed, "a click completes only without movement");
        // held past the press time: a press, and the click yields
        let mut c = Arena::standard();
        c.feed(Event::Down { t: ms(0), x: 10.0, y: 10.0 });
        c.feed(Event::Move { t: ms(600), x: 10.0, y: 11.0 });
        assert_eq!(c.state(Kind::Press), State::Began);
        assert_eq!(c.state(Kind::Click), State::Failed);
    }

    #[test]
    fn magnification_and_rotation_begin_on_a_pinch_and_the_raw_stream_gets_every_event_in_order() {
        let mut a = Arena::standard();
        let events = [
            Event::Down { t: ms(0), x: 0.0, y: 0.0 },
            Event::Move { t: ms(10), x: 1.0, y: 0.0 },
            Event::Pinch { t: ms(20), scale: 1.0, angle: 0.0 },
            Event::Pinch { t: ms(30), scale: 1.2, angle: 0.0 },
            Event::Pinch { t: ms(40), scale: 1.2, angle: 0.3 },
            Event::Move { t: ms(50), x: 30.0, y: 0.0 },
            Event::Up { t: ms(60), x: 30.0, y: 0.0 },
        ];
        for e in events {
            a.feed(e);
        }
        assert_eq!(a.raw_stream(), &events, "the raw stream saw every event, in order, whatever the recognizers decided");
        assert_eq!((a.state(Kind::Magnification), a.state(Kind::Rotation)), (State::Began, State::Began));
        assert_eq!(a.state(Kind::Base), State::Possible, "the base decides nothing");
    }
}
