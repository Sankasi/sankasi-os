//! BL1755: the Settings sidebar selection. The tint of the selected row fades on `light.fade`; the accent bar travels between
//! rows on `geometry.quick` and retargets without a jump when the selection changes mid-move. One
//! `sankasi_motion::micro::SelectionMotion` serves the whole list.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_motion::micro::SelectionMotion;
use std::{cell::{Cell, RefCell}, time::Instant};

thread_local! {
    static SEL: RefCell<SelectionMotion> = RefCell::new(SelectionMotion::default());
    static BASE: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn ms(now: Instant) -> f64 {
    let base = BASE.with(|b| match b.get() {
        Some(t) => t,
        None => {
            b.set(Some(now));
            now
        }
    });
    now.saturating_duration_since(base).as_secs_f64() * 1000.0
}

/// Apply the current selection (row `selected`, its bar at `bar_y`) at `now`.
pub(crate) fn update(selected: usize, bar_y: f64, reduce_motion: bool, now: Instant) {
    SEL.with(|s| s.borrow_mut().update(Some(selected as i64), bar_y, ms(now), reduce_motion));
}

pub(crate) fn tint(row: usize) -> f32 {
    SEL.with(|s| s.borrow().tint(row as i64)) as f32
}

pub(crate) fn bar_y() -> Option<f64> {
    SEL.with(|s| s.borrow().bar_y())
}

pub(crate) fn bar_velocity() -> f64 {
    SEL.with(|s| s.borrow().bar_velocity())
}

pub(crate) fn animating() -> bool {
    SEL.with(|s| s.borrow().animating())
}

#[cfg(test)]
pub(crate) fn reset() {
    SEL.with(|s| *s.borrow_mut() = SelectionMotion::default());
    BASE.with(|b| b.set(None));
}
