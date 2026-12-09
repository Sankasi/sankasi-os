// BL4845 warnings sweep: items here are test scaffolding or kept for planned use; no runtime behaviour change.
#![allow(dead_code)]
//! BL1754: the open/closed motion of a Store update row ("What's new"): the chevron turn and the height of the notes are one
//! progress (`sankasi_motion::micro::Disclosure`, geometry.quick, no overshoot, Reduce motion snaps).

use sankasi_motion::micro::Disclosure;
use std::{cell::RefCell, collections::HashMap, time::Instant};

thread_local! {
    static ROWS: RefCell<HashMap<String, (Disclosure, Option<Instant>)>> = RefCell::new(HashMap::new());
    static DRAWN: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());
}

/// The open fraction of the row `name` at `now`; the chevron and the height both read this one value.
pub fn fraction(name: &str, open: bool, reduce_motion: bool, now: Instant) -> f64 {
    let f = ROWS.with(|rows| {
        let mut rows = rows.borrow_mut();
        let (d, last) = rows.entry(name.to_string()).or_insert_with(|| (Disclosure::new(open), None));
        d.set_open(open, reduce_motion);
        if let Some(prev) = *last {
            d.advance(now.saturating_duration_since(prev).as_secs_f64());
        }
        *last = Some(now);
        d.fraction()
    });
    DRAWN.with(|d| d.borrow_mut().insert(name.to_string(), f));
    f
}

/// The fraction the last frame drew `name` at (what the chevron turned by).
pub fn drawn(name: &str) -> Option<f64> {
    DRAWN.with(|d| d.borrow().get(name).copied())
}

/// A row is still opening or closing.
pub fn animating() -> bool {
    ROWS.with(|rows| rows.borrow().values().any(|(d, _)| d.animating()))
}

#[cfg(test)]
pub fn reset() {
    ROWS.with(|r| r.borrow_mut().clear());
    DRAWN.with(|d| d.borrow_mut().clear());
}
