//! Interruptible enabled/disabled cross-fades for dependent Display controls.
use super::{hits, users_motion};
use sankasi_toolkit::{
    controls::Tween,
    render::{rgb_to_u32, u32_to_rgb, Renderer},
};
use std::{cell::RefCell, collections::HashMap, time::Instant};
thread_local! {
    static FADES: RefCell<HashMap<&'static str, Tween>> = RefCell::new(HashMap::new());
    static LAYER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}
pub fn animating(now: Instant) -> bool {
    FADES.with(|f| f.borrow().values().any(|t| t.animating(now)))
}
#[cfg(test)]
pub fn reset() {
    FADES.with(|f| f.borrow_mut().clear());
}

/// Cross-fade actual endpoint pixels, keeping layout stationary. A disappearing
/// control loses its hit immediately; an enabled control remains responsive during its fade.
pub fn fade(
    buf: &mut Renderer,
    key: &'static str,
    target: bool,
    reduced: bool,
    top: i32,
    height: i32,
    mut paint: impl FnMut(&mut Renderer, bool),
) {
    let now = users_motion::now();
    let t = FADES.with(|f| {
        let mut f = f.borrow_mut();
        let goal = if target { 1.0 } else { 0.0 };
        let tween = f.entry(key).or_insert_with(|| Tween::new(goal));
        // Do not resurrect an old animation if reduced motion is later disabled.
        if reduced {
            *tween = Tween::new(goal);
        }
        tween.set_target(goal, now);
        tween.value(now)
    });
    if (t <= 0.0 && !target) || t >= 1.0 {
        let mark = hits::len();
        paint(buf, t >= 1.0);
        if !target {
            hits::truncate(mark);
        }
        return;
    }
    let mark = hits::len();
    LAYER.with(|slot| {
        let mut slot = slot.borrow_mut();
        let (w, h) = buf.size();
        let layer = slot.get_or_insert_with(|| Renderer::new_scaled_f(w, h, buf.scale_f()));
        if layer.size() != (w, h) || layer.scale_f() != buf.scale_f() {
            *layer = Renderer::new_scaled_f(w, h, buf.scale_f());
        }
        layer.pixels_mut().copy_from_slice(buf.pixels());
        paint(buf, false);
        hits::truncate(mark);
        paint(layer, true);
        if !target {
            hits::truncate(mark);
        }
        let (pw, ph) = buf.size_px();
        let first = buf.px(top).clamp(0, ph as i32) as usize * pw as usize;
        let end = buf.px(top + height).clamp(0, ph as i32) as usize * pw as usize;
        for (a, b) in buf.pixels_mut()[first..end]
            .iter_mut()
            .zip(&layer.pixels()[first..end])
        {
            let a_rgb = u32_to_rgb(*a);
            let b_rgb = u32_to_rgb(*b);
            *a = rgb_to_u32(sankasi_toolkit::anim::mix(a_rgb, b_rgb, t));
        }
    });
}
