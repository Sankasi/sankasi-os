//! Inline account disclosure: interruptible registry easing, with no modal backdrop.
use sankasi_motion::micro::Disclosure;
use sankasi_toolkit::render::Renderer;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};
thread_local! {
    static HEIGHTS: RefCell<HashMap<String, (Disclosure, Option<Instant>)>> = RefCell::new(HashMap::new());
    static FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
    static LAYER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}
pub(crate) fn begin_frame(now: Instant) {
    FRAME.with(|f| f.set(Some(now)));
}
pub(crate) fn now() -> Instant {
    FRAME.with(|f| f.get()).unwrap_or_else(Instant::now)
}
/// Height of the full disclosed region, logical px.
pub(crate) const DETAIL_H: f64 = 84.0;

/// The open fraction of the account disclosure `name` now (its one progress: height and chevron both read it).
pub(crate) fn fraction(name: &str, open: bool, reduced: bool, now: Instant) -> f64 {
    HEIGHTS.with(|heights| {
        let mut heights = heights.borrow_mut();
        let (d, last) = heights.entry(name.into()).or_insert_with(|| (Disclosure::new(open), None));
        d.set_open(open, reduced);
        if let Some(prev) = *last {
            d.advance(now.saturating_duration_since(prev).as_secs_f64());
        }
        *last = Some(now);
        d.fraction()
    })
}

pub(crate) fn height(name: &str, open: bool, reduced: bool, now: Instant) -> i32 {
    (DETAIL_H * fraction(name, open, reduced, now)).round() as i32
}
pub(crate) fn animating(now: Instant) -> bool {
    let _ = now;
    HEIGHTS.with(|h| h.borrow().values().any(|(d, _)| d.animating()))
}
#[cfg(test)]
pub(crate) fn reset() {
    HEIGHTS.with(|h| h.borrow_mut().clear());
    FRAME.with(|f| f.set(None));
}
/// Paint at real window coordinates, copying only the revealed rows. Hidden
/// controls never paint over the following account, even at fractional scale.
pub(crate) fn clipped(
    buf: &mut Renderer,
    x: i32,
    top: i32,
    w: u32,
    visible: i32,
    paint: impl FnOnce(&mut Renderer),
) {
    LAYER.with(|slot| {
        let mut slot = slot.borrow_mut();
        let (lw, lh) = buf.size();
        let scale = buf.scale_f();
        let layer = slot.get_or_insert_with(|| Renderer::new_scaled_f(lw, lh, scale));
        if layer.size() != (lw, lh) || layer.scale_f() != scale {
            *layer = Renderer::new_scaled_f(lw, lh, scale);
        }
        let (pw, ph) = buf.size_px();
        let left = buf.px(x).clamp(0, pw as i32) as usize;
        let right = buf.px(x + w as i32).clamp(left as i32, pw as i32) as usize;
        let first = buf.px(top).clamp(0, ph as i32) as usize;
        let end = buf.px(top + 84).clamp(first as i32, ph as i32) as usize;
        for row in first..end {
            let range = row * pw as usize + left..row * pw as usize + right;
            layer.pixels_mut()[range.clone()].copy_from_slice(&buf.pixels()[range]);
        }
        paint(layer);
        let end = buf.px(top + visible).clamp(first as i32, ph as i32) as usize;
        for row in first..end {
            let range = row * pw as usize + left..row * pw as usize + right;
            buf.pixels_mut()[range.clone()].copy_from_slice(&layer.pixels()[range]);
        }
    });
}
