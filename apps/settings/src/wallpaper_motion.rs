//! Applied-wallpaper preview dissolve, using the last displayed pixels on interruption.
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};
use std::time::Instant;
#[derive(Default)]
pub struct Dissolve {
    key: String,
    shown: Vec<u32>,
    from: Vec<u32>,
    started: Option<Instant>,
}
impl Dissolve {
    pub fn pending(&self) -> bool {
        self.started.is_some()
    }
    pub fn apply(&mut self, key: &str, pixels: &mut [u32], now: Instant, reduced: bool) {
        if self.shown.len() != pixels.len() {
            *self = Self::default();
        }
        if self.key != key {
            self.from = self.shown.clone();
            self.started = (!self.from.is_empty() && !reduced).then_some(now);
            self.key = key.into();
        }
        let t = if reduced {
            1.
        } else {
            self.started.map_or(1., |s| {
                let p = (now.saturating_duration_since(s).as_secs_f64() / 0.220).clamp(0., 1.);
                sankasi_motion::Curve::Bezier([0.2, 0.8, 0.2, 1.0]).eval(p) as f32
            })
        };
        if t < 1. {
            for (p, old) in pixels.iter_mut().zip(&self.from) {
                let (a, b) = (u32_to_rgb(*old), u32_to_rgb(*p));
                *p = rgb_to_u32(std::array::from_fn(|i| {
                    (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8
                }));
            }
        } else {
            self.started = None;
            self.from.clear();
        }
        self.shown.clear();
        self.shown.extend_from_slice(pixels);
    }
}
thread_local! {
    static PREVIEW: std::cell::RefCell<Dissolve> = std::cell::RefCell::new(Dissolve::default());
    static CLOCK: std::cell::Cell<Option<Instant>> = const {std::cell::Cell::new(None)};
}
pub fn pending() -> bool {
    PREVIEW.with(|p| p.borrow().pending())
}
pub fn paint(
    buf: &mut sankasi_toolkit::render::Renderer,
    key: &str,
    rect: (i32, i32, i32, i32),
    reduced: bool,
    ready: bool,
) {
    let (x, y, w, h) = rect;
    let (pw, ph) = buf.size_px();
    let left = buf.px(x).clamp(0, pw as i32) as usize;
    let right = buf.px(x + w).clamp(left as i32, pw as i32) as usize;
    let top = buf.px(y).clamp(0, ph as i32) as usize;
    let bottom = buf.px(y + h).clamp(top as i32, ph as i32) as usize;
    let mut crop = Vec::with_capacity((right - left) * (bottom - top));
    for row in top..bottom {
        crop.extend_from_slice(&buf.pixels()[row * pw as usize + left..row * pw as usize + right]);
    }
    let key = format!("{key}:{left}:{top}:{right}:{bottom}");
    PREVIEW.with(|p| {
        let mut p = p.borrow_mut();
        if !ready && p.shown.len() == crop.len() {
            crop.copy_from_slice(&p.shown);
        } else if ready {
            p.apply(
                &key,
                &mut crop,
                CLOCK.with(|c| c.get()).unwrap_or_else(Instant::now),
                reduced,
            );
        }
    });
    for (row, src) in (top..bottom).zip(crop.chunks(right.saturating_sub(left).max(1))) {
        buf.pixels_mut()[row * pw as usize + left..row * pw as usize + right].copy_from_slice(src);
    }
}
#[cfg(test)]
pub fn clock(now: Instant) {
    CLOCK.with(|c| c.set(Some(now)));
}
#[cfg(test)]
pub fn reset() {
    PREVIEW.with(|p| *p.borrow_mut() = Dissolve::default());
    CLOCK.with(|c| c.set(None));
}
