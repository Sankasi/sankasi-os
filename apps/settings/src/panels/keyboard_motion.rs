//! Brief, interruptible layout reflow and capture emphasis, sampled once per frame.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use sankasi_toolkit::controls::Tween;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};
thread_local! {
    static FRAME: Cell<Option<Instant>> = const {Cell::new(None)};
    static WIDTH: Cell<Option<u32>> = const {Cell::new(None)};
    static CHIPS: RefCell<HashMap<String,(Tween,Tween)>> = RefCell::new(HashMap::new());
    static CAPTURE: RefCell<Tween> = RefCell::new(Tween::new(0.0));
}
pub(crate) fn begin_frame(now: Instant) {
    FRAME.with(|f| f.set(Some(now)));
}
pub(crate) fn now() -> Instant {
    FRAME.with(|f| f.get()).unwrap_or_else(Instant::now)
}
/// Resize establishes a fresh valid layout; only in-place order changes glide.
pub(crate) fn begin_layout(width: u32) {
    WIDTH.with(|w| {
        if w.replace(Some(width)) != Some(width) {
            CHIPS.with(|c| c.borrow_mut().clear());
        }
    });
}
fn sample(t: &mut Tween, target: f32, reduced: bool, now: Instant) -> f32 {
    if reduced {
        *t = Tween::new(target);
    }
    t.set_target(target, now);
    t.value(now)
}
/// Local coordinates avoid starting a reflow merely because the pane was scrolled.
pub(crate) fn position(code: &str, target: (f32, f32), reduced: bool, now: Instant) -> (i32, i32) {
    CHIPS.with(|chips| {
        let mut chips = chips.borrow_mut();
        let pair = chips
            .entry(code.into())
            .or_insert_with(|| (Tween::new(target.0), Tween::new(target.1)));
        (
            sample(&mut pair.0, target.0, reduced, now).round() as i32,
            sample(&mut pair.1, target.1, reduced, now).round() as i32,
        )
    })
}
pub(crate) fn capture(on: bool, reduced: bool, now: Instant) -> f32 {
    CAPTURE.with(|t| {
        sample(
            &mut t.borrow_mut(),
            if on { 1.0 } else { 0.0 },
            reduced,
            now,
        )
    })
}
pub(crate) fn animating(now: Instant) -> bool {
    CAPTURE.with(|t| t.borrow().animating(now))
        || CHIPS.with(|chips| {
            chips
                .borrow()
                .values()
                .any(|(x, y)| x.animating(now) || y.animating(now))
        })
}
/// A hidden pane must not retain emphasis or keep the frame timer awake.
pub(crate) fn leave() {
    WIDTH.with(|w| w.set(None));
    CHIPS.with(|c| c.borrow_mut().clear());
    CAPTURE.with(|t| *t.borrow_mut() = Tween::new(0.0));
}
#[cfg(test)]
pub(crate) fn reset() {
    WIDTH.with(|w| w.set(None));
    CHIPS.with(|c| c.borrow_mut().clear());
    CAPTURE.with(|t| *t.borrow_mut() = Tween::new(0.0));
    FRAME.with(|f| f.set(None));
}
